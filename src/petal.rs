use enum_dispatch::enum_dispatch;
use serde::{self, Deserialize, Deserializer, Serialize, Serializer};

use std::fmt::Debug;
use std::path;

use crate::{Chiri, Pkg, error::ChiriError, petals};

/// Petal generates software packages for various package managers.
#[enum_dispatch]
pub trait Petal {
    /// build validates and caches intermediate package configuration.
    fn build(&mut self, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError>;

    /// base_dir generates package artifact base directories.
    fn base_dir(&self) -> path::PathBuf;

    /// artifact_path generates package artifact file paths.
    fn artifact_path(&self) -> path::PathBuf;

    /// bloom generates an installer.
    ///
    /// Common Options:
    ///
    /// * dest (hashmap of target path -> source path, default `{}`)
    /// * petal (`PetalKind`, required)
    /// * petal.base_dir (optional)
    /// * petal.copyright (requirements vary)
    /// * petal.dependencies (default `[]`)
    /// * petal.filename (optional)
    /// * petal.license (syntax and requirements vary)
    /// * petal.name (required, nonblank)
    /// * petal.version (required, nonblank)
    fn bloom(&self) -> Result<(), ChiriError>;
}

macro_rules! petal_kinds {
    ($($(#[$attr:meta])* $variant:ident($ty:ty)),* $(,)?) => {
        /// PetalKind identifies a target package manager format.
        #[enum_dispatch(Petal)]
        #[derive(Clone, Debug, PartialEq)]
        pub enum PetalKind {
            $($(#[$attr])* $variant($ty),)*
        }

        #[derive(Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        enum PetalKindTag {
            $($variant,)*
        }

        impl Serialize for PetalKind {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let tag = match self {
                    $(Self::$variant(_) => PetalKindTag::$variant,)*
                };
                tag.serialize(s)
            }
        }

        impl<'de> Deserialize<'de> for PetalKind {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                match PetalKindTag::deserialize(d)? {
                    $(PetalKindTag::$variant => Ok(Self::$variant(<$ty>::default())),)*
                }
            }
        }
    };
}

petal_kinds! {
    /// Tarball builds generic UNIX tape archives.
    Tarball(petals::tarball::Tarball),

    /// Alpine builds apk (Alpine Linux family) v2 packages.
    Alpine(petals::alpine::Alpine),

    /// AppImage builds AppImage packages.
    AppImage(petals::appimage::AppImage),

    /// Arch builds Arch Linux packages.
    Arch(petals::arch::Arch),

    /// Crux builds generic UNIX tarballs.
    Crux(petals::crux::Crux),

    /// Deb builds Debian family packages.
    Deb(petals::deb::Deb),

    /// Dragonfly builds Dragonfly BSD packages.
    Dragonfly(petals::dragonfly::Dragonfly),

    /// FreeBSD builds FreeBSD family packages.
    FreeBSD(petals::freebsd::FreeBSD),

    /// MacOS builds macOS packages.
    MacOS(petals::macos::MacOS),

    /// Msi builds Windows (MSI) packages.
    Msi(petals::msi::Msi),

    /// NetBSD builds NetBSD family packages.
    NetBSD(petals::netbsd::NetBSD),

    /// OpenBSD builds OpenBSD family packages.
    OpenBSD(petals::openbsd::OpenBSD),

    /// Pet builds Puppy Linux family packages.
    Pet(petals::pet::Pet),

    /// Rpm builds RHEL family packages.
    Rpm(petals::rpm::Rpm),

    /// Slackware builds Slackware packages.
    Slackware(petals::slackware::Slackware),

    /// Solus builds Solus packages.
    Solus(petals::solus::Solus),

    /// Void builds XBPS packages.
    Void(petals::void::Void),
}

impl Default for PetalKind {
    fn default() -> Self {
        PetalKind::Tarball(petals::tarball::Tarball::default())
    }
}
