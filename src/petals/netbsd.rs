use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use md5::Digest;

use std::collections::BTreeMap;
use std::fs;
use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
    recursive_file_size_bytes, write_all_data,
};

impl Petal {
    /// emit_netbsd generates NetBSD family packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (optional)
    /// * pkg.petal.build_date (POSIX strftime, default `""`)
    /// * pkg.petal.build_dependencies (whitespace separated, `""`)
    /// * pkg.petal.categories (space separated)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.compression_format (default `"gzip"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dependencies (whitespace separated, `""`)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.license (NetBSD format, default `""`)
    /// * pkg.petal.maintainer (default `""`)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.opsys (required, nonblank)
    /// * pkg.petal.os_version (required, nonblank)
    /// * pkg.petal.pkg_localbase (default `"/usr/pkg"`)
    /// * pkg.petal.pkgpath (required, nonblank)
    /// * pkg.petal.pkgtools_version (Basic ISO Date, nonblank, default `"20250417"`)
    /// * pkg.petal.conflicts (whitespace separated, `""`)
    /// * pkg.petal.pkg_options (whitespace separated, `""`)
    /// * pkg.petal.prev_pkgpath (default `""`)
    /// * pkg.petal.provides (whitespace separated, `""`)
    /// * pkg.petal.requires (whitespace separated, `""`)
    /// * pkg.petal.rev (default `""`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.supersedes (whitespace separated, `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_netbsd(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let now = time::SystemTime::now();
        let blank = String::new();
        let gzip = String::from("gzip");
        let usr_pkg = String::from("/usr/pkg");
        let pkgtools_20250417 = String::from("20250417");
        let petal = pkg.petal.clone().unwrap_or_default();
        let build_date = petal.get("build_date").unwrap_or(&blank);
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let categories: Vec<&str> = petal
            .get("categories")
            .unwrap_or(&blank)
            .split(' ')
            .filter(|e| !e.is_empty())
            .collect();
        let conflicts: Vec<&str> = petal
            .get("conflicts")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let copyright = petal.get("copyright").unwrap_or(&blank);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let opsys = petal.get("opsys").unwrap_or(&blank);
        let os_version = petal.get("os_version").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let maintainer = petal.get("maintainer").unwrap_or(&blank);
        let pkg_localbase = petal.get("pkg_localbase").unwrap_or(&usr_pkg);
        let pkg_options: Vec<&str> = petal
            .get("pkg_options")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let pkgpath = petal.get("pkgpath").unwrap_or(&blank);
        let pkgtools_version = petal.get("pkgtools_version").unwrap_or(&pkgtools_20250417);
        let prev_pkgpath = petal.get("prev_pkgpath").unwrap_or(&blank);
        let provides: Vec<&str> = petal
            .get("provides")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let requires: Vec<&str> = petal
            .get("requires")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let summary = petal.get("summary").unwrap_or(&blank);
        let supersedes: Vec<&str> = petal
            .get("supersedes")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let description = petal.get("description").unwrap_or(&blank);
        let build_dependencies: Vec<&str> = petal
            .get("build_dependencies")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let dependencies: Vec<&str> = petal
            .get("dependencies")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let url = petal.get("url").unwrap_or(&blank);
        let dest = pkg
            .dest
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(target, source)| (target.trim_start_matches('/').to_string(), source))
            .collect::<BTreeMap<String, String>>();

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

        if opsys.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.opsys blank/missing",
            )));
        }

        if os_version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.os_version blank/missing",
            )));
        }

        if pkgpath.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.pkgpath blank/missing",
            )));
        }

        if pkgtools_version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.pkgtools_version blank",
            )));
        }

        let cf = petal.get("compression_format").unwrap_or(&gzip).as_str();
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
        // Generate COPYRIGHT
        //

        if !copyright.is_empty() {
            let license_name = appdir_pth.join("share").join("doc").join(name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("COPYRIGHT");
            let copying_string = format!("Copyright: {copyright}\n");
            fs::write(&license_file_pth, copying_string).with_path(license_file_pth)?;
        }

        for (target, source) in &dest {
            let target = appdir_pth.join(path::Path::new(&target));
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
        // Generate +CONTENTS
        //

        let mut contents = format!("@cwd {pkg_localbase}\n");
        contents.push_str(&format!("@name {name}-{version}\n"));

        for build_dependency in build_dependencies {
            contents.push_str(&format!("@blddep {build_dependency}\n"));
        }

        for dependency in dependencies {
            contents.push_str(&format!("@pkgdep {dependency}\n"));
        }

        contents.push_str("@comment $NetBSD: PLIST,v 1.107 2025/11/05 09:30:18 wiz Exp $\n");

        for entry in walkdir::WalkDir::new(&appdir_pth)
            .min_depth(1)
            .sort_by_file_name()
        {
            let entry = entry?;
            let entry_pth = entry.path();
            let target = entry_pth.strip_prefix(&appdir_pth)?;
            let target_str = target
                .to_str()
                .ok_or_else(|| ChiriError::UnrenderablePathError(target.into()))?;
            let metadata = entry.metadata()?;

            if !metadata.is_file() {
                continue;
            }

            let bs = fs::read(entry_pth).with_path(entry_pth)?;
            let md5_bytes = md5::Md5::digest(bs);
            let md5_hex = hex::encode(md5_bytes);
            contents.push_str(&format!("{target_str}\n"));
            contents.push_str(&format!("@comment MD5:{md5_hex}\n"));

            // ...
        }

        let ignores = [
            "+COMMENT",
            "+DESC",
            "+INSTALL",
            "+DEINSTALL",
            "+BUILD_VERSION",
            "+BUILD_INFO",
            "+SIZE_PKG",
            "+SIZE_ALL",
        ];

        for ignore in ignores {
            contents.push_str("@ignore\n");
            contents.push_str(&format!("{ignore}\n"));
        }

        let contents_bytes = contents.as_bytes();

        //
        // Generate +COMMENT
        //

        let comment = format!("{summary}\n");
        let comment_bytes = comment.as_bytes();

        //
        // Generate +DESC
        //

        let desc = format!("{description}\n");
        let desc_bytes = desc.as_bytes();

        //
        // Generate +BUILD_INFO
        //

        let mut build_info = String::from("");

        if !build_date.is_empty() {
            build_info.push_str(&format!("BUILD_DATE={build_date}\n"));
        }

        let categories_space_delimited = categories.join(" ");
        build_info.push_str(&format!("{categories_space_delimited}\n"));

        for conflict in conflicts {
            build_info.push_str(&format!("@pkgcfl {conflict}\n"));
        }

        if !url.is_empty() {
            build_info.push_str(&format!("HOMEPAGE={url}\n"));
        }

        build_info.push_str(&format!("LICENSE={license}\n"));
        build_info.push_str(&format!("LOCALBASE={pkg_localbase}\n"));
        build_info.push_str(&format!("MACHINE_ARCH={chipset}\n"));

        if !maintainer.is_empty() {
            build_info.push_str(&format!("MAINTAINER={maintainer}\n"));
        }

        build_info.push_str(&format!("OPSYS={opsys}\n"));
        build_info.push_str(&format!("OS_VERSION={os_version}\n"));

        if !pkg_options.is_empty() {
            let pkg_options_space_delimited = pkg_options.join(" ");
            build_info.push_str(&format!("PKG_OPTIONS={pkg_options_space_delimited}\n"));
        }

        build_info.push_str(&format!("PKGTOOLS_VERSION={pkgtools_version}\n"));

        if !prev_pkgpath.is_empty() {
            build_info.push_str(&format!("PREV_PKGPATH={prev_pkgpath}\n"));
        }

        for provision in provides {
            build_info.push_str(&format!("PROVIDES={provision}\n"));
        }

        for require in requires {
            build_info.push_str(&format!("REQUIRES={require}\n"));
        }

        for supersede in supersedes {
            build_info.push_str(&format!("SUPERSEDES={supersede}\n"));
        }

        let build_info_bytes = build_info.as_bytes();

        //
        // Generate +SIZE_PKG
        //

        let size_pkg = format!("{size_b}\n");
        let size_pkg_bytes = size_pkg.as_bytes();

        //
        // Generate TGZ
        //

        let opsys_lower = opsys.to_lowercase();
        let artifacts_root_basename = format!("{opsys_lower}/{chipset}/{os_version}");
        let base_dir = petal.get("base_dir").unwrap_or(&artifacts_root_basename);
        let netbsd_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&netbsd_artifacts_root).with_path(&netbsd_artifacts_root)?;

        let mut basename = format!("{name}-{version}");

        if !rev.is_empty() {
            basename.push_str(&format!("nb{rev}"));
        }

        basename.push_str(".tgz");

        let filename = petal.get("filename").unwrap_or(&basename);
        let artifact_filename = netbsd_artifacts_root.join(filename);
        let tgz_file = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;
        let mut tgz_archive =
            ArchiveWriter::with_filter(tgz_file, FormatId::Tar, filter, Default::default())?;

        let contents_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+CONTENTS"))
                .mode(Some(0o644))
                .size(Some(contents_bytes.len() as u64))
                .build();
        tgz_archive.start_entry(&contents_meta)?;
        write_all_data(&mut tgz_archive, contents_bytes)?;
        tgz_archive.end_entry()?;

        let comment_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+COMMENT"))
                .mode(Some(0o644))
                .size(Some(comment_bytes.len() as u64))
                .build();
        tgz_archive.start_entry(&comment_meta)?;
        write_all_data(&mut tgz_archive, comment_bytes)?;
        tgz_archive.end_entry()?;

        let desc_meta = EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+DESC"))
            .mode(Some(0o644))
            .size(Some(desc_bytes.len() as u64))
            .build();
        tgz_archive.start_entry(&desc_meta)?;
        write_all_data(&mut tgz_archive, desc_bytes)?;
        tgz_archive.end_entry()?;

        let build_info_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+BUILD_INFO"))
                .mode(Some(0o644))
                .size(Some(build_info_bytes.len() as u64))
                .build();
        tgz_archive.start_entry(&build_info_meta)?;
        write_all_data(&mut tgz_archive, build_info_bytes)?;
        tgz_archive.end_entry()?;

        let size_pkg_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+SIZE_PKG"))
                .mode(Some(0o644))
                .size(Some(size_pkg_bytes.len() as u64))
                .build();
        tgz_archive.start_entry(&size_pkg_meta)?;
        write_all_data(&mut tgz_archive, size_pkg_bytes)?;
        tgz_archive.end_entry()?;

        let attributes = Attributes {
            uid: None,
            gid: None,
            uname: None,
            gname: None,
            atime: None,
            mtime: Some(now),
            nlink: None,
            trailing_dir_slash: None,
            skip_explicit_dirs: Some(true),
        };
        add_dir_with_root(&mut tgz_archive, appdir_pth, "", &attributes)?;
        tgz_archive.finish()?;

        Ok(())
    }
}
