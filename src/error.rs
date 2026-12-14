use libarchive_oxide;
use libarchive_oxide_core;
use rpm;
use thiserror::Error;
use toml;
use uuid;

use std::io;
use std::path;
use std::process;

use crate::bom;

/// ChiriError models unsuccessful program states.
#[derive(Error, Debug)]
pub enum ChiriError {
    #[error("{0}")]
    ValidationError(String),

    #[error("unable to render path: {0}")]
    UnrenderablePathError(path::PathBuf),

    #[error("unsupported file system file type: {0}")]
    UnsupportedFileSystemFileTypeError(path::PathBuf),

    #[error("copy error: {source}: origin: {origin}, destination: {destination}")]
    CopyError {
        source: io::Error,
        origin: path::PathBuf,
        destination: path::PathBuf,
    },

    #[error("{source}: {path}")]
    IOError {
        source: io::Error,
        path: path::PathBuf,
    },

    #[error(transparent)]
    SystemTimeError(#[from] std::time::SystemTimeError),

    #[error(transparent)]
    JiffError(#[from] jiff::Error),

    #[error(transparent)]
    ParseBoolError(#[from] std::str::ParseBoolError),

    #[error(transparent)]
    ParseIntError(#[from] std::num::ParseIntError),

    #[error("unable to lookup basename of path: {0}")]
    BasenameLookupError(path::PathBuf),

    #[error("unable to lookup extension of path: {0}")]
    ExtensionLookupError(path::PathBuf),

    #[error("unable to lookup parent of path: {0}")]
    ParentLookupError(path::PathBuf),

    #[error(transparent)]
    StripPrefixError(#[from] path::StripPrefixError),

    #[error(transparent)]
    TOMLParseError(#[from] toml::de::Error),

    #[error(transparent)]
    LibarchiveStreamError(#[from] libarchive_oxide::stream::StreamError),

    #[error(transparent)]
    LibarchiveCoreError(#[from] libarchive_oxide_core::ArchiveError),

    #[error(transparent)]
    WalkdirError(#[from] walkdir::Error),

    #[error(transparent)]
    BackhandError(#[from] backhand::BackhandError),

    #[error(transparent)]
    RPMError(#[from] rpm::Error),

    #[error(transparent)]
    BomError(#[from] bom::Error),

    #[error(transparent)]
    UUIDError(#[from] uuid::Error),

    #[error("{0}")]
    CABError(String),
}

pub trait ResultExt<T> {
    // with_path wraps errors, preserving crucial path details.
    fn with_path<P: AsRef<path::Path>>(self, path: P) -> Result<T, ChiriError>;
}

impl<T> ResultExt<T> for std::io::Result<T> {
    fn with_path<P: AsRef<path::Path>>(self, path: P) -> Result<T, ChiriError> {
        self.map_err(|source| ChiriError::IOError {
            source,
            path: path.as_ref().into(),
        })
    }
}

impl die::PrintExit for ChiriError {
    fn print_exit(&self) -> ! {
        eprintln!("{}", self);
        process::exit(die::DEFAULT_EXIT_CODE);
    }
}
