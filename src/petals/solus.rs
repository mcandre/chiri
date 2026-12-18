use hex;
use html_escape;
use libarchive_oxide::{ZipMethod, stream::ArchiveWriter};
use libarchive_oxide_core::EntryKind;
use libarchive_oxide_core::{
    FilterId, FormatId,
    metadata::{ArchivePath, EntryMetadata},
};
use serde::{self, Deserialize, Serialize};
use sha2::Digest;
// Preserve metadata
#[cfg(unix)]
use walkdir::os::unix::MetadataExt;

use std::collections::BTreeMap;
use std::fs;

use std::path;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    recursive_file_size_bytes, write_all_data,
};

/// SolusFileMetadata models EOPKG file metadata.
#[derive(Default)]
struct SolusFileMetadata {
    /// path denotes a file path relative to `/`.
    pub path: String,

    /// mode denotes a file mode.
    pub mode: u32,

    /// uid denotes a user ID.
    pub uid: u64,

    /// gid denotes a group ID.
    pub gid: u64,

    /// sha1 denotes a SHA-1 checksum hex.
    pub sha1: String,

    /// size_b denotes file size bytes.
    pub size_b: usize,

    /// ty denotes a type (`"data"`, "executable"`).
    pub ty: String,
}

/// Solus generates EOPKG packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Solus {
    base_dir: path::PathBuf,
    build: String,
    build_host: String,
    category: String,
    chipset: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    description: String,
    description_locale: String,
    dest: BTreeMap<String, String>,
    filename: String,
    history_xml: String,
    licenses: Vec<String>,
    maintainer_email: String,
    maintainer_name: String,
    name: String,
    opsys: String,
    origin: String,
    os_version: String,
    replaces: Vec<String>,
    rev: String,
    summary: String,
    summary_locale: String,
    url: String,
    version: String,
}

impl Petal for Solus {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.build_host (nonblank, default `"solus"`)
    /// * pkg.categories (required, 1 element) <https://github.com/getsolus/packages/blob/main/repo_data/components.xml>
    /// * pkg.chipset (required, nonblank)
    /// * pkg.conflicts (default `[]`)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.build (nonblank, default `"1"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.description (required, nonblank)
    /// * pkg.petal.description_locale (nonblank, default `"en"`)
    /// * pkg.petal.history_xml (file path to a nonempty History XML node, nonblank, default `"history.xml"`). <https://github.com/pisilinux/pisi/blob/main/pisi-spec.dtd>
    /// * pkg.petal.license (whitespace delimited, nonempty)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, required, nonblank)
    /// * pkg.petal.opsys (nonblank, default `"Solus"`)
    /// * pkg.petal.origin (nonblank, default `<pkg.name>`)
    /// * pkg.petal.os_version (nonblank, default `"1"`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.summary_locale (nonblank, default `"en"`)
    /// * pkg.petal.url (default `""`)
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

        let build = petal.get("build").cloned().unwrap_or(String::from("1"));

        if build.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.build blank",
            )));
        }

        self.build = build;

        let summary = petal.get("summary").cloned().unwrap_or_default();

        if summary.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary blank/missing",
            )));
        }

        self.summary = summary;

        let summary_locale = petal
            .get("summary_locale")
            .cloned()
            .unwrap_or(String::from("en"));

        if summary_locale.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary_locale blank",
            )));
        }

        self.summary_locale = summary_locale;

        let description = petal.get("description").cloned().unwrap_or_default();

        if description.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.description blank/missing",
            )));
        }

        self.description = description;

        let description_locale = petal
            .get("description_locale")
            .cloned()
            .unwrap_or(String::from("en"));

        if description_locale.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.description_locale blank",
            )));
        }

        self.description_locale = description_locale;

        let categories = pkg.categories.clone().unwrap_or_default();

        if categories.len() != 1 {
            return Err(ChiriError::ValidationError(String::from(&format!(
                "categories should contain exactly 1 element: {:?}",
                categories,
            ))));
        }

        self.category = categories.first().unwrap().to_string();

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;

        let history_xml_pth = petal
            .get("history_xml")
            .cloned()
            .unwrap_or(String::from("history.xml"));

        if history_xml_pth.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.history_xml blank",
            )));
        }

        let history_xml = fs::read_to_string(&history_xml_pth).with_path(&history_xml_pth)?;

        if history_xml.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.history_xml file empty",
            )));
        }

        self.history_xml = history_xml;

        let licenses: Vec<String> = petal
            .get("license")
            .cloned()
            .unwrap_or_default()
            .split_whitespace()
            .map(|e| e.to_string())
            .collect();

        if licenses.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.license empty",
            )));
        }

        self.licenses = licenses;

        let opsys = petal.get("opsys").cloned().unwrap_or(String::from("Solus"));

        if opsys.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.opsys blank",
            )));
        }

        self.opsys = opsys;

        let os_version = petal
            .get("os_version")
            .cloned()
            .unwrap_or(String::from("1"));

        if os_version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.os_version blank",
            )));
        }

        self.os_version = os_version;

        let maintainer = petal.get("maintainer").cloned().unwrap_or_default();

        if maintainer.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer blank",
            )));
        }

        let mailboxes_parsed = mail_parser::HeaderForm::Addresses.parse(maintainer.as_bytes());
        let mailboxes: Vec<mail_parser::Mailbox> = mailboxes_parsed
            .value()
            .as_address()
            .ok_or_else(|| {
                ChiriError::ValidationError(format!(
                    "petal.maintainer: invalid RFC 5322 Mailbox: {maintainer}"
                ))
            })?
            .mailboxes()
            .collect();

        if mailboxes.len() != 1 {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer list should contain exactly 1 mailbox: {maintainer}",
            )));
        }

        let mailbox = mailboxes.first().unwrap();
        let maintainer_name = mailbox.name().unwrap_or_default().to_string();

        if maintainer_name.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer mailbox name blank: {maintainer}",
            )));
        }

        let maintainer_email = mailbox.address().unwrap_or_default().to_string();

        if maintainer_email.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.maintainer mailbox email blank: {maintainer}",
            )));
        }

        self.maintainer_name = maintainer_name;
        self.maintainer_email = maintainer_email;

        let origin = petal.get("origin").cloned().unwrap_or(self.name.clone());

        if origin.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.origin blank/missing",
            )));
        }

        self.origin = origin;

        let build_host = petal
            .get("build_host")
            .cloned()
            .unwrap_or(String::from("solus"));

        if build_host.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "build_host blank",
            )));
        }

        self.build_host = build_host;
        self.base_dir =
            chiri
                .artifacts
                .clone()
                .unwrap()
                .join(pkg.base_dir.clone().unwrap_or(format!(
                    "{}-{}",
                    self.opsys.to_lowercase(),
                    self.os_version
                )));
        self.conflicts = pkg.conflicts.clone().unwrap_or_default();
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg
            .dest
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(target, source)| (format!("/{}", target.trim_start_matches('/')), source))
            .collect::<BTreeMap<String, String>>();
        self.filename = pkg.filename.clone().unwrap_or(format!(
            "{}-{}-{}-{}-{}.eopkg",
            self.name, self.version, self.rev, self.build, self.chipset,
        ));
        self.replaces = pkg.replaces.clone().unwrap_or_default();
        self.url = petal.get("url").cloned().unwrap_or_default();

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
        let licenses = self.licenses.clone();
        let replaces = self.replaces.clone();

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

        license_contents.push_str("Licenses:\n");

        for license in &licenses {
            license_contents.push_str(&format!("{license}\n"));
        }

        fs::write(&license_file_pth, license_contents).with_path(license_file_pth)?;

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
        // Generate metadata.xml
        //

        let mut metadata_xml = String::from("<PISI>\n");
        metadata_xml.push_str("\t<Source>\n");
        metadata_xml.push_str(&format!("\t\t<Name>{}</Name>\n", self.origin));

        if !self.url.is_empty() {
            metadata_xml.push_str(&format!("\t\t<Homepage>{}</Homepage>\n", self.url));
        }

        metadata_xml.push_str("\t\t<Packager>\n");
        metadata_xml.push_str(&format!("\t\t\t<Name>{}</Name>\n", self.maintainer_name));
        metadata_xml.push_str(&format!("\t\t\t<Email>{}</Email>\n", self.maintainer_email));
        metadata_xml.push_str("\t\t</Packager>\n");
        metadata_xml.push_str("\t</Source>\n");
        metadata_xml.push_str("\t<Package>\n");
        metadata_xml.push_str(&format!("\t\t<Name>{}</Name>\n", name));
        metadata_xml.push_str(&format!(
            "\t\t<Summary xml:lang=\"{}\">{}</Summary>\n",
            self.summary_locale,
            html_escape::encode_text(&self.summary)
        ));
        metadata_xml.push_str(&format!(
            "\t\t<Description xml:lang=\"{}\">{}</Description>\n",
            self.description_locale,
            html_escape::encode_text(&self.description)
        ));
        metadata_xml.push_str(&format!("\t\t<PartOf>{}</PartOf>\n", self.category));

        for license in licenses {
            metadata_xml.push_str(&format!("\t\t<License>{license}</License>\n"));
        }

        if !dependencies.is_empty() {
            metadata_xml.push_str("\t\t<RuntimeDependencies>\n");

            for dependency in dependencies {
                metadata_xml.push_str(&format!("\t\t\t<Dependency>{dependency}</dependency>\n"));
            }

            metadata_xml.push_str("\t\t</RuntimeDependencies>\n");
        }

        if !conflicts.is_empty() {
            metadata_xml.push_str("\t\t<Conflicts>\n");

            for conflict in conflicts {
                metadata_xml.push_str(&format!("\t\t\t<Package>{}</Package>\n", conflict));
            }

            metadata_xml.push_str("\t\t</Conflicts>\n");
        }

        if !replaces.is_empty() {
            metadata_xml.push_str("\t\t<Replaces>\n");

            for replacement in replaces {
                metadata_xml.push_str(&format!("\t\t\t<Package>{}</Package>\n", replacement));
            }

            metadata_xml.push_str("\t\t</Replaces>\n");
        }

        metadata_xml.push_str(&self.history_xml);
        metadata_xml.push_str(&format!("\t\t<BuildHost>{}</BuildHost>\n", self.build_host));
        metadata_xml.push_str(&format!(
            "\t\t<Distribution>{}</Distribution>\n",
            self.opsys
        ));
        metadata_xml.push_str(&format!(
            "\t\t<DistributionRelease>{}</DistributionRelease>\n",
            self.os_version
        ));
        metadata_xml.push_str(&format!(
            "\t\t<Architecture>{}</Architecture>\n",
            self.chipset
        ));
        metadata_xml.push_str(&format!("\t\t<InstalledSize>{}</InstalledSize>\n", size_b));
        metadata_xml.push_str("\t\t<PackageFormat>1.2</PackageFormat>\n");
        metadata_xml.push_str("\t\t<Source>\n");
        metadata_xml.push_str(&format!("\t\t\t<Name>{}</Name>\n", self.origin));

        if !self.url.is_empty() {
            metadata_xml.push_str(&format!("\t\t\t<Homepage>{}</Homepage>\n", self.url));
        }

        metadata_xml.push_str("\t\t\t<Packager>\n");
        metadata_xml.push_str(&format!("\t\t\t\t<Name>{}</Name>\n", self.maintainer_name));
        metadata_xml.push_str(&format!(
            "\t\t\t\t<Email>{}</Email>\n",
            self.maintainer_email
        ));
        metadata_xml.push_str("\t\t\t</Packager>\n");
        metadata_xml.push_str("\t\t</Source>\n");
        metadata_xml.push_str("\t</Package>\n");
        metadata_xml.push_str("</PISI>\n");
        let metadata_xml_bytes = metadata_xml.as_bytes();

        //
        // Generate files.xml
        //

        let mut files = Vec::<SolusFileMetadata>::new();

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
                continue;
            }

            let contents = fs::read(entry_pth).with_path(entry_pth)?;
            let sha1_bytes = sha1::Sha1::digest(&contents);
            let sha1 = hex::encode(sha1_bytes);

            if metadata.is_symlink() {
                let mode = 0o777;
                files.push(SolusFileMetadata {
                    path: entry_pth_stripped_string,
                    mode,
                    sha1,
                    size_b: contents.len(),
                    ty: String::from("executable"),
                    ..Default::default()
                });

                continue;
            }

            if metadata.is_file() {
                #[cfg(unix)]
                let mode = metadata.mode();
                #[cfg(not(unix))]
                let mode = 0o644u32;

                let ty = if mode & 0o777 > 0 {
                    String::from("executable")
                } else {
                    String::from("data")
                };

                files.push(SolusFileMetadata {
                    path: entry_pth_stripped_string,
                    mode,
                    sha1,
                    size_b: contents.len(),
                    ty,
                    ..Default::default()
                });

                continue;
            }

            return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                entry_pth.to_path_buf(),
            ));
        }

        let mut files_xml = String::from("<Files>\n");

        for file in files {
            files_xml.push_str("\t<File>\n");
            files_xml.push_str(&format!("\t\t<Path>{}</Path>\n", file.path));
            files_xml.push_str(&format!("\t\t<Type>{}</Type>\n", file.ty));
            files_xml.push_str(&format!("\t\t<Size>{}</Size>\n", file.size_b));
            files_xml.push_str(&format!("\t\t<Uid>{}</Uid>\n", file.uid));
            files_xml.push_str(&format!("\t\t<Gid>{}</Gid>\n", file.gid));
            files_xml.push_str(&format!("\t\t<Mode>0{:03o}</Mode>\n", file.mode));
            files_xml.push_str(&format!("\t\t<Hash>{}</Hash>\n", file.sha1));
            files_xml.push_str("\t</File>\n");
        }

        files_xml.push_str("</Files>\n");
        let files_xml_bytes = files_xml.as_bytes();

        //
        // Generate install.tar.xz
        //

        let install_tar_xz_pth = t_pth.join("install.tar.xz");
        let install_tar_xz_f =
            fs::File::create(&install_tar_xz_pth).with_path(&install_tar_xz_pth)?;
        let mut install_tar_xz_archive = ArchiveWriter::with_filter(
            install_tar_xz_f,
            FormatId::Tar,
            Some(FilterId::Xz),
            Default::default(),
        )?;

        let root = String::from("root");
        let attributes = Attributes {
            uid: Some(0),
            gid: Some(0),
            uname: Some(root.clone()),
            gname: Some(root.clone()),
            skip_explicit_dirs: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut install_tar_xz_archive, appdir_pth, "", &attributes)?;
        install_tar_xz_archive.finish()?;
        let install_tar_xz_bytes = fs::read(&install_tar_xz_pth).with_path(install_tar_xz_pth)?;

        //
        // Generate EOPKG
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        let mut archive = ArchiveWriter::with_zip_method(f, ZipMethod::Deflate, Default::default());

        let metadata_xml_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("metadata.xml"))
                .mode(Some(0o644))
                .size(Some(metadata_xml_bytes.len() as u64))
                .build();
        archive.start_entry(&metadata_xml_meta)?;
        write_all_data(&mut archive, metadata_xml_bytes)?;
        archive.end_entry()?;

        let files_xml_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("files.xml"))
                .mode(Some(0o644))
                .size(Some(files_xml_bytes.len() as u64))
                .build();
        archive.start_entry(&files_xml_meta)?;
        write_all_data(&mut archive, files_xml_bytes)?;
        archive.end_entry()?;

        let install_tar_xz_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8("install.tar.xz"))
                .mode(Some(0o644))
                .size(Some(install_tar_xz_bytes.len() as u64))
                .build();
        archive.start_entry(&install_tar_xz_meta)?;
        write_all_data(&mut archive, &install_tar_xz_bytes)?;
        archive.end_entry()?;

        archive.finish()?;

        Ok(())
    }
}
