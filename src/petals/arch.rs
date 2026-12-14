use flate2::Compression;
use flate2::write::GzEncoder;
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use serde::{self, Deserialize, Serialize};
use sha2::Digest;
use tempfile;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;

#[cfg(unix)]
use walkdir::os::unix::MetadataExt;

use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    recursive_file_size_bytes, write_all_data,
};

/// Arch generates Arch Linux family packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Arch {
    base_dir: path::PathBuf,
    chipset: String,
    compressor: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    dest: BTreeMap<String, String>,
    epoch: String,
    filename: String,
    license: String,
    name: String,
    packager: String,
    provides: Vec<String>,
    replaces: Vec<String>,
    rev: String,
    summary: String,
    ts: Option<time::SystemTime>,
    url: String,
    version: String,
}

impl Petal for Arch {
    /// Options:
    ///
    /// * pkg.base_dir (default `"arch"`)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.conflicts (`[]`)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.compressor (default `"zstd"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.epoch (default `""`)
    /// * pkg.petal.license (SPDX license expression, required, nonblank)
    /// * pkg.petal.packager (default `""`)
    /// * pkg.petal.summary (default `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.provides (default `[]`)
    /// * pkg.replaces (default `[]`)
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

        let license = petal.get("license").cloned().unwrap_or_default();

        if license.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.license blank/missing",
            )));
        }

        self.license = license;

        let compressor = petal
            .get("compressor")
            .cloned()
            .unwrap_or(String::from("zstd"));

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
                    "unknown compression format: {compressor}",
                )));
            }
        };

        self.compressor = compressor;
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(String::from("arch")));
        self.conflicts = pkg.conflicts.clone().unwrap_or_default();
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.epoch = petal.get("epoch").cloned().unwrap_or_default();
        self.packager = petal.get("packager").cloned().unwrap_or_default();
        self.provides = pkg.provides.clone().unwrap_or_default();
        self.replaces = pkg.replaces.clone().unwrap_or_default();
        self.summary = petal.get("summary").cloned().unwrap_or_default();
        self.ts = chiri.now;
        self.url = petal.get("url").cloned().unwrap_or_default();
        let basename = format!(
            "{}-{}-{}-{}.pkg.tar{}",
            self.name, self.version, self.rev, self.chipset, suffix
        );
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
        let name = self.name.clone();
        let ts = self.ts.unwrap();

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

        //
        // Generate AppDir
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let appdir_pth = t_pth.join("AppDir");
        fs::create_dir_all(&appdir_pth).with_path(&appdir_pth)?;

        //
        // Generate COPYING
        //

        if !self.copyright.is_empty() {
            let license_name = appdir_pth
                .join("usr")
                .join("share")
                .join("licenses")
                .join(name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("COPYING");
            let copying_string = format!("Copyright: {}\n", self.copyright);
            fs::write(&license_file_pth, copying_string).with_path(license_file_pth)?;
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

        let size_b = recursive_file_size_bytes(&appdir_pth)?;

        //
        // Generate .PKGINFO
        //

        let mut pkginfo = format!("# Generated by chiri {}\n", env!("CARGO_PKG_VERSION"));
        pkginfo.push_str(&format!("pkgname = {}\n", self.name));
        pkginfo.push_str(&format!("pkgbase = {}\n", self.name));
        pkginfo.push_str("pkgver = ");

        if !self.epoch.is_empty() {
            pkginfo.push_str(&format!("{}:", self.epoch));
        }

        pkginfo.push_str(&format!("{}-{}\n", self.version, self.rev));

        if !self.summary.is_empty() {
            pkginfo.push_str(&format!("pkgdesc = {}\n", self.summary));
        }

        if !self.url.is_empty() {
            pkginfo.push_str(&format!("url = {}\n", self.url));
        }

        let ts_epoch = ts.duration_since(time::UNIX_EPOCH)?.as_secs();
        pkginfo.push_str(&format!("builddate = {ts_epoch}\n"));

        if !self.packager.is_empty() {
            pkginfo.push_str(&format!("packager = {}\n", self.packager));
        }
        pkginfo.push_str(&format!("size = {size_b}\n"));
        pkginfo.push_str(&format!("arch = {}\n", self.chipset));
        pkginfo.push_str(&format!("license = {}\n", self.license));

        for replacement in self.replaces.clone() {
            pkginfo.push_str(&format!("replaces = {replacement}\n"));
        }

        for conflict in self.conflicts.clone() {
            pkginfo.push_str(&format!("conflict = {conflict}\n"));
        }

        for provision in self.provides.clone() {
            pkginfo.push_str(&format!("provides = {provision}\n"));
        }

        for dependency in self.dependencies.clone() {
            pkginfo.push_str(&format!("depend = {dependency}\n"));
        }

        let pkginfo_bytes = pkginfo.as_bytes();
        let pkginfo_b = pkginfo_bytes.len();
        let pkginfo_sha256_bytes = sha2::Sha256::digest(pkginfo_bytes);
        let pkginfo_sha256_hex = hex::encode(pkginfo_sha256_bytes);

        //
        // Generate .MTREE
        //

        let mut mtree = String::from("#mtree\n");
        mtree.push_str("/set type=file uid=0 gid=0 mode=644\n");
        mtree.push_str(&format!(
            "./.PKGINFO time={ts_epoch}.0 size={pkginfo_b} sha256digest={pkginfo_sha256_hex}\n"
        ));

        for entry in walkdir::WalkDir::new(&appdir_pth)
            .min_depth(1)
            .sort_by_file_name()
        {
            let entry = entry?;
            let pth = entry.path();
            let pth_clean = pth.strip_prefix(&appdir_pth)?;
            let pth_clean_str = pth_clean
                .to_str()
                .ok_or_else(|| ChiriError::UnrenderablePathError(pth_clean.into()))?;
            let metadata = entry.metadata()?;

            if !metadata.is_dir() && !metadata.is_symlink() && !metadata.is_file() {
                return Err(ChiriError::UnsupportedFileSystemFileTypeError(pth.into()));
            }

            let mode = if metadata.is_dir() {
                0o755
            } else if metadata.is_symlink() {
                0o777
            } else {
                #[cfg(unix)]
                {
                    metadata.mode() & 0o777
                }

                #[cfg(not(unix))]
                {
                    0o644
                }
            };

            mtree.push_str(&format!("./{} time={} ", pth_clean_str, ts_epoch));

            if metadata.is_dir() {
                mtree.push_str(&format!("mode={mode:o} type=dir"));
            } else if metadata.is_symlink() {
                let link_target = fs::read_link(pth).with_path(pth)?;
                let link_str = link_target
                    .to_str()
                    .ok_or_else(|| ChiriError::UnrenderablePathError(link_target.clone()))?;
                mtree.push_str(&format!("type=link link={link_str}"));
            } else if metadata.is_file() {
                let size_b = metadata.len();
                let content = fs::read(pth).with_path(pth)?;
                let sha256_bytes = sha2::Sha256::digest(&content);
                let sha256_hex = hex::encode(sha256_bytes);
                mtree.push_str(&format!(
                    "mode={mode:o} size={size_b} sha256digest={sha256_hex}"
                ));
            }

            mtree.push('\n');
        }

        let mtree_bytes = mtree.as_bytes();

        let mut mtree_gz_encoder = GzEncoder::new(Vec::new(), Compression::default());
        mtree_gz_encoder.write_all(mtree_bytes).with_path("<tmp>")?;
        let mtree_gz_bytes = mtree_gz_encoder.finish().with_path("<tmp>")?;

        //
        // Generate Tarball
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive = ArchiveWriter::with_filter(f, FormatId::Tar, filter, Default::default())?;

        let mtree_meta = EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(".MTREE"))
            .mode(Some(0o644))
            .size(Some(mtree_gz_bytes.len() as u64))
            .build();
        archive.start_entry(&mtree_meta)?;
        write_all_data(&mut archive, &mtree_gz_bytes)?;
        archive.end_entry()?;

        let pkginfo_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(".PKGINFO"))
                .mode(Some(0o644))
                .size(Some(pkginfo_bytes.len() as u64))
                .build();
        archive.start_entry(&pkginfo_meta)?;
        write_all_data(&mut archive, pkginfo_bytes)?;
        archive.end_entry()?;

        let attributes = Attributes {
            mtime: Some(ts),
            trailing_dir_slash: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut archive, appdir_pth, "", &attributes)?;
        archive.finish()?;

        Ok(())
    }
}
