use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use serde::{self, Deserialize, Serialize};

use std::collections::BTreeMap;
use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
    write_all_data,
};

/// Tarball generates generic UNIX tape archives.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Tarball {
    base_dir: path::PathBuf,
    chipset: String,
    compressor: String,
    copyright: String,
    dest: BTreeMap<String, String>,
    dist: String,
    filename: String,
    license: String,
    name: String,
    rev: String,
    version: String,
}

impl Petal for Tarball {
    /// Options:
    ///
    /// * pkg.base_dir (default `"tarball"`)
    /// * pkg.chipset (default `""`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.compressor (default `"xz"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.license (SPDX license expression, default `""`)
    /// * pkg.rev (default `""`)
    /// * pkg.version (required, nonblank)
    fn build(&mut self, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = pkg.name.clone().unwrap_or_default();

        if name.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "name blank/missing",
            )));
        }

        self.name = name;

        let version = pkg.version.clone().unwrap_or_default();

        if version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "version blank/missing",
            )));
        }

        self.version = version;

        let compressor = petal
            .get("compressor")
            .cloned()
            .unwrap_or(String::from("xz"));

        if compressor.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.compressor blank",
            )));
        }

        let file_extension = match compressor.as_str() {
            "gzip" => "tgz",
            "none" => "tar",
            "xz" => "txz",
            "zstd" => "tzst",
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {compressor}"
                )));
            }
        };

        self.compressor = compressor;
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(String::from("tarball")));
        self.chipset = pkg.chipset.clone().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.dist = petal.get("dist").cloned().unwrap_or_default();
        self.license = petal.get("license").cloned().unwrap_or_default();
        self.rev = pkg.rev.clone().unwrap_or_default();
        let mut basename = format!("{}-{}", self.name, self.version);

        if !self.rev.is_empty() {
            basename.push_str(&format!("-{}", self.rev));
        }

        if !self.dist.is_empty() {
            basename.push_str(&format!(".{}", self.dist));
        }

        if !self.chipset.is_empty() {
            basename.push_str(&format!(".{}", self.chipset));
        }

        basename.push_str(&format!(".{}", file_extension));
        self.filename = pkg.filename.clone().unwrap_or(basename);

        Ok(())
    }

    fn base_dir(&self) -> path::PathBuf {
        self.base_dir.clone()
    }

    fn artifact_path(&self) -> path::PathBuf {
        self.base_dir().join(self.filename.clone())
    }

    fn bloom(&self) -> Result<(), ChiriError> {
        let base_dir = self.base_dir();
        let compressor = self.compressor.clone();
        let dest = self.dest.clone();

        let filter: Option<FilterId> = match compressor.as_str() {
            "gzip" => Some(FilterId::Gzip),
            "none" => None,
            "xz" => Some(FilterId::Xz),
            "zstd" => Some(FilterId::Zstd),
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {compressor}",
                )));
            }
        };

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive = ArchiveWriter::with_filter(f, FormatId::Tar, filter, Default::default())?;

        //
        // Generate EULA
        //

        let mut eula = String::new();

        if !self.copyright.is_empty() {
            eula.push_str(&format!("Copyright: {}\n", self.copyright));
        }

        if !self.license.is_empty() {
            eula.push_str(&format!("License: {}\n", self.license));
        }

        if !eula.is_empty() {
            let eula_target = format!("usr/share/doc/{}/LICENSE", self.name);
            let eula_bytes = eula.as_bytes();
            let eula_meta =
                EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(eula_target))
                    .mode(Some(0o644))
                    .size(Some(eula_bytes.len() as u64))
                    .build();
            archive.start_entry(&eula_meta)?;
            write_all_data(&mut archive, eula_bytes)?;
            archive.end_entry()?;
        }

        let attributes = Attributes {
            skip_explicit_dirs: Some(true),
            ..Default::default()
        };

        for (target, source) in dest {
            let target_pth = path::Path::new(&target);
            let source_pth = path::Path::new(&source);
            let metadata = fs::metadata(&source).with_path(&source)?;

            if metadata.is_dir() {
                add_dir_with_root(&mut archive, source_pth, target_pth, &attributes)?;
            } else {
                add_file_with_root(&mut archive, source_pth, target_pth, &attributes)?;
            }
        }

        archive.finish()?;

        Ok(())
    }
}
