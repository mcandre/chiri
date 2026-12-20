use hex;
use itertools::Itertools;
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use serde::{self, Deserialize, Serialize};
use sha2::Digest;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
    recursive_file_size_bytes, write_all_data,
};

/// Dragonfly generates Dragonfly BSD packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Dragonfly {
    base_dir: path::PathBuf,
    chipset: String,
    chipset_abi: String,
    chipset_bitness: String,
    chipset_distro: String,
    chipset_version: String,
    dependencies: Vec<String>,
    description: String,
    dest: BTreeMap<String, String>,
    filename: String,
    license_logic: String,
    licenses: Vec<String>,
    maintainer: String,
    name: String,
    origin: String,
    prefix: String,
    rev: String,
    summary: String,
    url: String,
    version: String,
}

impl Petal for Dragonfly {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.license (comma delimited, default `""`)
    /// * pkg.petal.license_logic ("single", "and", "or", default `""`)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, required, nonblank)
    /// * pkg.petal.origin (required, nonblank)
    /// * pkg.petal.prefix (default `"/usr/local"`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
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

        let summary = petal.get("summary").cloned().unwrap_or_default();

        if summary.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary blank/missing",
            )));
        }

        self.summary = summary;

        let description = petal.get("description").cloned().unwrap_or_default();

        if description.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.description blank/missing",
            )));
        }

        self.description = description;

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        let chipset_parts = chipset.split(':').collect::<Vec<&str>>();

        if chipset_parts.len() < 2 {
            return Err(ChiriError::ValidationError(format!(
                "invalid dragonfly chipset: {chipset}"
            )));
        }

        self.chipset_distro = chipset_parts[0].to_string();
        self.chipset_version = chipset_parts[1].to_string();
        self.chipset_abi = if chipset_parts.len() >= 3 {
            chipset_parts[2].to_string()
        } else {
            String::from("")
        };
        self.chipset_bitness = if chipset_parts.len() >= 4 {
            chipset_parts[3].to_string()
        } else {
            String::from("")
        };
        self.chipset = chipset;

        let maintainer = petal.get("maintainer").cloned().unwrap_or_default();

        if maintainer.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer blank/missing",
            )));
        }

        self.maintainer = maintainer;

        let origin = petal.get("origin").cloned().unwrap_or_default();

        if origin.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.origin blank/missing",
            )));
        }

        self.origin = origin;

        let prefix = petal
            .get("prefix")
            .cloned()
            .unwrap_or(String::from("/usr/local"));

        if prefix.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.prefix blank",
            )));
        }

        self.prefix = prefix;

        let licenses: Vec<String> = petal
            .get("license")
            .cloned()
            .unwrap_or_default()
            .split(',')
            .filter(|e| !e.is_empty())
            .map(|e| e.to_string())
            .collect();
        let license_logic = petal.get("license_logic").cloned().unwrap_or_default();

        if licenses.len() > 1 && (license_logic.is_empty() || license_logic == "single") {
            return Err(ChiriError::ValidationError(String::from(
                "clarify petal.license_logic (e.g. \"and\", \"or\"), when using multiple licenses",
            )));
        }

        self.licenses = licenses;
        self.license_logic = license_logic;
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg
            .dest
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(target, source)| (format!("/{}", target.trim_start_matches('/')), source))
            .collect::<BTreeMap<String, String>>();
        self.rev = pkg.rev.clone().unwrap_or_default();
        self.url = petal.get("url").cloned().unwrap_or_default();
        let mut artifacts_root = self.chipset_distro.clone();

        if self.chipset_version != "*" {
            artifacts_root.push_str(&format!("-{}", self.chipset_version));
        }

        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(artifacts_root));

        let mut basename = format!("{}-{}", self.name, self.version);

        if !self.rev.is_empty() {
            basename.push_str(&format!("_{}", self.rev));
        }

        basename.push_str(".pkg");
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
        let dependencies = self.dependencies.clone();
        let dest = self.dest.clone();

        //
        // Generate +MANIFEST
        //

        let mut manifest = format!("name: {}\n", self.name);
        manifest.push_str(&format!("version: {}\n", self.version));

        if !self.rev.is_empty() {
            manifest.push_str(&format!("revision: {}\n", self.rev));
        }

        manifest.push_str(&format!("maintainer: {}\n", self.maintainer));
        manifest.push_str(&format!("origin: {}\n", self.origin));
        manifest.push_str(&format!("comment: {}\n", self.summary));
        manifest.push_str(&format!("desc: {}\n", self.description));
        manifest.push_str(&format!("abi: {}\n", self.chipset));
        manifest.push_str(&format!("prefix: {}\n", self.prefix));

        if self.chipset_abi.is_empty() {
            manifest.push_str("NO_ARCH: yes\n");
        }

        if !dependencies.is_empty() {
            manifest.push_str("deps: {\n");

            for dependency in dependencies {
                manifest.push_str(&format!("    {}\n", dependency));
            }

            manifest.push_str("}\n");
        }

        if !self.license_logic.is_empty() && self.license_logic != "single" {
            manifest.push_str(&format!("licenselogic: {}\n", self.license_logic));
        }

        if !self.licenses.is_empty() {
            manifest.push_str("licenses: [\n");

            let licenses_multiline = self
                .licenses
                .iter()
                .map(|e| format!("    \"{e}\""))
                .join(",\n");

            manifest.push_str(&format!("{}\n", licenses_multiline));
            manifest.push_str("]\n");
        }

        let mut total_size_b = 0u64;

        for source in self.dest.values() {
            total_size_b += recursive_file_size_bytes(source)?;
        }

        manifest.push_str(&format!("flatsize: {}\n", total_size_b));
        let mut directories_set = HashSet::<String>::new();

        for (target, source) in &dest {
            let target = path::Path::new(&target);
            let source = path::Path::new(&source);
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

        let directories_multiline: String = directories_set
            .iter()
            .map(|e| format!("    \"{e}\": y"))
            .join(",\n");

        manifest.push_str("directories: {\n");
        manifest.push_str(&format!("{}\n", directories_multiline));
        manifest.push_str("}\n");

        let mut checksums_list = Vec::<String>::new();

        for (target, source) in &dest {
            let target = path::Path::new(&target);
            let source = path::Path::new(&source);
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
            let checksum = format!("    \"{target_str}\": \"{sha256_hex}\"");
            checksums_list.push(checksum);
        }

        let checksums_multiline = checksums_list.join(",\n");

        manifest.push_str("files: {\n");
        manifest.push_str(&format!("{}\n", checksums_multiline));
        manifest.push_str("}\n");

        if !self.url.is_empty() {
            manifest.push_str(&format!("www: {}\n", self.url));
        }

        let manifest_bytes = manifest.as_bytes();

        //
        // Generate PKG
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive =
            ArchiveWriter::with_filter(f, FormatId::Tar, Some(FilterId::Zstd), Default::default())?;

        let manifest_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+MANIFEST"))
                .mode(Some(0o644))
                .size(Some(manifest_bytes.len() as u64))
                .build();
        archive.start_entry(&manifest_meta)?;
        write_all_data(&mut archive, manifest_bytes)?;
        archive.end_entry()?;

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
