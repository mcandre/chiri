use hex;
use html_escape;
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata, Owner};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use serde::{self, Deserialize, Serialize};
use sha2::Digest;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    recursive_file_size_bytes, write_all_data,
};

/// VoidFileMetadata models XBPS file metadata.
struct VoidFileMetadata {
    /// sha256 denotes a SHA-256 checksum hex.
    pub sha256: String,

    /// size_b denotes file size bytes.
    pub size_b: usize,
}

/// Void generates XBPS packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Void {
    base_dir: path::PathBuf,
    changelog: String,
    chipset: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    description: String,
    dest: BTreeMap<String, String>,
    filename: String,
    license: String,
    maintainer: String,
    name: String,
    origin: String,
    originrevisions: String,
    originversion: String,
    pkg_options: Vec<String>,
    rev: String,
    summary: String,
    url: String,
    version: String,
    wantlibs: Vec<String>,
}

impl Petal for Void {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.conflicts (default `[]`)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.changelog (default `""`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.description (default `""`)
    /// * pkg.petal.license (SPDX, default `""`)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, default `""`)
    /// * pkg.petal.origin (default `""`)
    /// * pkg.petal.originversion (default `""`)
    /// * pkg.petal.originrevisions (default `""`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
    /// * pkg.pkg_options (default `[]`)
    /// * pkg.rev (required, nonblank)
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

        let summary = petal.get("summary").cloned().unwrap_or_default();

        if summary.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary blank/missing",
            )));
        }

        self.summary = summary;

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(String::from("void")));
        self.changelog = petal.get("changelog").cloned().unwrap_or_default();
        self.conflicts = pkg.conflicts.clone().unwrap_or_default();
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.description = petal.get("description").cloned().unwrap_or_default();
        self.dest = pkg
            .dest
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(target, source)| (format!("/{}", target.trim_start_matches('/')), source))
            .collect::<BTreeMap<String, String>>();
        self.filename = pkg.filename.clone().unwrap_or(format!(
            "{}-{}_{}.{}.xbps",
            self.name, self.version, self.rev, self.chipset
        ));
        self.license = petal.get("license").cloned().unwrap_or_default();
        self.maintainer = petal.get("maintainer").cloned().unwrap_or_default();
        self.origin = petal.get("origin").cloned().unwrap_or_default();
        self.originrevisions = petal.get("originrevisions").cloned().unwrap_or_default();
        self.originversion = petal.get("originversion").cloned().unwrap_or_default();
        self.pkg_options = pkg.pkg_options.clone().unwrap_or_default();
        self.url = petal.get("url").cloned().unwrap_or_default();
        self.wantlibs = pkg.wantlibs.clone().unwrap_or_default();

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
        let name = self.name.clone();
        let pkg_options = self.pkg_options.clone();
        let wantlibs = self.wantlibs.clone();

        //
        // Generate AppDir
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let appdir_pth = t_pth.join("AppDir");
        fs::create_dir_all(&appdir_pth).with_path(&appdir_pth)?;

        //
        // Generate LICENSE
        //

        if !self.copyright.is_empty() || !self.license.is_empty() {
            let license_name = appdir_pth
                .join("usr")
                .join("share")
                .join("licenses")
                .join(&name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("LICENSE");

            let mut license_contents = String::new();

            if !self.copyright.is_empty() {
                license_contents.push_str(&format!("Copyright: {}\n", self.copyright));
            }

            if !self.license.is_empty() {
                license_contents.push_str(&format!("License: {}\n", self.license));
            }

            fs::write(&license_file_pth, license_contents).with_path(license_file_pth)?;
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
        // Generate props.plist
        //

        let mut props_plist = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        props_plist.push_str("<!DOCTYPE plist PUBLIC \"-//Apple Computer//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n");
        props_plist.push_str("<plist version=\"1.0\">\n");
        props_plist.push_str("<dict>\n");
        props_plist.push_str("\t<key>architecture</key>\n");
        props_plist.push_str(&format!("\t<string>{}</string>\n", self.chipset));

        if !pkg_options.is_empty() {
            props_plist.push_str("\t<key>build-options</key>\n");
            props_plist.push_str(&format!("\t<string>{}</string>\n", pkg_options.join(" ")));
        }

        if !self.changelog.is_empty() {
            props_plist.push_str("\t<key>changelog</key>\n");
            props_plist.push_str(&format!(
                "\t<string>{}</string>\n",
                html_escape::encode_text(&self.changelog)
            ));
        }

        if !conflicts.is_empty() {
            props_plist.push_str("\t<key>conflicts</key>\n");
            props_plist.push_str("\t<array>\n");

            for conflict in conflicts {
                props_plist.push_str(&format!(
                    "\t\t<string>{}</string>\n",
                    html_escape::encode_text(&conflict)
                ));
            }

            props_plist.push_str("\t</array>\n");
        }

        if !self.url.is_empty() {
            props_plist.push_str("\t<key>homepage</key>\n");
            props_plist.push_str(&format!(
                "\t<string>{}</string>\n",
                html_escape::encode_text(&self.url)
            ));
        }

        props_plist.push_str("\t<key>installed_size</key>\n");
        props_plist.push_str(&format!("\t<integer>{}</integer>\n", size_b));

        if !self.license.is_empty() {
            props_plist.push_str("\t<key>license</key>\n");
            props_plist.push_str(&format!("\t<string>{}</string>\n", self.license));
        }

        if !self.maintainer.is_empty() {
            props_plist.push_str("\t<key>maintainer</key>\n");
            props_plist.push_str(&format!(
                "\t<string>{}</string>\n",
                html_escape::encode_text(&self.maintainer)
            ));
        }

        props_plist.push_str("\t<key>pkgname</key>\n");
        props_plist.push_str(&format!("\t<string>{}</string>\n", name));
        props_plist.push_str("\t<key>pkgver</key>\n");
        props_plist.push_str(&format!(
            "\t<string>{}-{}_{}</string>\n",
            name, self.version, self.rev
        ));

        if !dependencies.is_empty() {
            props_plist.push_str("\t<key>run_depends</key>\n");
            props_plist.push_str("\t<array>\n");

            for dependency in dependencies {
                props_plist.push_str(&format!(
                    "\t\t<string>{}</string>\n",
                    html_escape::encode_text(&dependency)
                ));
            }

            props_plist.push_str("\t</array>\n");
        }

        if !wantlibs.is_empty() {
            props_plist.push_str("\t<key>shlib-requires</key>\n");
            props_plist.push_str("\t<array>\n");

            for wantlib in wantlibs {
                props_plist.push_str(&format!("\t\t<string>{}</string>\n", wantlib));
            }

            props_plist.push_str("\t</array>\n");
        }

        props_plist.push_str("\t<key>short_desc</key>\n");
        props_plist.push_str(&format!(
            "\t<string>{}</string>\n",
            html_escape::encode_text(&self.summary)
        ));

        if !self.description.is_empty() {
            props_plist.push_str("\t<key>long_desc</key>\n");
            props_plist.push_str(&format!(
                "\t<string>{}</string>\n",
                html_escape::encode_text(&self.description)
            ));
        }

        if !self.originrevisions.is_empty() {
            props_plist.push_str("\t<key>source-revisions</key>\n");
            props_plist.push_str(&format!("\t<string>{}</string>\n", self.originrevisions));
        }

        if !self.origin.is_empty() {
            props_plist.push_str("\t<key>sourcepkg</key>\n");
            props_plist.push_str(&format!("\t<string>{}</string>\n", self.origin));
        }

        if !self.originversion.is_empty() {
            props_plist.push_str("\t<key>version</key>\n");
            props_plist.push_str(&format!("\t<string>{}</string>\n", self.originversion));
        }

        props_plist.push_str("</dict>\n");
        props_plist.push_str("</plist>\n");
        let props_plist_bytes = props_plist.as_bytes();

        //
        // Generate files.plist
        //

        let mut directories_set = HashSet::<String>::new();
        let mut files = BTreeMap::<String, VoidFileMetadata>::new();
        let mut links = BTreeMap::<String, String>::new();

        for entry in walkdir::WalkDir::new(&appdir_pth)
            .min_depth(1)
            .sort_by_file_name()
        {
            let entry = entry?;
            let entry_pth = entry.path();
            let entry_pth_stripped = entry_pth.strip_prefix(&appdir_pth)?;
            let entry_pth_stripped_string = entry_pth_stripped
                .to_str()
                .ok_or(ChiriError::UnrenderablePathError(
                    entry_pth_stripped.to_path_buf(),
                ))?
                .to_string();
            let metadata = entry.metadata()?;

            if metadata.is_dir() {
                directories_set.insert(format!("/{entry_pth_stripped_string}"));

                continue;
            }

            if metadata.is_symlink() {
                let link_target_pth = fs::read_link(entry_pth).with_path(entry_pth)?;
                let link_target_string = link_target_pth
                    .to_str()
                    .ok_or(ChiriError::UnrenderablePathError(
                        link_target_pth.to_path_buf(),
                    ))?
                    .to_string();
                links.insert(entry_pth_stripped_string, link_target_string);

                continue;
            }

            if metadata.is_file() {
                let entry_bytes = fs::read(entry_pth).with_path(entry_pth)?;
                let entry_sha256_bytes = sha2::Sha256::digest(&entry_bytes);
                let sha256 = hex::encode(entry_sha256_bytes);
                let size_b = entry_bytes.len();
                files.insert(
                    entry_pth_stripped_string,
                    VoidFileMetadata { sha256, size_b },
                );

                continue;
            }

            return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                entry_pth.to_path_buf(),
            ));
        }

        let mut files_plist = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        files_plist.push_str("<!DOCTYPE plist PUBLIC \"-//Apple Computer//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n");
        files_plist.push_str("<plist version=\"1.0\">\n");
        files_plist.push_str("<dict>\n");
        files_plist.push_str("\t<key>dirs</key>\n");
        files_plist.push_str("\t<array>\n");

        for dir in directories_set {
            files_plist.push_str("\t\t<dict>\n");
            files_plist.push_str("\t\t\t<key>file</key>\n");
            files_plist.push_str(&format!("\t\t\t<string>{dir}</string>\n"));
            files_plist.push_str("\t\t</dict>\n");
        }

        files_plist.push_str("\t</array>\n");
        files_plist.push_str("\t<key>files</key>\n");
        files_plist.push_str("\t<array>\n");

        for (target_pth, vf_metadata) in files {
            files_plist.push_str("\t\t<dict>\n");
            files_plist.push_str("\t\t\t<key>file</key>\n");
            files_plist.push_str(&format!("\t\t\t<string>{}</string>\n", target_pth));
            files_plist.push_str("\t\t\t<key>sha256</key>\n");
            files_plist.push_str(&format!("\t\t\t<string>{}</string>\n", vf_metadata.sha256));
            files_plist.push_str("\t\t\t<key>size</key>\n");
            files_plist.push_str(&format!(
                "\t\t\t<integer>{}</integer>\n",
                vf_metadata.size_b
            ));
            files_plist.push_str("\t\t</dict>\n");
        }

        files_plist.push_str("\t</array>\n");
        files_plist.push_str("\t<key>links</key>\n");
        files_plist.push_str("\t<array>\n");

        for (source_pth, target_pth) in links {
            files_plist.push_str("\t\t<dict>\n");
            files_plist.push_str("\t\t\t<key>file</key>\n");
            files_plist.push_str(&format!("\t\t\t<string>{}</string>\n", source_pth));
            files_plist.push_str("\t\t\t<key>target</key>\n");
            files_plist.push_str(&format!("\t\t\t<string>{}</string>\n", target_pth));
            files_plist.push_str("\t\t</dict>\n");
        }

        files_plist.push_str("\t</array>\n");
        files_plist.push_str("</dict>\n");
        files_plist.push_str("</plist>\n");
        let files_plist_bytes = files_plist.as_bytes();

        //
        // Generate XBPS
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive =
            ArchiveWriter::with_filter(f, FormatId::Tar, Some(FilterId::Zstd), Default::default())?;

        let root_vec_u8 = b"root".to_vec();

        let props_plist_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("./props.plist"))
                .mode(Some(0o644))
                .owner(Owner {
                    uid: Some(0),
                    gid: Some(0),
                    user: Some(root_vec_u8.clone()),
                    group: Some(root_vec_u8.clone()),
                })
                .size(Some(props_plist_bytes.len() as u64))
                .build();
        archive.start_entry(&props_plist_meta)?;
        write_all_data(&mut archive, props_plist_bytes)?;
        archive.end_entry()?;

        let files_plist_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("./files.plist"))
                .mode(Some(0o644))
                .owner(Owner {
                    uid: Some(0),
                    gid: Some(0),
                    user: Some(root_vec_u8.clone()),
                    group: Some(root_vec_u8),
                })
                .size(Some(files_plist_bytes.len() as u64))
                .build();
        archive.start_entry(&files_plist_meta)?;
        write_all_data(&mut archive, files_plist_bytes)?;
        archive.end_entry()?;

        let attributes = Attributes {
            prefix: Some(String::from("./")),
            ..Default::default()
        };

        add_dir_with_root(&mut archive, appdir_pth, "", &attributes)?;
        archive.finish()?;

        Ok(())
    }
}
