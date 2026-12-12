use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::{FilterId, FormatId};
use tempfile;

use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
};

impl Petal {
    /// emit_slackware generates Slackware packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (default `"slackware"`)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.compression_format (default `"xz"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dependencies (unautomated, comma separated, default `""`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.license (default `""`)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.rev (required, nonblank)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_slackware(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let now = chiri.now.unwrap();
        let blank = String::new();
        let slackware = String::from("slackware");
        let xz = String::from("xz");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let base_dir = petal.get("base_dir").unwrap_or(&slackware);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let cf = petal.get("compression_format").unwrap_or(&xz).as_str();
        let copyright = petal.get("copyright").unwrap_or(&blank);
        let dist = petal.get("dist").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let dependencies = petal.get("dependencies").unwrap_or(&blank);
        let summary = petal.get("summary").unwrap_or(&blank);
        let url = petal.get("url").unwrap_or(&blank);
        let dest = pkg.dest.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.chipset blank/missing",
            )));
        }

        if summary.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary blank/missing",
            )));
        }

        if cf.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.compression_format blank",
            )));
        }

        let suffix = match cf {
            "bzip2" => "tbz",
            "gzip" => "tgz",
            "lzma" => "tlz",
            "xz" => "txz",
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {cf}"
                )));
            }
        };

        let filter: Option<FilterId> = match cf {
            "gzip" => Some(FilterId::Gzip),
            "xz" => Some(FilterId::Xz),
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {cf}"
                )));
            }
        };

        //
        // Generate AppDir
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let appdir_pth = t_pth.join("AppDir");
        fs::create_dir_all(&appdir_pth).with_path(&appdir_pth)?;

        //
        // Generate install/
        //

        let install_pth = appdir_pth.join("install");
        fs::create_dir_all(&install_pth).with_path(&install_pth)?;

        //
        // Generate slack-desc
        //

        let mut slack_desc = format!("{name}: {name}\n");
        slack_desc.push_str(&format!("{name}: {summary}\n"));
        slack_desc.push_str(&format!("{name}: {url}\n"));
        slack_desc.push_str(&format!("{name}:\n"));
        slack_desc.push_str(&format!("{name}: Dependencies {dependencies}\n"));
        slack_desc.push_str(&format!("{name}\n"));
        slack_desc.push_str(&format!("{name}\n"));
        slack_desc.push_str(&format!("{name}\n"));
        slack_desc.push_str(&format!("{name}\n"));
        slack_desc.push_str(&format!("{name}\n"));
        slack_desc.push_str(&format!("{name}\n"));

        let slack_desc_file_pth = install_pth.join("slack-desc");
        fs::write(&slack_desc_file_pth, slack_desc).with_path(slack_desc_file_pth)?;

        //
        // Generate LICENSE
        //

        if !copyright.is_empty() || !license.is_empty() {
            let mut eula = String::new();

            if !copyright.is_empty() {
                eula.push_str(&format!("Copyright: {copyright}\n"));
            }

            if !license.is_empty() {
                eula.push_str(&format!("License: {license}\n"));
            }

            let license_name = appdir_pth
                .join("usr")
                .join("doc")
                .join(format!("{name}-{version}"));
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("LICENSE");
            fs::write(&license_file_pth, eula).with_path(license_file_pth)?;
        }

        for (target, source) in &dest {
            let target = appdir_pth.join(target.trim_start_matches('/'));
            let source = path::Path::new(&source);
            let metadata = source.metadata().with_path(source)?;

            if metadata.is_dir() {
                for entry in walkdir::WalkDir::new(source).sort_by_file_name() {
                    let entry = entry?;
                    let entry_pth = entry.path();
                    let md = entry.metadata()?;

                    if md.is_dir() {
                        continue;
                    }

                    if !md.is_symlink() && !md.is_file() {
                        return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                            entry_pth.into(),
                        ));
                    }

                    let entry_adoptee = target.join(entry_pth.strip_prefix(source)?);
                    let entry_adoptive_parent = entry_adoptee
                        .parent()
                        .ok_or(ChiriError::ParentLookupError(entry_adoptee.clone()))?;
                    fs::create_dir_all(entry_adoptive_parent).with_path(entry_adoptive_parent)?;
                    fs::copy(entry_pth, &entry_adoptee).map_err(|e| ChiriError::CopyError {
                        source: e,
                        origin: entry_pth.into(),
                        destination: entry_adoptee.clone(),
                    })?;
                }
            } else {
                let target_parent = target
                    .parent()
                    .ok_or(ChiriError::ParentLookupError(target.clone()))?;
                fs::create_dir_all(target_parent).with_path(target_parent)?;
                fs::copy(source, &target).map_err(|e| ChiriError::CopyError {
                    source: e,
                    origin: source.into(),
                    destination: target.clone(),
                })?;
            }
        }

        //
        // Generate tarball
        //

        let mut basename = format!("{name}-{version}-{chipset}-{rev}");

        if !dist.is_empty() {
            basename.push_str(&format!("_{dist}"));
        }

        basename.push_str(&format!(".{suffix}"));
        let filename = petal.get("filename").unwrap_or(&basename);
        let tarball_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&tarball_artifacts_root).with_path(&tarball_artifacts_root)?;
        let artifact_filename = tarball_artifacts_root.join(filename);
        let tarball_file = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;
        let mut tarball_archive =
            ArchiveWriter::with_filter(tarball_file, FormatId::Tar, filter, Default::default())?;

        let attributes = Attributes {
            mtime: Some(now),
            trailing_dir_slash: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut tarball_archive, appdir_pth, "", &attributes)?;
        tarball_archive.finish()?;

        Ok(())
    }
}
