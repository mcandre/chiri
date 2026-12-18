use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::{FilterId, FormatId};
use serde::{self, Deserialize, Serialize};

use std::collections::BTreeMap;
use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
};

/// Crux generates CRUX / generic UNIX packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Crux {
    base_dir: path::PathBuf,
    chipset: String,
    compressor: String,
    dest: BTreeMap<String, String>,
    filename: String,
    name: String,
    opsys: String,
    os_version: String,
    rev: String,
    version: String,
}

impl Petal for Crux {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.chipset (default `""`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.compressor (default `"gzip"`)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, default `""`)
    /// * pkg.petal.opsys (default `"crux"`)
    /// * pkg.petal.os_version (default `""`)
    /// * pkg.petal.summary (default `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.rev (required, nonblank)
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

        let rev = pkg.rev.clone().unwrap_or_default();

        if rev.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "rev blank/missing",
            )));
        }

        self.rev = rev;

        let compressor = petal
            .get("compressor")
            .unwrap_or(&String::from("gzip"))
            .to_string();

        if compressor.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.compressor blank",
            )));
        }

        let suffix = match compressor.as_str() {
            "gzip" => ".gz",
            "none" => "",
            "xz" => ".xz",
            "zstd" => ".zst",
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {compressor}"
                )));
            }
        };

        self.compressor = compressor;
        self.chipset = pkg.chipset.clone().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.opsys = petal.get("opsys").cloned().unwrap_or(String::from("crux"));
        self.os_version = petal.get("os_version").cloned().unwrap_or_default();
        let mut opsys_chipset_os_version = self.opsys.clone();

        if !self.chipset.is_empty() {
            opsys_chipset_os_version.push_str(&format!("/{}", self.chipset));
        }

        if !self.os_version.is_empty() {
            opsys_chipset_os_version.push_str(&format!("/{}", self.os_version));
        }

        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(opsys_chipset_os_version));
        self.filename = pkg.filename.clone().unwrap_or(format!(
            "{}#{}-{}.pkg.tar{}",
            self.name, self.version, self.rev, suffix
        ));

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

        let filter: Option<FilterId> = match self.compressor.as_str() {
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
