//! chiri provides predicates for generating software packages.

use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::EntryKind;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata, Owner};
use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs;
use std::io::Write;

// Preserve metadata
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

use std::path;
use std::time;

pub mod bom;
pub mod dos;
pub mod error;
pub mod petal;
pub mod petals;
pub mod xar;

pub use error::{ChiriError, ResultExt};
pub use petal::Petal;
pub use xar::{
    ArchiveEntry, EntryType, FileMetadata, MetadataOverride, TocEntry, XarReader, XarWriter,
};

/// CONFIGURATION_FILENAME denotes the file path to an optional TOML configuration file,
/// relative to the current working directory.
pub static CONFIGURATION_FILENAME: &str = "chiri.toml";

/// DEFAULT_CACHE denotes the default directory root for chiri managed data.
pub static DEFAULT_CACHE: &str = ".chiri";

/// artifcts_dir denotes the standard directory for install media artifacts.
pub fn artifacts_dir() -> path::PathBuf {
    path::Path::new(DEFAULT_CACHE).join("artifacts")
}

/// merge_opt inherits global scalar configuration fields.
fn merge_opt<T: Clone>(dst: &mut Option<T>, src: &Option<T>) {
    if dst.is_none() {
        *dst = src.clone();
    }
}

/// merge_vec_opt inherits global vector configuration fields.
fn merge_vec_opt<T: Clone>(dst: &mut Option<Vec<T>>, src: &Option<Vec<T>>) {
    if let Some(src_items) = src {
        let dst_items = dst.get_or_insert_with(Vec::new);
        dst_items.extend(src_items.iter().cloned());
    }
}

/// merge_map_opt inherits global hashmap configuration fields.
fn merge_map_opt<K: Ord + Clone, V: Clone>(
    dst: &mut Option<BTreeMap<K, V>>,
    src: &Option<BTreeMap<K, V>>,
) {
    if let Some(src_map) = src {
        let dst_map = dst.get_or_insert_with(BTreeMap::new);
        for (k, v) in src_map {
            dst_map.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
}

/// Pkg builds software packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pkg {
    /// kind denotes a package type.
    pub kind: petal::PetalKind,

    /// base_dir overrides global base_dir entries.
    pub base_dir: Option<String>,

    /// filename overrides global filename entries.
    pub filename: Option<String>,

    /// name overrides global name entries.
    pub name: Option<String>,

    /// identifier overrides global identifier entries.
    pub identifier: Option<String>,

    /// copyright overrides global copyright entries.
    pub copyright: Option<String>,

    /// license overrides global license entries.
    pub license: Option<String>,

    /// license_logic overrides global license_logic entries.
    pub license_logic: Option<String>,

    /// maintainer overrides global maintainer entries.
    pub maintainer: Option<String>,

    /// manufacturer overrides global manufacturer entries.
    pub manufacturer: Option<String>,

    /// summary overrides global summary entries.
    pub summary: Option<String>,

    /// summary_locale overrides global summary_locale entries.
    pub summary_locale: Option<String>,

    /// description overrides global description entries.
    pub description: Option<String>,

    /// description_locale overrides global description_locale entries.
    pub description_locale: Option<String>,

    /// homepage overrides global homepage entries.
    pub homepage: Option<String>,

    /// upgrade_code overrides global upgrade_code entries.
    pub upgrade_code: Option<String>,

    /// product_code overrides global product_code entries.
    pub product_code: Option<String>,

    /// version overrides global version entries.
    pub version: Option<String>,

    /// rev overrides global rev entries.
    pub rev: Option<String>,

    /// pkgpaths overrides global pkgpaths entries.
    pub pkgpaths: Option<Vec<String>>,

    /// chipset overrides global chipset entries.
    pub chipset: Option<String>,

    /// petal overrides global petal entries.
    pub petal: Option<BTreeMap<String, String>>,

    /// permit_package overrides global permit_package entries.
    pub permit_package: Option<bool>,

    /// languages overrides global languages entries.
    pub languages: Option<Vec<String>>,

    /// terminal overrides global terminal entries.
    pub terminal: Option<bool>,

    /// categories overrides global categories entries.
    pub categories: Option<Vec<String>>,

    /// build_dependencies overrides global build_dependencies entries.
    pub build_dependencies: Option<Vec<String>>,

    /// pkg_options overrides global pkg_options entries.
    pub pkg_options: Option<Vec<String>>,

    /// dependencies overrides global dependencies entries.
    pub dependencies: Option<Vec<String>>,

    /// conflicts overrides global conflicts entries.
    pub conflicts: Option<Vec<String>>,

    /// provides overrides global provides entries.
    pub provides: Option<Vec<String>>,

    /// replaces overrides global replaces entries.
    pub replaces: Option<Vec<String>>,

    /// requires overrides global requires entries.
    pub requires: Option<Vec<String>>,

    /// supersedes overrides global supersedes entries.
    pub supersedes: Option<Vec<String>>,

    /// libs overrides global libs entries.
    pub libs: Option<Vec<String>>,

    /// removable_dirs overrides global removable_dirs entries.
    pub removable_dirs: Option<Vec<String>>,

    /// dest overrides global dest entries.
    pub dest: Option<BTreeMap<String, String>>,
}

impl fmt::Display for Pkg {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = toml::to_string_pretty(self).map_err(|_| fmt::Error)?;
        write!(f, "{s}")
    }
}

impl Pkg {
    /// merge inherits package parameter defaults from a chiri global configuration block.
    pub fn merge(&mut self, chiri: &Chiri) {
        merge_map_opt(&mut self.dest, &chiri.dest);
        merge_map_opt(&mut self.petal, &chiri.petal);
        merge_opt(&mut self.base_dir, &chiri.base_dir);
        merge_opt(&mut self.chipset, &chiri.chipset);
        merge_opt(&mut self.copyright, &chiri.copyright);
        merge_opt(&mut self.description, &chiri.description);
        merge_opt(&mut self.description_locale, &chiri.description_locale);
        merge_opt(&mut self.filename, &chiri.filename);
        merge_opt(&mut self.homepage, &chiri.homepage);
        merge_opt(&mut self.identifier, &chiri.identifier);
        merge_opt(&mut self.license, &chiri.license);
        merge_opt(&mut self.license_logic, &chiri.license_logic);
        merge_opt(&mut self.maintainer, &chiri.maintainer);
        merge_opt(&mut self.manufacturer, &chiri.manufacturer);
        merge_opt(&mut self.name, &chiri.name);
        merge_opt(&mut self.permit_package, &chiri.permit_package);
        merge_opt(&mut self.product_code, &chiri.product_code);
        merge_opt(&mut self.rev, &chiri.rev);
        merge_opt(&mut self.summary, &chiri.summary);
        merge_opt(&mut self.summary_locale, &chiri.summary_locale);
        merge_opt(&mut self.terminal, &chiri.terminal);
        merge_opt(&mut self.upgrade_code, &chiri.upgrade_code);
        merge_opt(&mut self.version, &chiri.version);
        merge_vec_opt(&mut self.build_dependencies, &chiri.build_dependencies);
        merge_vec_opt(&mut self.categories, &chiri.categories);
        merge_vec_opt(&mut self.conflicts, &chiri.conflicts);
        merge_vec_opt(&mut self.dependencies, &chiri.dependencies);
        merge_vec_opt(&mut self.languages, &chiri.languages);
        merge_vec_opt(&mut self.libs, &chiri.libs);
        merge_vec_opt(&mut self.pkg_options, &chiri.pkg_options);
        merge_vec_opt(&mut self.pkgpaths, &chiri.pkgpaths);
        merge_vec_opt(&mut self.provides, &chiri.provides);
        merge_vec_opt(&mut self.removable_dirs, &chiri.removable_dirs);
        merge_vec_opt(&mut self.replaces, &chiri.replaces);
        merge_vec_opt(&mut self.requires, &chiri.requires);
        merge_vec_opt(&mut self.supersedes, &chiri.supersedes);
    }

    /// validate performs a basic data integrity check.
    ///
    /// Checks:
    ///
    /// * dest table present, nonempty
    pub fn validate(self) -> Result<(), ChiriError> {
        let dest = self.dest.unwrap_or_default();

        if dest.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "dest table missing/empty",
            )));
        }

        Ok(())
    }

    /// bloom generates an installer.
    pub fn bloom(mut self, chiri: &Chiri) -> Result<(), ChiriError> {
        let pkg = self.clone();
        self.kind.build(&pkg, chiri)?;
        self.kind.bloom()
    }
}

/// clean removes artifacts.
pub fn clean() -> Result<(), ChiriError> {
    if path::Path::new(DEFAULT_CACHE).exists() {
        fs::remove_dir_all(DEFAULT_CACHE).with_path(DEFAULT_CACHE)?;
    }

    Ok(())
}

/// Chiri builds software packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Chiri {
    /// debug enables additional logs.
    pub debug: Option<bool>,

    /// base_dir customizes base directories.
    pub base_dir: Option<String>,

    /// filename customizes filenames.
    pub filename: Option<String>,

    /// name labels packages.
    pub name: Option<String>,

    /// identifier uniquely labels packages.
    pub identifier: Option<String>,

    /// copyright indicates legal ownership.
    pub copyright: Option<String>,

    /// license indicates EULA(s).
    pub license: Option<String>,

    /// license_logic indicates a FreeBSD style grammatical conjunction for multiple EULAs.
    pub license_logic: Option<String>,

    /// maintainer updates applications.
    pub maintainer: Option<String>,

    /// manufacturer develops applications.
    pub manufacturer: Option<String>,

    /// summary provides a very brief product tag line.
    pub summary: Option<String>,

    /// summary_locale identifies summary language for Solus.
    pub summary_locale: Option<String>,

    /// description provides a concise product synopsis.
    pub description: Option<String>,

    /// description_locale identifies description language for Solus.
    pub description_locale: Option<String>,

    /// homepage denotes an application's primary URL.
    pub homepage: Option<String>,

    /// upgrade_code labels Windows product series.
    pub upgrade_code: Option<String>,

    /// product_code labels Windows product versions.
    pub product_code: Option<String>,

    /// version labels upstream release editions.
    pub version: Option<String>,

    /// rev labels package editions.
    pub rev: Option<String>,

    /// pkgpaths identifies OpenBSD packages.
    pub pkgpaths: Option<Vec<String>>,

    /// chipset specifies ISA compatibility.
    pub chipset: Option<String>,

    /// petal supplies additional build configuration to Petals (requirements vary by distro).
    pub petal: Option<BTreeMap<String, String>>,

    /// permit_package denotes whether a package may be redistributed by other parties.
    pub permit_package: Option<bool>,

    /// languages collects languages.
    pub languages: Option<Vec<String>>,

    /// terminal denotes whether the application is a console program.
    pub terminal: Option<bool>,

    /// categories collects categories.
    pub categories: Option<Vec<String>>,

    /// build_dependencies collects build_dependencies.
    pub build_dependencies: Option<Vec<String>>,

    /// pkg_options collects pkg_options.
    pub pkg_options: Option<Vec<String>>,

    /// dependencies collects dependencies.
    pub dependencies: Option<Vec<String>>,

    /// conflicts collects conflicts.
    pub conflicts: Option<Vec<String>>,

    /// libs collects link libraries.
    pub libs: Option<Vec<String>>,

    /// provides collects provides.
    pub provides: Option<Vec<String>>,

    /// replaces collects replaces.
    pub replaces: Option<Vec<String>>,

    /// requires collects requires.
    pub requires: Option<Vec<String>>,

    /// supersedes collects supersedes.
    pub supersedes: Option<Vec<String>>,

    /// removable_dirs collects OpenBSD directories to remove on uninstall.
    pub removable_dirs: Option<Vec<String>>,

    /// dest maps destination file paths to source file paths.
    pub dest: Option<BTreeMap<String, String>>,

    /// pkg collects the packages to be built.
    pub pkg: Option<Vec<Pkg>>,

    /// artifacts caches the artifacts directory root.
    #[serde(skip)]
    artifacts: Option<path::PathBuf>,

    /// now caches the packaging timestamp.
    #[serde(skip)]
    now: Option<time::SystemTime>,
}

#[test]
fn test_chiri_codec() {
    let chiri: Chiri = Chiri::default();
    let chiri_toml: String = toml::to_string(&chiri).unwrap();
    let chiri2: Chiri = toml::from_str(&chiri_toml).unwrap();
    assert_eq!(chiri2, chiri);
}

impl fmt::Display for Chiri {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = toml::to_string_pretty(self).map_err(|_| fmt::Error)?;
        write!(f, "{s}")
    }
}

impl Chiri {
    /// load generates a Chiri.
    pub fn load(pth: &str) -> Result<Self, ChiriError> {
        let pth = path::PathBuf::from(pth);
        let toml_string = fs::read_to_string(&pth).with_path(&pth)?;
        let c: Chiri = toml::from_str(&toml_string)?;
        Ok(c)
    }

    /// validates performs a basic data integrity check.
    ///
    /// Common Options:
    ///
    /// * base_dir (optional)
    /// * copyright (requirements vary)
    /// * dest (hashmap of target path -> source path , default `{}`)
    /// * filename (optional)
    /// * license (syntax and requirements vary)
    /// * name (required, nonblank)
    /// * petal (`Petal`, default `{}`)
    /// * rev (syntax and requirements vary)
    /// * version (required, nonblank)
    pub fn validate(self: &Chiri) -> Result<(), ChiriError> {
        if self.now.is_none() {
            return Err(ChiriError::ValidationError(String::from(
                "now packaging timestamp missing",
            )));
        }

        Ok(())
    }

    /// bloom generates install media.
    pub fn bloom(self: &mut Chiri) -> Result<(), ChiriError> {
        self.now = Some(time::SystemTime::now());
        self.validate()?;

        #[cfg(not(unix))]
        eprintln!("warning: lossy source media file system metadata in non-unix environments");

        let pkgs = self.pkg.clone().unwrap_or_default();
        let artifact_root = artifacts_dir();
        self.artifacts = Some(artifact_root.clone());
        fs::create_dir_all(&artifact_root).with_path(&artifact_root)?;

        let mut pkgs2 = Vec::<Pkg>::new();
        let mut artifacts = HashSet::<path::PathBuf>::new();

        for pkg in pkgs {
            let mut pkg2 = pkg.clone();
            pkg2.merge(self);

            if let Some(true) = self.debug {
                eprintln!("pkg: {:?}", pkg2);
            }

            pkg2.clone().validate()?;
            let pkg_snapshot = pkg2.clone();
            pkg2.kind.build(&pkg_snapshot, self)?;
            let artifact = pkg2.kind.artifact_path();

            if artifacts.contains(&artifact) {
                return Err(ChiriError::ValidationError(format!(
                    "duplicate artifact file paths: {:?}",
                    artifact,
                )));
            }
            artifacts.insert(artifact);
            pkgs2.push(pkg2);
        }

        for pkg2 in pkgs2 {
            pkg2.bloom(self)?;
        }

        eprintln!("info: packages written to {:?}", artifact_root);

        Ok(())
    }
}

/// Attributes models file metadata.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Attributes {
    /// uid denotes a user ID.
    pub uid: Option<u32>,

    /// gid denotes a group ID.
    pub gid: Option<u32>,

    /// uname denotes a user name.
    pub uname: Option<String>,

    /// gname denotes a group name.
    pub gname: Option<String>,

    /// symlink_uname overrides uname for symlinks.
    pub symlink_uname: Option<String>,

    /// symlink_gname overrides gname for symlinks.
    pub symlink_gname: Option<String>,

    /// atime denotes an access timestamp.
    pub atime: Option<time::SystemTime>,

    /// mtime denotes a modification timestamp.
    pub mtime: Option<time::SystemTime>,

    /// nlink denotes CPIO nlink counters.
    pub nlink: Option<u32>,

    /// prefix prepends custom path adjustments.
    pub prefix: Option<String>,

    /// trailing_dir_slash may replicate bsdtar-style entries.
    pub trailing_dir_slash: Option<bool>,

    /// skip_explicit_dirs omits directory paths.
    pub skip_explicit_dirs: Option<bool>,
}

pub(crate) fn write_all_data<W: Write>(
    archive: &mut ArchiveWriter<W>,
    buf: &[u8],
) -> Result<(), ChiriError> {
    if !buf.is_empty() {
        archive.write_data(buf)?;
    }

    Ok(())
}

pub fn add_dir_header<W: Write, T: AsRef<path::Path>>(
    archive: &mut ArchiveWriter<W>,
    target: T,
    attributes: &Attributes,
) -> Result<(), ChiriError> {
    let target_str = target
        .as_ref()
        .to_str()
        .ok_or_else(|| ChiriError::UnrenderablePathError(target.as_ref().to_path_buf()))?;

    let t = if let Some(true) = attributes.trailing_dir_slash
        && !target_str.ends_with('/')
    {
        format!("{target_str}/")
    } else {
        target_str.to_string()
    };

    let metadata = EntryMetadata::builder(
        EntryKind::Dir,
        ArchivePath::from_utf8(format!(
            "{}{}",
            attributes.prefix.clone().unwrap_or_default(),
            t
        )),
    )
    .size(Some(0))
    .mode(Some(0o755))
    .owner(Owner {
        uid: attributes.uid.map(|e| e as u64),
        gid: attributes.gid.map(|e| e as u64),
        user: attributes.uname.as_deref().map(Vec::from),
        group: attributes.gname.as_deref().map(Vec::from),
    })
    .build();
    archive.start_entry(&metadata)?;
    write_all_data(archive, &[])?;
    archive.end_entry()?;

    Ok(())
}

/// fs_metadata_to_libarchive_oxide_owner converts `fs::Metadata` to `libarchive_oxide_core::metadata::EntryMetadata`.
pub fn fs_metadata_to_libarchive_oxide_metadata(
    entry: &str,
    metadata: fs::Metadata,
    attributes: &Attributes,
    link_target: Option<&str>,
) -> Result<EntryMetadata, ChiriError> {
    let entry2 = format!("{}{}", attributes.prefix.clone().unwrap_or_default(), entry);

    #[cfg(unix)]
    let mode = Some(metadata.mode());
    #[cfg(not(unix))]
    let mode = Some(if metadata.is_dir() { 0o755 } else { 0o644 });

    #[cfg(unix)]
    let uid = Some(metadata.uid());
    #[cfg(not(unix))]
    let uid = Some(0);

    #[cfg(unix)]
    let gid = Some(metadata.gid());
    #[cfg(not(unix))]
    let gid = Some(0);

    #[cfg(unix)]
    let uname: Option<String> = None;
    #[cfg(not(unix))]
    let uname: Option<String> = Some("root");

    #[cfg(unix)]
    let gname: Option<String> = None;
    #[cfg(not(unix))]
    let gname: Option<String> = Some("wheel");

    if metadata.is_dir() {
        return Ok(
            EntryMetadata::builder(EntryKind::Dir, ArchivePath::from_utf8(entry2))
                .mode(mode)
                .owner(Owner {
                    uid: attributes.uid.or(uid).map(|e| e as u64),
                    gid: attributes.gid.or(gid).map(|e| e as u64),
                    user: attributes
                        .uname
                        .as_deref()
                        .or(uname.as_deref())
                        .map(Vec::from),
                    group: attributes
                        .gname
                        .as_deref()
                        .or(gname.as_deref())
                        .map(Vec::from),
                })
                .size(Some(0))
                .build(),
        );
    }

    if metadata.is_symlink() {
        return Ok(
            EntryMetadata::builder(EntryKind::Symlink, ArchivePath::from_utf8(entry2))
                .mode(mode)
                .link_target(Some(ArchivePath::from_utf8(link_target.ok_or(
                    ChiriError::ValidationError(String::from("missing link_target")),
                )?)))
                .size(Some(0))
                .owner(Owner {
                    uid: attributes.uid.or(uid).map(|e| e as u64),
                    gid: attributes.gid.or(gid).map(|e| e as u64),
                    user: attributes
                        .symlink_uname
                        .as_deref()
                        .or(attributes.uname.as_deref())
                        .or(uname.as_deref())
                        .map(Vec::from),
                    group: attributes
                        .symlink_gname
                        .as_deref()
                        .or(attributes.gname.as_deref())
                        .or(gname.as_deref())
                        .map(Vec::from),
                })
                .build(),
        );
    }

    if !metadata.is_file() {
        return Err(ChiriError::UnsupportedFileSystemFileTypeError(entry.into()));
    }

    Ok(
        EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(entry2))
            .mode(mode)
            .size(Some(metadata.len()))
            .owner(Owner {
                uid: attributes.uid.or(uid).map(|e| e as u64),
                gid: attributes.gid.or(gid).map(|e| e as u64),
                user: attributes
                    .uname
                    .as_deref()
                    .or(uname.as_deref())
                    .map(Vec::from),
                group: attributes
                    .gname
                    .as_deref()
                    .or(gname.as_deref())
                    .map(Vec::from),
            })
            .build(),
    )
}

/// add_dir_with_root appends a directory recursively with a custom root directory.
pub fn add_dir_with_root<W: Write, S: AsRef<path::Path>, T: AsRef<path::Path>>(
    archive: &mut ArchiveWriter<W>,
    source: S,
    target: T,
    attributes: &Attributes,
) -> Result<(), ChiriError> {
    let source = source.as_ref();
    let target = target.as_ref();

    for entry in walkdir::WalkDir::new(source)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = entry?;
        let orig_pathbuf = entry.path();
        let rel_path = orig_pathbuf
            .strip_prefix(source)
            .unwrap_or(path::Path::new(""));

        let custom_archive_path = if rel_path.as_os_str().is_empty() {
            target.to_path_buf()
        } else {
            target.join(rel_path)
        };

        if custom_archive_path.is_empty() {
            continue;
        }

        let archive_path_str = custom_archive_path
            .to_str()
            .ok_or_else(|| ChiriError::UnrenderablePathError(custom_archive_path.clone()))?;

        let md = fs::symlink_metadata(orig_pathbuf).with_path(orig_pathbuf)?;

        if md.is_dir() {
            if let Some(true) = attributes.skip_explicit_dirs {
                continue;
            }

            let t = if let Some(true) = attributes.trailing_dir_slash
                && !archive_path_str.ends_with('/')
            {
                format!("{archive_path_str}/")
            } else {
                archive_path_str.to_string()
            };
            let meta = fs_metadata_to_libarchive_oxide_metadata(&t, md, attributes, None)?;
            archive.start_entry(&meta)?;
            write_all_data(archive, &[])?;
            archive.end_entry()?;
        } else if md.is_symlink() {
            let link_target = fs::read_link(orig_pathbuf).with_path(orig_pathbuf)?;
            let link_str = link_target
                .to_str()
                .ok_or_else(|| ChiriError::UnrenderablePathError(link_target.clone()))?;
            let meta = fs_metadata_to_libarchive_oxide_metadata(
                archive_path_str,
                md,
                attributes,
                Some(link_str),
            )?;
            archive.start_entry(&meta)?;
            write_all_data(archive, &[])?;
            archive.end_entry()?;
        } else if md.is_file() {
            let data = fs::read(orig_pathbuf).with_path(orig_pathbuf)?;
            let meta =
                fs_metadata_to_libarchive_oxide_metadata(archive_path_str, md, attributes, None)?;
            archive.start_entry(&meta)?;
            write_all_data(archive, &data)?;
            archive.end_entry()?;
        } else {
            return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                orig_pathbuf.into(),
            ));
        }
    }

    Ok(())
}

/// add_file_with_root appends a regular file or symlink with a custom path.
pub fn add_file_with_root<W: Write, S: AsRef<path::Path>, T: AsRef<path::Path>>(
    archive: &mut ArchiveWriter<W>,
    source: S,
    target: T,
    attributes: &Attributes,
) -> Result<(), ChiriError> {
    let source = source.as_ref();
    let target = target.as_ref();
    let metadata = fs::symlink_metadata(source).with_path(source)?;
    let target_str = target
        .to_str()
        .ok_or_else(|| ChiriError::UnrenderablePathError(target.to_path_buf()))?;

    if metadata.is_symlink() {
        let link_target = fs::read_link(source).with_path(source)?;
        let link_str = link_target
            .to_str()
            .ok_or_else(|| ChiriError::UnrenderablePathError(link_target.clone()))?;
        let meta = fs_metadata_to_libarchive_oxide_metadata(
            target_str,
            metadata,
            attributes,
            Some(link_str),
        )?;
        archive.start_entry(&meta)?;
        write_all_data(archive, &[])?;
        archive.end_entry()?;

        return Ok(());
    }

    if !metadata.is_file() {
        return Err(ChiriError::UnsupportedFileSystemFileTypeError(
            source.into(),
        ));
    }

    let data = fs::read(source).with_path(source)?;
    let meta = fs_metadata_to_libarchive_oxide_metadata(target_str, metadata, attributes, None)?;
    archive.start_entry(&meta)?;
    write_all_data(archive, &data)?;
    archive.end_entry()?;

    Ok(())
}

/// i64_to_systemtime converts UNIX epochs to SystemTime.
pub fn i64_to_systemtime(ts: i64) -> Result<time::SystemTime, ChiriError> {
    let duration = time::Duration::from_secs(ts.unsigned_abs());

    let ts_systemtime = if ts >= 0 {
        time::UNIX_EPOCH.checked_add(duration)
    } else {
        time::UNIX_EPOCH.checked_sub(duration)
    };

    ts_systemtime.ok_or(ChiriError::ValidationError(format!(
        "invalid timestamp: {ts}"
    )))
}

/// recursive_file_size_bytes calculates byte size of a given path.
pub fn recursive_file_size_bytes<P: AsRef<path::Path>>(pth: P) -> Result<u64, ChiriError> {
    let p = pth.as_ref();
    let metadata = p.metadata().with_path(p)?;

    if metadata.is_dir() {
        let mut size_b = 0u64;

        for entry in walkdir::WalkDir::new(p).sort_by_file_name() {
            let entry = entry?;
            let md = entry.metadata()?;
            size_b += md.len();
        }

        return Ok(size_b);
    }

    if metadata.is_symlink() || metadata.is_file() {
        return Ok(metadata.len());
    }

    Err(ChiriError::UnsupportedFileSystemFileTypeError(p.into()))
}
