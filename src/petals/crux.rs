use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::{FilterId, FormatId};

use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
};

impl Petal {
    /// emit_crux generates generic UNIX tarballs.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (optional)
    /// * pkg.petal.chipset (default `""`)
    /// * pkg.petal.compression_format (default `"gzip"`)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.maintainer (default `""`)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.opsys (default `"crux"`)
    /// * pkg.petal.os_version (default `""`)
    /// * pkg.petal.rev (required, nonblank)
    /// * pkg.petal.summary (default `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_crux(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let blank = String::new();
        let crux = String::from("crux");
        let gzip = String::from("gzip");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let opsys = petal.get("opsys").unwrap_or(&crux);
        let os_version = petal.get("os_version").unwrap_or(&blank);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let dest = pkg.dest.clone().unwrap_or_default();
        let cf = petal.get("compression_format").unwrap_or(&gzip).as_str();
        let suffix = match cf {
            "gzip" => ".gz",
            "none" => "",
            "xz" => ".xz",
            "zstd" => ".zst",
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

        if rev.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.rev blank/missing",
            )));
        }

        let mut opsys_chipset_os_version = String::from(opsys);

        if !chipset.is_empty() {
            opsys_chipset_os_version.push_str(&format!("/{chipset}"));
        }

        if !os_version.is_empty() {
            opsys_chipset_os_version.push_str(&format!("/{os_version}"));
        }

        let base_dir = petal.get("base_dir").unwrap_or(&opsys_chipset_os_version);
        let basename = format!("{name}#{version}-{rev}.pkg.tar{suffix}");
        let filename = petal.get("filename").unwrap_or(&basename);
        let tarball_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&tarball_artifacts_root).with_path(&tarball_artifacts_root)?;
        let artifact_filename = tarball_artifacts_root.join(filename);
        let archive_file = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;

        let mut archive =
            ArchiveWriter::with_filter(archive_file, FormatId::Tar, filter, Default::default())?;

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
