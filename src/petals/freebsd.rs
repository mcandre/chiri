use hex;
use itertools::Itertools;
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use sha2::Digest;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
    recursive_file_size_bytes, write_all_data,
};

impl Petal {
    /// emit_freebsd generates FreeBSD family packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (optional)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.dependencies (default `""`)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.license (comma separated, default `""`)
    /// * pkg.petal.license_logic ("single", "and", "or", default `""`)
    /// * pkg.petal.maintainer (required, nonblank)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.origin (required, nonblank)
    /// * pkg.petal.prefix (default `"/usr/local"`)
    /// * pkg.petal.rev (default `""`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_freebsd(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let blank = String::new();
        let prefix = String::from("/usr/local");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let chipset_colon_delimited = petal.get("chipset").unwrap_or(&blank);
        let maintainer = petal.get("maintainer").unwrap_or(&blank);
        let origin = petal.get("origin").unwrap_or(&blank);
        let prefix = petal.get("prefix").unwrap_or(&prefix);
        let summary = petal.get("summary").unwrap_or(&blank);
        let description = petal.get("description").unwrap_or(&blank);
        let dependencies = petal.get("dependencies").unwrap_or(&blank);
        let url = petal.get("url").unwrap_or(&blank);
        let dest = pkg
            .dest
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(target, source)| (format!("/{}", target.trim_start_matches('/')), source))
            .collect::<BTreeMap<String, String>>();

        if chipset_colon_delimited.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.chipset blank/missing",
            )));
        }

        let chipset_parts = chipset_colon_delimited.split(':').collect::<Vec<&str>>();

        if chipset_parts.len() < 2 {
            return Err(ChiriError::ValidationError(format!(
                "invalid freebsd chipset: {chipset_colon_delimited}"
            )));
        }

        let chipset_distro = chipset_parts[0];
        let chipset_version = chipset_parts[1];
        let chipset_abi = if chipset_parts.len() >= 3 {
            chipset_parts[2]
        } else {
            ""
        };

        if maintainer.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer blank/missing",
            )));
        }

        if summary.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary blank/missing",
            )));
        }

        if description.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.description blank/missing",
            )));
        }

        if origin.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.origin blank/missing",
            )));
        }

        if prefix.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.prefix blank",
            )));
        }

        let licenses: Vec<&str> = petal
            .get("license")
            .unwrap_or(&blank)
            .split(',')
            .filter(|e| !e.is_empty())
            .collect();
        let license_logic = petal.get("license_logic").unwrap_or(&blank);

        if licenses.len() > 1 && (license_logic.is_empty() || license_logic == "single") {
            return Err(ChiriError::ValidationError(String::from(
                "clarify petal.license_logic (e.g. \"and\", \"or\"), when using multiple licenses",
            )));
        }

        //
        // Generate PKG
        //

        let mut artifacts_root_basename = String::from(chipset_distro);

        if chipset_version != "*" {
            artifacts_root_basename.push('-');
            artifacts_root_basename.push_str(chipset_version);
        }

        if !chipset_abi.is_empty() {
            artifacts_root_basename.push('-');
            artifacts_root_basename.push_str(chipset_abi);
        }

        let base_dir = petal.get("base_dir").unwrap_or(&artifacts_root_basename);

        let freebsd_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);

        fs::create_dir_all(&freebsd_artifacts_root).with_path(&freebsd_artifacts_root)?;

        let mut basename = format!("{name}-{version}");

        if !rev.is_empty() {
            basename.push('_');
            basename.push_str(rev);
        }

        basename.push_str(".pkg");

        let filename = petal.get("filename").unwrap_or(&basename);
        let artifact_filename = freebsd_artifacts_root.join(filename);
        let pkg_file = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;
        let mut pkg_archive = ArchiveWriter::with_filter(
            pkg_file,
            FormatId::Tar,
            Some(FilterId::Zstd),
            Default::default(),
        )?;

        //
        // Generate +MANIFEST
        //

        let mut manifest = format!("name: {name}");
        manifest.push_str("\nversion: ");
        manifest.push_str(version);

        if !rev.is_empty() {
            manifest.push_str("\nrevision: ");
            manifest.push_str(rev);
            manifest.push('\n');
        }

        manifest.push_str("\nmaintainer: ");
        manifest.push_str(maintainer);
        manifest.push_str("\norigin: ");
        manifest.push_str(origin);
        manifest.push_str("\ncomment: ");
        manifest.push_str(summary);
        manifest.push_str("\ndesc: ");
        manifest.push_str(description);
        manifest.push_str("\narch: ");
        manifest.push_str(chipset_colon_delimited);
        manifest.push_str("\nprefix: ");
        manifest.push_str(prefix);

        if chipset_abi.is_empty() {
            manifest.push_str("\nNO_ARCH: yes");
        }

        if !dependencies.is_empty() {
            manifest.push_str("\ndeps: { ");
            manifest.push_str(dependencies);
            manifest.push_str(" }");
        }

        if !license_logic.is_empty() && license_logic != "single" {
            manifest.push_str("\nlicenselogic: ");
            manifest.push_str(license_logic);
        }

        if !licenses.is_empty() {
            manifest.push_str("\nlicenses: [");

            let licenses_multiline = licenses.into_iter().map(|e| format!("\n\"{e}\"")).join(",");

            manifest.push_str(&licenses_multiline);

            manifest.push_str("\n]");
        }

        let mut total_size_b = 0u64;

        for source in dest.values() {
            total_size_b += recursive_file_size_bytes(source)?;
        }

        manifest.push_str("\nflatsize: ");
        manifest.push_str(&total_size_b.to_string());
        let mut directories_set = HashSet::<String>::new();

        for (target, source) in &dest {
            let target = path::Path::new(target);
            let source = path::Path::new(source);
            let metadata = source.metadata().with_path(source)?;

            if !metadata.is_dir() {
                continue;
            }

            for entry in walkdir::WalkDir::new(source).sort_by_file_name() {
                let entry = entry?;
                let md = entry.metadata()?;

                if !md.is_dir() {
                    continue;
                }

                let entry_pth = entry.path();
                let source_str = source
                    .to_str()
                    .ok_or(ChiriError::UnrenderablePathError(source.into()))?;
                let entry_pth_relative = entry_pth.strip_prefix(source_str)?;
                let entry_adoptee = target.join(entry_pth_relative);
                let entry_adoptee_string = entry_adoptee
                    .to_str()
                    .ok_or(ChiriError::UnrenderablePathError(entry_adoptee.clone()))?
                    .to_string();
                directories_set.insert(entry_adoptee_string);
            }
        }

        let directories_comma_separated: String = directories_set
            .iter()
            .map(|e| format!("\"{e}\": y"))
            .join(",");

        manifest.push_str("\ndirectories: { ");
        manifest.push_str(&directories_comma_separated);
        manifest.push_str(" }");

        let mut checksums_list = Vec::<String>::new();

        for (target, source) in &dest {
            let target = path::Path::new(target);
            let source = path::Path::new(source);
            let metadata = source.metadata().with_path(source)?;

            if metadata.is_dir() {
                for entry in walkdir::WalkDir::new(source).sort_by_file_name() {
                    let entry = entry?;
                    let md = entry.metadata()?;

                    if md.is_dir() {
                        continue;
                    }

                    let entry_pth = entry.path();
                    let target_entry_pathbuf = target.join(entry_pth.strip_prefix(source)?);
                    let target_entry_str =
                        target_entry_pathbuf
                            .to_str()
                            .ok_or(ChiriError::UnrenderablePathError(
                                target_entry_pathbuf.clone(),
                            ))?;

                    if md.is_symlink() {
                        let checksum = format!("\"{target_entry_str}\": \"-\"");
                        checksums_list.push(checksum);
                        continue;
                    }

                    if !md.is_file() {
                        return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                            source.into(),
                        ));
                    }

                    let content = fs::read(entry_pth).with_path(entry_pth)?;
                    let sha256_bytes = sha2::Sha256::digest(content);
                    let sha256_hex = hex::encode(sha256_bytes);
                    let checksum = format!("\"{target_entry_str}\": \"{sha256_hex}\"");
                    checksums_list.push(checksum);
                }

                continue;
            }

            let content = fs::read(source).with_path(source)?;
            let sha256_bytes = sha2::Sha256::digest(content);
            let sha256_hex = hex::encode(sha256_bytes);
            let target_str = target
                .to_str()
                .ok_or(ChiriError::UnrenderablePathError(target.into()))?;
            let checksum = format!("\"{target_str}\": \"{sha256_hex}\"");
            checksums_list.push(checksum);
        }

        let checksums_comma_separated = checksums_list.join(",");

        manifest.push_str("\nfiles: { ");
        manifest.push_str(&checksums_comma_separated);
        manifest.push_str(" }");

        if !url.is_empty() {
            manifest.push_str("\nwww: ");
            manifest.push_str(url);
        }

        manifest.push('\n');

        let manifest_bytes = manifest.as_bytes();
        let manifest_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+MANIFEST"))
                .mode(Some(0o644))
                .size(Some(manifest_bytes.len() as u64))
                .build();
        pkg_archive.start_entry(&manifest_meta)?;
        write_all_data(&mut pkg_archive, manifest_bytes)?;
        pkg_archive.end_entry()?;

        let attributes = Attributes::default();

        for (target, source) in dest {
            let target_pth = path::Path::new(&target);
            let source_pth = path::Path::new(&source);
            let metadata = fs::metadata(&source).with_path(&source)?;

            if metadata.is_dir() {
                add_dir_with_root(&mut pkg_archive, source_pth, target_pth, &attributes)?;
            } else {
                add_file_with_root(&mut pkg_archive, source_pth, target_pth, &attributes)?;
            }
        }

        pkg_archive.finish()?;

        Ok(())
    }
}
