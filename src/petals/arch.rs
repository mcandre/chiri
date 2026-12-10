use flate2::Compression;
use flate2::write::GzEncoder;
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use sha2::Digest;
use tempfile;

use std::fs;
use std::io::Write;

#[cfg(unix)]
use walkdir::os::unix::MetadataExt;

use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
    recursive_file_size_bytes, write_all_data,
};

impl Petal {
    /// emit_arch generates Arch Linux family packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (default `"arch"`)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.compression_format (default `"zstd"`)
    /// * pkg.petal.conflict (whitespace separated, default `""`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dependencies (whitespace separated, default `""`)
    /// * pkg.petal.epoch (default `""`)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.license (SPDX license expression, required, nonblank)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.packager (default `""`)
    /// * pkg.petal.provides (whitespace separated, default `""`)
    /// * pkg.petal.replaces (whitespace separated, default `""`)
    /// * pkg.petal.rev (required, nonblank)
    /// * pkg.petal.summary (default `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_arch(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let now = time::SystemTime::now();
        let blank = String::new();
        let arch = String::from("arch");
        let zstd = String::from("zstd");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let epoch = petal.get("epoch").unwrap_or(&blank);
        let base_dir = petal.get("base_dir").unwrap_or(&arch);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let cf = petal.get("compression_format").unwrap_or(&zstd).as_str();
        let conflict: Vec<&str> = petal
            .get("conflict")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let copyright = petal.get("copyright").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let packager = petal.get("packager").unwrap_or(&blank);
        let provides: Vec<&str> = petal
            .get("provides")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let summary = petal.get("summary").unwrap_or(&blank);
        let replaces: Vec<&str> = petal
            .get("replaces")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let url = petal.get("url").unwrap_or(&blank);
        let dependencies: Vec<&str> = petal
            .get("dependencies")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let dest = pkg.dest.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.chipset blank/missing",
            )));
        }

        if license.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.license blank/missing",
            )));
        }

        if rev.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.rev blank/missing",
            )));
        }

        let suffix = match cf {
            "gzip" => "gz",
            "none" => "",
            "xz" => "xz",
            "zstd" => "zst",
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

        if !copyright.is_empty() {
            let license_name = appdir_pth
                .join("usr")
                .join("share")
                .join("licenses")
                .join(name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("COPYING");
            let copying_string = format!("Copyright: {copyright}\n");
            fs::write(&license_file_pth, copying_string).with_path(license_file_pth)?;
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

        let size_b = recursive_file_size_bytes(&appdir_pth)?;

        //
        // Generate .PKGINFO
        //

        let chiri_version = env!("CARGO_PKG_VERSION");
        let mut pkginfo = format!("# Generated by chiri {chiri_version}");
        pkginfo.push_str(&format!("\npkgname = {name}"));
        pkginfo.push_str(&format!("\npkgbase = {name}"));
        pkginfo.push_str("\npkgver = ");

        if !epoch.is_empty() {
            pkginfo.push_str(&format!("{epoch}:"));
        }

        pkginfo.push_str(&format!("{version}-{rev}"));

        if !summary.is_empty() {
            pkginfo.push_str(&format!("\npkgdesc = {summary}"));
        }

        if !url.is_empty() {
            pkginfo.push_str(&format!("\nurl = {url}"));
        }

        let now_epoch = now.duration_since(time::UNIX_EPOCH)?.as_secs();
        pkginfo.push_str(&format!("\nbuilddate = {now_epoch}"));

        if !packager.is_empty() {
            pkginfo.push_str(&format!("\npackager = {packager}"));
        }
        pkginfo.push_str(&format!("\nsize = {size_b}"));
        pkginfo.push_str(&format!("\narch = {chipset}"));
        pkginfo.push_str(&format!("\nlicense = {license}"));

        for replacement in replaces {
            pkginfo.push_str(&format!("\nreplaces = {replacement}"));
        }

        for c in conflict {
            pkginfo.push_str(&format!("\nconflict = {c}"));
        }

        for provision in provides {
            pkginfo.push_str(&format!("\nprovides = {provision}"));
        }

        for dependency in dependencies {
            pkginfo.push_str(&format!("\ndepend = {dependency}"));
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
            "./.PKGINFO time={now_epoch}.0 size={pkginfo_b} sha256digest={pkginfo_sha256_hex}\n"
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

            mtree.push_str(&format!("./{} time={} ", pth_clean_str, now_epoch,));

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
        // Generate PKG.TAR.ZST
        //

        let mut basename = format!("{name}-{version}-{rev}-{chipset}.pkg.tar");

        if !suffix.is_empty() {
            basename.push_str(&format!(".{suffix}"));
        }

        let filename = petal.get("filename").unwrap_or(&basename);

        let pkg_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&pkg_artifacts_root).with_path(&pkg_artifacts_root)?;
        let pkg_artifact_pth = pkg_artifacts_root.join(filename);
        let pkg_file = fs::File::create(&pkg_artifact_pth).with_path(&pkg_artifact_pth)?;
        let mut pkg_archive =
            ArchiveWriter::with_filter(pkg_file, FormatId::Tar, filter, Default::default())?;

        let mtree_meta = EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(".MTREE"))
            .mode(Some(0o644))
            .size(Some(mtree_gz_bytes.len() as u64))
            .build();
        pkg_archive.start_entry(&mtree_meta)?;
        write_all_data(&mut pkg_archive, &mtree_gz_bytes)?;
        pkg_archive.end_entry()?;

        let pkginfo_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(".PKGINFO"))
                .mode(Some(0o644))
                .size(Some(pkginfo_bytes.len() as u64))
                .build();
        pkg_archive.start_entry(&pkginfo_meta)?;
        write_all_data(&mut pkg_archive, pkginfo_bytes)?;
        pkg_archive.end_entry()?;

        let attributes = Attributes {
            uid: None,
            gid: None,
            uname: None,
            gname: None,
            atime: None,
            mtime: Some(now),
            nlink: None,
            trailing_dir_slash: Some(true),
            skip_explicit_dirs: None,
        };
        add_dir_with_root(&mut pkg_archive, appdir_pth, "", &attributes)?;
        pkg_archive.finish()?;

        Ok(())
    }
}
