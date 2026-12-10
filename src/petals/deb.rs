use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use tempfile;

use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root, add_file_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
    write_all_data,
};

impl Petal {
    /// emit_deb generates Debian family packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (default `"deb"`)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.copyright (required, nonblank)
    /// * pkg.petal.dependencies (default `""`)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.license (SPDX license expression, required, nonblank)
    /// * pkg.petal.maintainer (required, nonblank)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.priority (default `"optional"`)
    /// * pkg.petal.rev (default `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_deb(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let blank = String::new();
        let deb = String::from("deb");
        let optional = String::from("optional");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let base_dir = petal.get("base_dir").unwrap_or(&deb);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let copyright = petal.get("copyright").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let maintainer = petal.get("maintainer").unwrap_or(&blank);
        let priority = petal.get("priority").unwrap_or(&optional);
        let description = petal.get("description").unwrap_or(&blank);
        let dependencies = petal.get("dependencies").unwrap_or(&blank);
        let url = petal.get("url").unwrap_or(&blank);
        let dest = pkg.dest.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.chipset blank/missing",
            )));
        }

        if copyright.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.copyright blank/missing",
            )));
        }

        if license.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.license blank/missing",
            )));
        }

        if maintainer.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer blank/missing",
            )));
        }

        if description.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.description blank/missing",
            )));
        }

        if priority.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.priority blank",
            )));
        }

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();

        //
        // Generate control.tar.zst
        //

        let control_artifact_pth = t_pth.join("control.tar.zst");
        let control_file =
            fs::File::create(&control_artifact_pth).with_path(&control_artifact_pth)?;
        let mut control_archive = ArchiveWriter::with_filter(
            control_file,
            FormatId::Tar,
            Some(FilterId::Zstd),
            Default::default(),
        )?;

        let mut control = String::from("Package: ");
        control.push_str(name);
        control.push_str("\nVersion: ");
        control.push_str(version);

        if !rev.is_empty() {
            control.push('-');
            control.push_str(rev);
        }

        control.push_str("\nMaintainer: ");
        control.push_str(maintainer);
        control.push_str("\nArchitecture: ");
        control.push_str(chipset);
        control.push_str("\nPriority: ");
        control.push_str(priority);
        control.push_str("\nDescription: ");
        control.push_str(description);

        if !dependencies.is_empty() {
            control.push_str("\nDepends: ");
            control.push_str(dependencies);
        }

        if !url.is_empty() {
            control.push_str("\nHomepage: ");
            control.push_str(url);
        }

        control.push('\n');
        let control_bytes = control.as_bytes();
        let control_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("control"))
                .mode(Some(0o644))
                .size(Some(control_bytes.len() as u64))
                .build();
        control_archive.start_entry(&control_meta)?;
        write_all_data(&mut control_archive, control_bytes)?;
        control_archive.end_entry()?;

        let mut eula = String::from("Files: *");
        eula.push_str("\nCopyright: ");
        eula.push_str(copyright);
        eula.push_str("\nLicense: ");
        eula.push_str(license);
        eula.push('\n');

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
            uid: None,
            gid: None,
            uname: None,
            gname: None,
            atime: None,
            mtime: None,
            nlink: None,
            trailing_dir_slash: Some(true),
            skip_explicit_dirs: None,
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

        let mut basename = format!("{name}_{version}");

        if !rev.is_empty() {
            basename.push('-');
            basename.push_str(rev);
        }

        if !chipset.is_empty() {
            basename.push('_');
            basename.push_str(chipset);
        }

        basename.push_str(".deb");

        let filename = petal.get("filename").unwrap_or(&basename);
        let deb_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&deb_artifacts_root).with_path(&deb_artifacts_root)?;
        let artifact_filename = deb_artifacts_root.join(filename);
        let deb_file = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;
        let mut deb_archive = ArchiveWriter::with_format(deb_file, FormatId::Ar)?;

        let version_bytes = b"2.0\n";
        let version_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("debian-binary"))
                .mode(Some(0o644))
                .size(Some(version_bytes.len() as u64))
                .build();
        deb_archive.start_entry(&version_meta)?;
        write_all_data(&mut deb_archive, version_bytes)?;
        deb_archive.end_entry()?;

        add_file_with_root(
            &mut deb_archive,
            &control_artifact_pth,
            path::Path::new("control.tar.zst"),
            &attributes,
        )?;

        add_file_with_root(
            &mut deb_archive,
            &data_artifact_pth,
            path::Path::new("data.tar.zst"),
            &attributes,
        )?;

        deb_archive.finish()?;

        Ok(())
    }
}
