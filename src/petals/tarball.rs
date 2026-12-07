use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};

use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
    write_all_data,
};

impl Petal {
    /// emit_tarball generates generic UNIX tarballs.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (default `"tarball"`)
    /// * pkg.petal.chipset (default `""`)
    /// * pkg.petal.compression_format (default `"xz"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.license (SPDX license expression, default `""`)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.rev (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_tarball(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let blank = String::new();
        let tarball = String::from("tarball");
        let xz = String::from("xz");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let base_dir = petal.get("base_dir").unwrap_or(&tarball);
        let dist = petal.get("dist").unwrap_or(&blank);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let dest = pkg.dest.clone().unwrap_or_default();
        let cf = petal.get("compression_format").unwrap_or(&xz).as_str();
        let file_extension = match cf {
            "gzip" => "tgz",
            "none" => "tar",
            "xz" => "txz",
            "zstd" => "tzst",
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {cf}"
                )));
            }
        };
        let filter: Option<FilterId> = match cf {
            "gzip" => Some(FilterId::Gzip),
            "none" => None,
            "xz" => Some(FilterId::Xz),
            "zstd" => Some(FilterId::Zstd),
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {cf}"
                )));
            }
        };

        let mut basename = format!("{name}-{version}");

        if !rev.is_empty() {
            basename.push('-');
            basename.push_str(rev);
        }

        if !dist.is_empty() {
            basename.push('.');
            basename.push_str(dist);
        }

        if !chipset.is_empty() {
            basename.push('.');
            basename.push_str(chipset);
        }

        basename.push('.');
        basename.push_str(file_extension);

        let filename = petal.get("filename").unwrap_or(&basename);
        let tarball_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&tarball_artifacts_root).with_path(&tarball_artifacts_root)?;
        let artifact_filename = tarball_artifacts_root.join(filename);
        let archive_file = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;

        let mut archive =
            ArchiveWriter::with_filter(archive_file, FormatId::Tar, filter, Default::default())?;

        //
        // Generate EULA
        //

        let copyright = petal.get("copyright").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let mut eula = String::new();

        if !copyright.is_empty() {
            eula.push_str("Copyright: ");
            eula.push_str(copyright);
            eula.push('\n');
        }

        if !license.is_empty() {
            eula.push_str("License: ");
            eula.push_str(license);
            eula.push('\n');
        }

        if !eula.is_empty() {
            let eula_target = format!("usr/share/doc/{name}/LICENSE");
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

        let attributes = Attributes::default();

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
