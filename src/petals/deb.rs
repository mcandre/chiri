use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use serde::{self, Deserialize, Serialize};
use tempfile;

use std::collections::BTreeMap;
use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
    write_all_data,
};

/// Deb generates Debian family packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Deb {
    base_dir: path::PathBuf,
    chipset: String,
    copyright: String,
    dependencies: Vec<String>,
    description: String,
    dest: BTreeMap<String, String>,
    filename: String,
    license: String,
    maintainer: String,
    name: String,
    priority: String,
    rev: String,
    url: String,
    version: String,
}

impl Petal for Deb {
    /// Options:
    ///
    /// * pkg.base_dir (default `"deb"`)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.copyright (required, nonblank)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.license (SPDX license expression, required, nonblank)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, required, nonblank)
    /// * pkg.petal.priority (default `"optional"`)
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

        let description = petal.get("description").cloned().unwrap_or_default();

        if description.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "description blank/missing",
            )));
        }

        self.description = description;

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;

        let copyright = petal.get("copyright").cloned().unwrap_or_default();

        if copyright.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.copyright blank/missing",
            )));
        }

        self.copyright = copyright;

        let license = petal.get("license").cloned().unwrap_or_default();

        if license.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.license blank/missing",
            )));
        }

        self.license = license;

        let maintainer = petal.get("maintainer").cloned().unwrap_or_default();

        if maintainer.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer blank/missing",
            )));
        }

        self.maintainer = maintainer;

        let priority = petal
            .get("priority")
            .cloned()
            .unwrap_or(String::from("optional"));

        if priority.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.priority blank",
            )));
        }

        self.priority = priority;
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(String::from("deb")));
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.rev = pkg.rev.clone().unwrap_or_default();
        self.url = petal.get("url").cloned().unwrap_or_default();
        let mut basename = format!("{}_{}", self.name, self.version);

        if !self.rev.is_empty() {
            basename.push_str(&format!("-{}", self.rev));
        }

        if !self.chipset.is_empty() {
            basename.push_str(&format!("_{}", self.chipset));
        }

        basename.push_str(".deb");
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
        let dest = self.dest.clone();

        //
        // Generate control.tar.zst
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let control_artifact_pth = t_pth.join("control.tar.zst");
        let control_file =
            fs::File::create(&control_artifact_pth).with_path(&control_artifact_pth)?;
        let mut control_archive = ArchiveWriter::with_filter(
            control_file,
            FormatId::Tar,
            Some(FilterId::Zstd),
            Default::default(),
        )?;

        let mut control = format!("Package: {}\n", self.name);
        control.push_str(&format!("Version: {}", self.version));

        if !self.rev.is_empty() {
            control.push_str(&format!("-{}", self.rev));
        }

        control.push('\n');
        control.push_str(&format!("Maintainer: {}\n", self.maintainer));
        control.push_str(&format!("Architecture: {}\n", self.chipset));
        control.push_str(&format!("Priority: {}\n", self.priority));
        control.push_str(&format!("Description: {}\n", self.description));

        if !self.dependencies.is_empty() {
            control.push_str(&format!("Depends: {}\n", self.dependencies.join(",")));
        }

        if !self.url.is_empty() {
            control.push_str(&format!("Homepage: {}\n", self.url));
        }

        let control_bytes = control.as_bytes();
        let control_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("control"))
                .mode(Some(0o644))
                .size(Some(control_bytes.len() as u64))
                .build();
        control_archive.start_entry(&control_meta)?;
        write_all_data(&mut control_archive, control_bytes)?;
        control_archive.end_entry()?;

        let mut eula = String::from("Files: *\n");
        eula.push_str(&format!("Copyright: {}\n", self.copyright));
        eula.push_str(&format!("License: {}\n", self.license));
        let eula_bytes = eula.as_bytes();
        let eula_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("copyright"))
                .mode(Some(0o644))
                .size(Some(eula_bytes.len() as u64))
                .build();
        control_archive.start_entry(&eula_meta)?;
        write_all_data(&mut control_archive, eula_bytes)?;
        control_archive.end_entry()?;
        control_archive.finish()?;

        //
        // Generate data.tar.zst
        //

        let data_artifact_pth = t_pth.join("data.tar.zst");
        let data_file = fs::File::create(&data_artifact_pth).with_path(&data_artifact_pth)?;
        let mut data_archive = ArchiveWriter::with_filter(
            data_file,
            FormatId::Tar,
            Some(FilterId::Zstd),
            Default::default(),
        )?;

        let attributes = Attributes {
            trailing_dir_slash: Some(true),
            ..Default::default()
        };

        for (target, source) in dest {
            let metadata = fs::metadata(&source).with_path(&source)?;
            let source_pth = path::Path::new(&source);
            let target_pth = path::Path::new(&target);

            if metadata.is_dir() {
                add_dir_with_root(&mut data_archive, source_pth, target_pth, &attributes)?;
            } else {
                add_file_with_root(&mut data_archive, source_pth, target_pth, &attributes)?;
            }
        }

        data_archive.finish()?;

        //
        // Generate DEB
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive = ArchiveWriter::with_format(f, FormatId::Ar)?;

        let version_bytes = b"2.0\n";
        let version_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("debian-binary"))
                .mode(Some(0o644))
                .size(Some(version_bytes.len() as u64))
                .build();
        archive.start_entry(&version_meta)?;
        write_all_data(&mut archive, version_bytes)?;
        archive.end_entry()?;

        add_file_with_root(
            &mut archive,
            &control_artifact_pth,
            path::Path::new("control.tar.zst"),
            &attributes,
        )?;

        add_file_with_root(
            &mut archive,
            &data_artifact_pth,
            path::Path::new("data.tar.zst"),
            &attributes,
        )?;

        archive.finish()?;

        Ok(())
    }
}
