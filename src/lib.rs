//! chiri provides predicates for generating software packages.

use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::EntryKind;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata, Owner};
use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;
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

/// Pkg builds software packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pkg {
    /// kind denotes a package type.
    pub kind: petal::Petal,

    /// petal overrides global petal entries.
    pub petal: Option<BTreeMap<String, String>>,

    /// dest overrides global dest entries.
    pub dest: Option<petal::Dest>,
}

impl fmt::Display for Pkg {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = toml::to_string_pretty(self).map_err(|_| fmt::Error)?;
        write!(f, "{s}")
    }
}

impl Pkg {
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
    pub fn bloom(self, chiri: &Chiri) -> Result<(), ChiriError> {
        self.kind.bloom(&self, chiri)
    }
}

/// Chiri builds software packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Chiri {
    /// debug enables additional logs.
    pub debug: Option<bool>,

    /// petal supplies additional build configuration to Petals (requirements vary by distro).
    pub petal: Option<BTreeMap<String, String>>,

    /// dest maps destination file paths to source file paths.
    pub dest: Option<petal::Dest>,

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
    /// * dest (hashmap of target path -> source path , default `{}`)
    /// * petal (`Petal`, required)
    /// * petal.base_dir (optional)
    /// * petal.copyright (requirements vary)
    /// * petal.filename (optional)
    /// * petal.license (syntax and requirements vary)
    /// * petal.name (required, nonblank)
    /// * petal.version (required, nonblank)
    pub fn validate(self: &Chiri) -> Result<(), ChiriError> {
        let petal = self.petal.clone().unwrap_or_default();

        if petal.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal table missing",
            )));
        }

        let blank = String::new();
        let name = petal.get("name").unwrap_or(&blank);

        if name.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.name blank/missing",
            )));
        }

        let version = petal.get("version").unwrap_or(&blank);

        if version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.version blank/missing",
            )));
        }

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
        let artifacts = artifacts_dir();
        self.artifacts = Some(artifacts.clone());
        fs::create_dir_all(&artifacts).with_path(&artifacts)?;

        for pkg in pkgs {
            let mut petal2 = self.petal.clone().unwrap_or_default();
            let pkg_petal = pkg.petal.clone().unwrap_or_default();
            petal2.extend(pkg_petal);

            let mut dest2 = self.dest.clone().unwrap_or_default();
            let pkg_dest = pkg.dest.clone().unwrap_or_default();
            dest2.extend(pkg_dest);

            let mut pkg2 = pkg.clone();
            pkg2.petal = Some(petal2);
            pkg2.dest = Some(dest2);

            if let Some(true) = self.debug {
                eprintln!("pkg: {:?}", pkg2);
            }

            pkg2.clone().validate()?;
            pkg2.bloom(self)?;
        }

        eprintln!("info: packages written to {:?}", artifacts);

        Ok(())
    }

    /// clean removes artifacts.
    pub fn clean(self: &Chiri) -> Result<(), ChiriError> {
        if path::Path::new(DEFAULT_CACHE).exists() {
            fs::remove_dir_all(DEFAULT_CACHE).with_path(DEFAULT_CACHE)?;
        }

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

    let metadata = EntryMetadata::builder(EntryKind::Dir, ArchivePath::from_utf8(t))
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
            EntryMetadata::builder(EntryKind::Dir, ArchivePath::from_utf8(entry))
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
            EntryMetadata::builder(EntryKind::Symlink, ArchivePath::from_utf8(entry))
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
        EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(entry))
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
