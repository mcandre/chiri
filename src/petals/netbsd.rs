use jiff::Timestamp;
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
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
    recursive_file_size_bytes, write_all_data,
};

/// NetBSD generates NetBSD family packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct NetBSD {
    base_dir: path::PathBuf,
    build_date: String,
    build_dependencies: Vec<String>,
    categories: Vec<String>,
    chipset: String,
    compressor: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    description: String,
    dest: BTreeMap<String, String>,
    filename: String,
    license: String,
    maintainer: String,
    name: String,
    opsys: String,
    os_version: String,
    provides: Vec<String>,
    pkg_localbase: String,
    pkg_options: Vec<String>,
    pkgpath: String,
    pkgtools_version: String,
    prev_pkgpath: String,
    requires: Vec<String>,
    rev: String,
    summary: String,
    supersedes: Vec<String>,
    ts: Option<time::SystemTime>,
    url: String,
    version: String,
}

impl Petal for NetBSD {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.build_date (default now)
    /// * pkg.build_dependencies (default `[]`)
    /// * pkg.categories (default `[]`) <https://cdn.netbsd.org/pub/pkgsrc/current/pkgsrc/>
    /// * pkg.chipset (required, nonblank)
    /// * pkg.conflicts (default `[]`)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.build_date (POSIX strftime, default `""`)
    /// * pkg.petal.compressor (default `"gzip"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.license (NetBSD format, default `""`)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, default `""`)
    /// * pkg.petal.opsys (required, nonblank)
    /// * pkg.petal.os_version (required, nonblank)
    /// * pkg.petal.pkg_localbase (default `"/usr/pkg"`)
    /// * pkg.petal.pkgpath (required, nonblank)
    /// * pkg.petal.pkgtools_version (Basic ISO Date, nonblank, default `"20250417"`)
    /// * pkg.petal.prev_pkgpath (default `""`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
    /// * pkg.pkg_options (default `[]`)
    /// * pkg.provides (default `[]`)
    /// * pkg.requires (default `[]`)
    /// * pkg.rev (default `""`)
    /// * pkg.supersedes (default `[]`)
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

        let categories = pkg.categories.clone().unwrap_or_default();

        if categories.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "categories empty/missing",
            )));
        }

        self.categories = categories;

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

        let opsys = petal.get("opsys").cloned().unwrap_or_default();

        if opsys.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.opsys blank/missing",
            )));
        }

        self.opsys = opsys;

        let os_version = petal.get("os_version").cloned().unwrap_or_default();

        if os_version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.os_version blank/missing",
            )));
        }

        self.os_version = os_version;

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;

        let pkgpaths = pkg.pkgpaths.clone().unwrap_or_default();

        if pkgpaths.len() != 1 {
            return Err(ChiriError::ValidationError(String::from(
                "pkgpaths requires exactly one entry for netbsd packages",
            )));
        }

        self.pkgpath = pkgpaths[0].clone();

        let pkgtools_version = petal
            .get("pkgtools_version")
            .cloned()
            .unwrap_or(String::from("20250417"));

        if pkgtools_version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.pkgtools_version blank",
            )));
        }

        self.pkgtools_version = pkgtools_version;

        let compressor = petal
            .get("compressor")
            .cloned()
            .unwrap_or(String::from("gzip"));

        if compressor.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.compressor blank",
            )));
        }

        self.compressor = compressor;

        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.license = petal.get("license").cloned().unwrap_or_default();
        self.maintainer = petal.get("maintainer").cloned().unwrap_or_default();
        self.pkg_localbase = petal
            .get("pkg_localbase")
            .cloned()
            .unwrap_or(String::from("/usr/pkg"));
        self.rev = pkg.rev.clone().unwrap_or_default();
        self.url = petal.get("url").cloned().unwrap_or_default();
        self.conflicts = pkg.conflicts.clone().unwrap_or_default();
        self.pkg_options = pkg.pkg_options.clone().unwrap_or_default();
        self.prev_pkgpath = petal.get("prev_pkgpath").cloned().unwrap_or_default();
        self.provides = pkg.provides.clone().unwrap_or_default();
        self.requires = pkg.requires.clone().unwrap_or_default();
        self.supersedes = pkg.supersedes.clone().unwrap_or_default();
        self.build_dependencies = pkg.build_dependencies.clone().unwrap_or_default();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg
            .dest
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(target, source)| (target.trim_start_matches('/').to_string(), source))
            .collect::<BTreeMap<String, String>>();
        self.ts = chiri.now;
        let ts_netbsd = Timestamp::try_from(self.ts.unwrap())?
            .strftime("%Y%m%d%H%M%SZ")
            .to_string();
        self.build_date = petal.get("build_date").unwrap_or(&ts_netbsd).to_string();

        let opsys_lower = self.opsys.to_lowercase();
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(format!(
                "{}/{}/{}",
                opsys_lower, self.chipset, self.os_version
            )));

        let mut basename = format!("{}-{}", self.name, self.version);

        if !self.rev.is_empty() {
            basename.push_str(&format!("nb{}", self.rev));
        }

        basename.push_str(".tgz");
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
        let build_date = self.build_date.clone();
        let build_dependencies = self.build_dependencies.clone();
        let compressor = self.compressor.clone();
        let conflicts = self.conflicts.clone();
        let copyright = self.copyright.clone();
        let dependencies = self.dependencies.clone();
        let dest = self.dest.clone();
        let name = self.name.clone();
        let provides = self.provides.clone();
        let requires = self.requires.clone();
        let supersedes = self.supersedes.clone();

        let filter: Option<FilterId> = match self.compressor.as_str() {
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
        // Generate COPYRIGHT
        //

        if !copyright.is_empty() {
            let license_name = appdir_pth.join("share").join("doc").join(name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("COPYRIGHT");
            let copying_string = format!("Copyright: {}\n", copyright);
            fs::write(&license_file_pth, copying_string).with_path(license_file_pth)?;
        }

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

        let size_b = recursive_file_size_bytes(&appdir_pth)?;

        //
        // Generate +CONTENTS
        //

        let mut contents = format!("@cwd {}\n", self.pkg_localbase);
        contents.push_str(&format!("@name {}-{}\n", self.name, self.version));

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

        let comment = format!("{}\n", self.summary);
        let comment_bytes = comment.as_bytes();

        //
        // Generate +DESC
        //

        let desc = format!("{}\n", self.description);
        let desc_bytes = desc.as_bytes();

        //
        // Generate +BUILD_INFO
        //

        let mut build_info = format!("BUILD_DATE={}\n", build_date);

        let categories_space_delimited = self.categories.join(" ");
        build_info.push_str(&format!("{categories_space_delimited}\n"));

        for conflict in conflicts {
            build_info.push_str(&format!("@pkgcfl {conflict}\n"));
        }

        if !self.url.is_empty() {
            build_info.push_str(&format!("HOMEPAGE={}\n", self.url));
        }

        build_info.push_str(&format!("LICENSE={}\n", self.license));
        build_info.push_str(&format!("LOCALBASE={}\n", self.pkg_localbase));
        build_info.push_str(&format!("MACHINE_ARCH={}\n", self.chipset));

        if !self.maintainer.is_empty() {
            build_info.push_str(&format!("MAINTAINER={}\n", self.maintainer));
        }

        build_info.push_str(&format!("OPSYS={}\n", self.opsys));
        build_info.push_str(&format!("OS_VERSION={}\n", self.os_version));

        if !self.pkg_options.is_empty() {
            let pkg_options_space_delimited = self.pkg_options.join(" ");
            build_info.push_str(&format!("PKG_OPTIONS={pkg_options_space_delimited}\n"));
        }

        build_info.push_str(&format!("PKGTOOLS_VERSION={}\n", self.pkgtools_version));

        if !self.prev_pkgpath.is_empty() {
            build_info.push_str(&format!("PREV_PKGPATH={}\n", self.prev_pkgpath));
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

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive = ArchiveWriter::with_filter(f, FormatId::Tar, filter, Default::default())?;

        let contents_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+CONTENTS"))
                .mode(Some(0o644))
                .size(Some(contents_bytes.len() as u64))
                .build();
        archive.start_entry(&contents_meta)?;
        write_all_data(&mut archive, contents_bytes)?;
        archive.end_entry()?;

        let comment_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+COMMENT"))
                .mode(Some(0o644))
                .size(Some(comment_bytes.len() as u64))
                .build();
        archive.start_entry(&comment_meta)?;
        write_all_data(&mut archive, comment_bytes)?;
        archive.end_entry()?;

        let desc_meta = EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+DESC"))
            .mode(Some(0o644))
            .size(Some(desc_bytes.len() as u64))
            .build();
        archive.start_entry(&desc_meta)?;
        write_all_data(&mut archive, desc_bytes)?;
        archive.end_entry()?;

        let build_info_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+BUILD_INFO"))
                .mode(Some(0o644))
                .size(Some(build_info_bytes.len() as u64))
                .build();
        archive.start_entry(&build_info_meta)?;
        write_all_data(&mut archive, build_info_bytes)?;
        archive.end_entry()?;

        let size_pkg_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("+SIZE_PKG"))
                .mode(Some(0o644))
                .size(Some(size_pkg_bytes.len() as u64))
                .build();
        archive.start_entry(&size_pkg_meta)?;
        write_all_data(&mut archive, size_pkg_bytes)?;
        archive.end_entry()?;

        let attributes = Attributes {
            mtime: Some(self.ts.unwrap()),
            skip_explicit_dirs: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut archive, appdir_pth, "", &attributes)?;
        archive.finish()?;

        Ok(())
    }
}
