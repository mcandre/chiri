use base64::{Engine as _, engine::general_purpose::STANDARD};
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata, Owner};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use md5::Digest;
use serde::{self, Deserialize, Serialize};

use std::collections::BTreeMap;
use std::fs;
use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    write_all_data,
};

/// OpenBSD generates OpenBSD family packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct OpenBSD {
    base_dir: path::PathBuf,
    binary_url: String,
    chipset: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    description: String,
    dest: BTreeMap<String, String>,
    epoch: String,
    filename: String,
    flavors: String,
    global_version: String,
    license: String,
    maintainer: String,
    name: String,
    opsys: String,
    os_version: String,
    permit_package: bool,
    pkg_localbase: String,
    pkgpaths: Vec<String>,
    removable_dirs: Vec<String>,
    rev: String,
    stem: String,
    summary: String,
    ts: Option<time::SystemTime>,
    url: String,
    version: String,
    wantlibs: Vec<String>,
}

impl Petal for OpenBSD {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.conflicts (default `[]`)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.permit_package (default `false`)
    /// * pkg.petal.binary_url (default `""`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.epoch (default `""`)
    /// * pkg.petal.flavors (default `""`)
    /// * pkg.petal.global_version (default `"0"`)
    /// * pkg.petal.license (default `""`)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, default `""`)
    /// * pkg.petal.opsys (nonblank, default `"OpenBSD"`)
    /// * pkg.petal.os_version (default `""`)
    /// * pkg.petal.pkg_localbase (nonblank, default `"/usr/local"`)
    /// * pkg.petal.pkgpath (required, nonempty)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
    /// * pkg.removable_dirs (default `[]`)
    /// * pkg.rev (default `""`)
    /// * pkg.version (required, nonblank)
    /// * pkg.wantlibs (default `[]`)
    fn build(&mut self, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = pkg.name.clone().unwrap_or_default();

        if name.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "name blank/missing",
            )));
        }

        self.name = name;

        let global_version = petal
            .get("global_version")
            .cloned()
            .unwrap_or(String::from("0"));

        if global_version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.global_version blank",
            )));
        }

        self.global_version = global_version;

        let version = pkg.version.clone().unwrap_or_default();

        if version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "name blank/missing",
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

        let opsys = petal
            .get("opsys")
            .cloned()
            .unwrap_or(String::from("OpenBSD"));

        if opsys.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.opsys blank",
            )));
        }

        self.opsys = opsys;

        let pkg_localbase = petal
            .get("pkg_localbase")
            .cloned()
            .unwrap_or(String::from("/usr/local"));

        if pkg_localbase.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.pkg_localbase blank",
            )));
        }

        self.pkg_localbase = pkg_localbase;

        let pkgpaths: Vec<String> = pkg.pkgpaths.clone().unwrap_or_default();

        if pkgpaths.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "pkgpaths empty/missing",
            )));
        }

        self.pkgpaths = pkgpaths;

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;
        self.binary_url = petal.get("binary_url").cloned().unwrap_or_default();
        self.conflicts = pkg.conflicts.clone().unwrap_or_default();
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg
            .dest
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(target, source)| (target.trim_start_matches('/').to_string(), source))
            .collect::<BTreeMap<String, String>>();
        self.epoch = petal.get("epoch").cloned().unwrap_or_default();
        self.flavors = petal.get("flavors").cloned().unwrap_or_default();
        self.license = petal.get("license").cloned().unwrap_or_default();
        self.maintainer = petal.get("maintainer").cloned().unwrap_or_default();
        self.os_version = petal.get("os_version").cloned().unwrap_or_default();
        self.permit_package = pkg.permit_package.unwrap_or_default();
        self.removable_dirs = pkg
            .removable_dirs
            .clone()
            .unwrap_or_default()
            .iter()
            .map(|e| {
                if e.ends_with('/') {
                    e.to_string()
                } else {
                    format!("{e}/")
                }
            })
            .collect();
        self.rev = pkg.rev.clone().unwrap_or_default();
        self.ts = chiri.now;
        self.url = petal.get("url").cloned().unwrap_or_default();
        self.wantlibs = pkg.wantlibs.clone().unwrap_or_default();
        let opsys_lower = self.opsys.to_lowercase();
        let mut artifacts_root = opsys_lower;

        if !self.os_version.is_empty() {
            artifacts_root.push_str(&format!("/{}", self.os_version));
        }

        artifacts_root.push_str("/packages");

        if !self.chipset.contains(',') {
            artifacts_root.push('/');

            if self.chipset == "*" {
                artifacts_root.push_str("noarch");
            } else {
                artifacts_root.push_str(&self.chipset);
            }
        }

        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(artifacts_root));
        let mut stem = format!("{}-{}", self.name, self.version);

        if !self.rev.is_empty() {
            stem.push_str(&format!("p{}", self.rev));
        }

        if !self.epoch.is_empty() {
            stem.push_str(&format!("v{}", self.epoch));
        }

        if !self.flavors.is_empty() {
            stem.push_str(&format!("-{}", self.flavors));
        }

        self.stem = stem;
        self.filename = pkg.filename.clone().unwrap_or(format!("{}.tgz", self.stem));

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
        let conflicts = self.conflicts.clone();
        let dependencies = self.dependencies.clone();
        let dest = self.dest.clone();
        let removable_dirs = self.removable_dirs.clone();
        let ts = self.ts.unwrap();
        let wantlibs = self.wantlibs.clone();

        //
        // Generate AppDir
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let appdir_pth = t_pth.join("AppDir");
        fs::create_dir_all(&appdir_pth).with_path(&appdir_pth)?;

        for (target, source) in dest {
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

        let mut desc = format!("{}\n", self.summary);
        desc.push_str(&format!("{}\n", self.description));

        if !self.maintainer.is_empty() {
            desc.push_str(&format!("Maintainer: {}\n", self.maintainer));
        }

        if !self.url.is_empty() {
            desc.push_str(&format!("WWW: {}\n", self.url));
        }

        if !self.copyright.is_empty() {
            desc.push_str(&format!("Copyright: {}\n", self.copyright));
        }

        if !self.license.is_empty() {
            desc.push_str(&format!("License: {}\n", self.license));
        }

        let desc_bytes = desc.as_bytes();

        //
        // Generate +CONTENTS
        //

        let mut contents = format!("@name {}\n", self.stem);

        if self.global_version != "0" {
            contents.push_str(&format!("@version {}\n", self.global_version));
        }

        let (pkgpath_head, pkgpath_tail) = self.pkgpaths.split_first().unwrap();
        contents.push_str(&format!(
            "@comment pkgpath={} ftp={}\n",
            pkgpath_head, self.permit_package
        ));
        contents.push_str(&format!("@arch {}\n", self.chipset));

        if !self.binary_url.is_empty() {
            contents.push_str(&format!("@url {}\n", self.binary_url));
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

        contents.push_str(&format!("@cwd {}\n", self.pkg_localbase));

        for removable_dir in removable_dirs {
            contents.push_str(&format!("{removable_dir}\n"));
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
            contents.push_str(&format!(
                "@ts {}\n",
                ts.duration_since(time::UNIX_EPOCH)?.as_secs()
            ));
        }

        let contents_bytes = contents.as_bytes();

        //
        // Generate TGZ
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive =
            ArchiveWriter::with_filter(f, FormatId::Tar, Some(FilterId::Gzip), Default::default())?;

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
        archive.start_entry(&contents_meta)?;
        write_all_data(&mut archive, contents_bytes)?;
        archive.end_entry()?;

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
        archive.start_entry(&desc_meta)?;
        write_all_data(&mut archive, desc_bytes)?;
        archive.end_entry()?;

        let attributes = Attributes {
            uname: Some(String::from("root")),
            gname: Some(String::from("bin")),
            symlink_uname: Some(String::from("root")),
            symlink_gname: Some(String::from("wheel")),
            mtime: Some(ts),
            skip_explicit_dirs: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut archive, appdir_pth, "", &attributes)?;
        archive.finish()?;

        Ok(())
    }
}
