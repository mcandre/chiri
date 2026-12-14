use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::{FilterId, FormatId};
use serde::{self, Deserialize, Serialize};
use tempfile;

use std::collections::BTreeMap;
use std::fs;
use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
};

/// Slackware generates Slackware family packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Slackware {
    base_dir: path::PathBuf,
    chipset: String,
    compressor: String,
    copyright: String,
    dependencies: Vec<String>,
    dest: BTreeMap<String, String>,
    dist: String,
    filename: String,
    license: String,
    name: String,
    rev: String,
    summary: String,
    ts: Option<time::SystemTime>,
    url: String,
    version: String,
}

impl Petal for Slackware {
    /// Options:
    ///
    /// * pkg.base_dir (default `"slackware"`)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.compressor (default `"xz"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.license (default `""`)
    /// * pkg.petal.summary (required, nonblank)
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

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;

        let summary = petal.get("summary").cloned().unwrap_or_default();

        if summary.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary blank/missing",
            )));
        }

        self.summary = summary;

        let compressor = petal
            .get("compressor")
            .cloned()
            .unwrap_or(String::from("xz"));

        if compressor.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.compressor blank",
            )));
        }

        let suffix = match compressor.as_str() {
            "bzip2" => "tbz",
            "gzip" => "tgz",
            "lzma" => "tlz",
            "xz" => "txz",
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {compressor}",
                )));
            }
        };

        self.compressor = compressor;
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(String::from("slackware")));
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.dist = petal.get("dist").cloned().unwrap_or_default();
        self.license = petal.get("license").cloned().unwrap_or_default();
        self.ts = chiri.now;
        self.url = petal.get("url").cloned().unwrap_or_default();

        let mut basename = format!(
            "{}-{}-{}-{}",
            self.name, self.version, self.chipset, self.rev
        );

        if !self.dist.is_empty() {
            basename.push_str(&format!("_{}", self.dist));
        }

        basename.push_str(&format!(".{suffix}"));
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

        let filter: Option<FilterId> = match self.compressor.as_str() {
            "gzip" => Some(FilterId::Gzip),
            "xz" => Some(FilterId::Xz),
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {compressor}",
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

        let mut slack_desc = format!("{}: {}\n", self.name, self.name);
        slack_desc.push_str(&format!("{}: {}\n", self.name, self.summary));
        slack_desc.push_str(&format!("{}: {}\n", self.name, self.url));
        slack_desc.push_str(&format!("{}:\n", self.name));
        slack_desc.push_str(&format!(
            "{}: Dependencies {}\n",
            self.name,
            self.dependencies.join(" ")
        ));
        slack_desc.push_str(&format!("{}\n", self.name));
        slack_desc.push_str(&format!("{}\n", self.name));
        slack_desc.push_str(&format!("{}\n", self.name));
        slack_desc.push_str(&format!("{}\n", self.name));
        slack_desc.push_str(&format!("{}\n", self.name));
        slack_desc.push_str(&format!("{}\n", self.name));

        let slack_desc_file_pth = install_pth.join("slack-desc");
        fs::write(&slack_desc_file_pth, slack_desc).with_path(slack_desc_file_pth)?;

        //
        // Generate LICENSE
        //

        if !self.copyright.is_empty() || !self.license.is_empty() {
            let mut eula = String::new();

            if !self.copyright.is_empty() {
                eula.push_str(&format!("Copyright: {}\n", self.copyright));
            }

            if !self.license.is_empty() {
                eula.push_str(&format!("License: {}\n", self.license));
            }

            let license_name = appdir_pth
                .join("usr")
                .join("doc")
                .join(format!("{}-{}", self.name, self.version));
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("LICENSE");
            fs::write(&license_file_pth, eula).with_path(license_file_pth)?;
        }

        for (target, source) in dest {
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

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive = ArchiveWriter::with_filter(f, FormatId::Tar, filter, Default::default())?;

        let attributes = Attributes {
            mtime: Some(self.ts.unwrap()),
            trailing_dir_slash: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut archive, appdir_pth, "", &attributes)?;
        archive.finish()?;

        Ok(())
    }
}
