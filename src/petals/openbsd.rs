use base64::{Engine as _, engine::general_purpose::STANDARD};
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata, Owner};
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
    write_all_data,
};

impl Petal {
    /// emit_openbsd generates OpenBSD family packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (optional)
    /// * pkg.petal.binary_url (default `""`)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.conflicts (whitespace separated, `""`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dependencies (whitespace separated, `""`)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.epoch (default `""`)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.flavors (default `""`)
    /// * pkg.petal.global_version (default `"0"`)
    /// * pkg.petal.license (default `""`)
    /// * pkg.petal.maintainer (default `""`)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.opsys (nonblank, default `"OpenBSD"`)
    /// * pkg.petal.os_version (default `""`)
    /// * pkg.petal.permit_package (default `"no"`)
    /// * pkg.petal.pkg_localbase (nonblank, default `"/usr/local"`)
    /// * pkg.petal.pkg_removable_dirs (whitespace separated, default `""`)
    /// * pkg.petal.pkgpath (whitespace separated, required, nonempty)
    /// * pkg.petal.rev (default `""`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    /// * pkg.petal.wantlib (whitespace separated, default `""`)
    pub fn emit_openbsd(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let now = time::SystemTime::now();
        let now_epoch = now.duration_since(time::UNIX_EPOCH)?.as_secs();
        let blank = String::new();
        let no = String::from("no");
        let openbsd = String::from("OpenBSD");
        let usr_local = String::from("/usr/local");
        let zero = String::from("0");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let global_version = petal.get("global_version").unwrap_or(&zero);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let epoch = petal.get("epoch").unwrap_or(&blank);
        let flavors = petal.get("flavors").unwrap_or(&blank);
        let permit_package = petal.get("permit_package").unwrap_or(&no);
        let conflicts: Vec<&str> = petal
            .get("conflicts")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let copyright = petal.get("copyright").unwrap_or(&blank);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let opsys = petal.get("opsys").unwrap_or(&openbsd);
        let os_version = petal.get("os_version").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let maintainer = petal.get("maintainer").unwrap_or(&blank);
        let pkg_localbase = petal.get("pkg_localbase").unwrap_or(&usr_local);
        let pkg_removable_dirs: Vec<String> = petal
            .get("pkg_removable_dirs")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .map(|e| {
                if e.ends_with('/') {
                    e.to_string()
                } else {
                    format!("{e}/")
                }
            })
            .collect();
        let pkgpaths: Vec<&str> = petal
            .get("pkgpath")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let summary = petal.get("summary").unwrap_or(&blank);
        let description = petal.get("description").unwrap_or(&blank);
        let dependencies: Vec<&str> = petal
            .get("dependencies")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let wantlibs: Vec<&str> = petal
            .get("wantlib")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let url = petal.get("url").unwrap_or(&blank);
        let binary_url = petal.get("binary_url").unwrap_or(&blank);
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
                "petal.opsys blank",
            )));
        }

        if pkg_localbase.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.pkg_localbase blank",
            )));
        }

        if pkgpaths.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.pkgpath empty/missing",
            )));
        }

        if global_version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.global_version blank",
            )));
        }

        //
        // Generate AppDir
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let appdir_pth = t_pth.join("AppDir");
        fs::create_dir_all(&appdir_pth).with_path(&appdir_pth)?;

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

        //
        // Generate +DESC
        //

        let mut desc = format!("{summary}\n");
        desc.push_str(&format!("{description}\n"));

        if !maintainer.is_empty() {
            desc.push_str(&format!("Maintainer: {maintainer}\n"));
        }

        if !url.is_empty() {
            desc.push_str(&format!("WWW: {url}\n"));
        }

        if !copyright.is_empty() {
            desc.push_str(&format!("Copyright: {copyright}\n"));
        }

        if !license.is_empty() {
            desc.push_str(&format!("License: {license}\n"));
        }

        let desc_bytes = desc.as_bytes();

        //
        // Generate +CONTENTS
        //

        let mut stem = format!("{name}-{version}");

        if !rev.is_empty() {
            stem.push_str(&format!("p{rev}"));
        }

        if !epoch.is_empty() {
            stem.push_str(&format!("v{epoch}"));
        }

        if !flavors.is_empty() {
            stem.push_str(&format!("-{flavors}"));
        }

        let mut contents = format!("@name {stem}\n");

        if global_version != "0" {
            contents.push_str(&format!("@version {global_version}\n"));
        }

        let (pkgpath_head, pkgpath_tail) = pkgpaths.split_first().unwrap();
        contents.push_str(&format!("@comment pkgpath={pkgpath_head}"));

        if !permit_package.is_empty() {
            contents.push_str(&format!(" ftp={permit_package}"));
        }

        contents.push('\n');
        contents.push_str(&format!("@arch {chipset}\n"));

        if !binary_url.is_empty() {
            contents.push_str(&format!("@url {binary_url}\n"));
        }

        for conflict in conflicts {
            contents.push_str(&format!("@conflict {conflict}\n"));
        }

        for pkgpath in pkgpath_tail {
            contents.push_str(&format!("@pkgpath {pkgpath}\n"));
        }

        for dependency in dependencies {
            contents.push_str(&format!("@depend {dependency}\n"));
        }

        for wantlib in wantlibs {
            contents.push_str(&format!("@wantlib {wantlib}\n"));
        }

        let desc_hash_bytes = sha2::Sha256::digest(desc_bytes);
        let desc_sha256_base64 = STANDARD.encode(desc_hash_bytes);
        let desc_b = desc_bytes.len();
        contents.push_str("+DESC\n");
        contents.push_str(&format!("@sha {desc_sha256_base64}\n"));
        contents.push_str(&format!("@size {desc_b}\n"));

        contents.push_str(&format!("@cwd {pkg_localbase}\n"));

        for pkg_removable_dir in pkg_removable_dirs {
            contents.push_str(&format!("{pkg_removable_dir}\n"));
        }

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

            if metadata.is_dir() {
                continue;
            }

            if metadata.is_symlink() {
                let link_target = fs::read_link(entry_pth).with_path(entry_pth)?;
                let link_str = link_target
                    .to_str()
                    .ok_or_else(|| ChiriError::UnrenderablePathError(link_target.clone()))?;
                contents.push_str(&format!("{target_str}\n"));
                contents.push_str(&format!("@symlink {link_str}\n"));
                continue;
            }

            if !metadata.is_file() {
                return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                    entry_pth.into(),
                ));
            }

            let bs = fs::read(entry_pth).with_path(entry_pth)?;
            let hash_bytes = sha2::Sha256::digest(&bs);
            let sha256_base64 = STANDARD.encode(hash_bytes);
            let b = bs.len();
            contents.push_str(&format!("{target_str}\n"));
            contents.push_str(&format!("@sha {sha256_base64}\n"));
            contents.push_str(&format!("@size {b}\n"));
            contents.push_str(&format!("@ts {now_epoch}\n"));
        }

        let contents_bytes = contents.as_bytes();

        //
        // Generate TGZ
        //

        let opsys_lower = opsys.to_lowercase();
        let mut artifacts_root_basename = opsys_lower;

        if !os_version.is_empty() {
            artifacts_root_basename.push_str(&format!("/{os_version}"));
        }

        artifacts_root_basename.push_str("/packages");

        if !chipset.contains(',') {
            artifacts_root_basename.push('/');

            if chipset == "*" {
                artifacts_root_basename.push_str("noarch");
            } else {
                artifacts_root_basename.push_str(chipset);
            }
        }

        let base_dir = petal.get("base_dir").unwrap_or(&artifacts_root_basename);
        let netbsd_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&netbsd_artifacts_root).with_path(&netbsd_artifacts_root)?;

        let basename = format!("{stem}.tgz");
        let filename = petal.get("filename").unwrap_or(&basename);
        let artifact_filename = netbsd_artifacts_root.join(filename);
        let tgz_file = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;
        let mut tgz_archive = ArchiveWriter::with_filter(
            tgz_file,
            FormatId::Tar,
            Some(FilterId::Gzip),
            Default::default(),
        )?;

        let contents_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+CONTENTS"))
                .mode(Some(0o644))
                .owner(Owner {
                    uid: None,
                    gid: None,
                    user: Some(b"root".into()),
                    group: Some(b"wheel".into()),
                })
                .size(Some(contents_bytes.len() as u64))
                .build();
        tgz_archive.start_entry(&contents_meta)?;
        write_all_data(&mut tgz_archive, contents_bytes)?;
        tgz_archive.end_entry()?;

        let desc_meta = EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+DESC"))
            .mode(Some(0o644))
            .owner(Owner {
                uid: None,
                gid: None,
                user: Some(b"root".into()),
                group: Some(b"wheel".into()),
            })
            .size(Some(desc_bytes.len() as u64))
            .build();
        tgz_archive.start_entry(&desc_meta)?;
        write_all_data(&mut tgz_archive, desc_bytes)?;
        tgz_archive.end_entry()?;

        let attributes = Attributes {
            uname: Some(String::from("root")),
            gname: Some(String::from("bin")),
            symlink_uname: Some(String::from("root")),
            symlink_gname: Some(String::from("wheel")),
            mtime: Some(now),
            skip_explicit_dirs: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut tgz_archive, appdir_pth, "", &attributes)?;
        tgz_archive.finish()?;

        Ok(())
    }
}
