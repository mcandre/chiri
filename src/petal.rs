use serde::{self, Deserialize, Serialize};

use std::collections::BTreeMap;
use std::fmt::Debug;

use crate::{Chiri, Pkg, error::ChiriError};

/// Petal generates software packages for various package managers.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Petal {
    /// Tarball builds generic UNIX tape archives.
    #[default]
    Tarball,

    /// Alpine builds apk (Alpine Linux family) v2 packages.
    Alpine,

    /// AppImage builds AppImage packages.
    AppImage,

    /// Arch builds Arch Linux packages.
    Arch,

    /// Crux builds generic UNIX tarballs.
    Crux,

    /// Deb builds Debian family packages.
    Deb,

    /// FreeBSD builds FreeBSD family packages.
    FreeBSD,

    /// MacOS builds macOS packages.
    MacOS,

    /// Msi builds Windows (MSI) packages.
    Msi,

    /// NetBSD builds NetBSD family packages.
    NetBSD,

    /// OpenBSD builds OpenBSD family packages.
    OpenBSD,

    /// Rpm builds RHEL family packages.
    Rpm,

    /// Slackware builds Slackware packages.
    Slackware,
}

impl Petal {
    /// bloom generates an installer.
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
    pub fn bloom(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        match self {
            Petal::Alpine => self.emit_alpine(pkg, chiri),
            Petal::AppImage => self.emit_appimage(pkg, chiri),
            Petal::Arch => self.emit_arch(pkg, chiri),
            Petal::Crux => self.emit_crux(pkg, chiri),
            Petal::Deb => self.emit_deb(pkg, chiri),
            Petal::FreeBSD => self.emit_freebsd(pkg, chiri),
            Petal::MacOS => self.emit_macos(pkg, chiri),
            Petal::Msi => self.emit_msi(pkg, chiri),
            Petal::NetBSD => self.emit_netbsd(pkg, chiri),
            Petal::OpenBSD => self.emit_openbsd(pkg, chiri),
            Petal::Rpm => self.emit_rpm(pkg, chiri),
            Petal::Slackware => self.emit_slackware(pkg, chiri),
            Petal::Tarball => self.emit_tarball(pkg, chiri),
        }
    }
}

/// Dest maps destination file paths to source media file paths.
pub type Dest = BTreeMap<String, String>;
