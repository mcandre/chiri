use backhand;
use clean_path;
use serde::{self, Deserialize, Serialize};

#[cfg(unix)]
use walkdir::os::unix::MetadataExt;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use crate::{
    Chiri, Petal, Pkg,
    error::{ChiriError, ResultExt},
};

/// firejail_dir_header generates default, firejail compatible directory headers.
pub fn firejail_dir_header(mode_option: Option<u32>) -> backhand::NodeHeader {
    backhand::NodeHeader {
        #[cfg(unix)]
        permissions: ((mode_option.unwrap_or(0o755) & 0o0777) | 0o755) as u16,

        #[cfg(not(unix))]
        permissions: 0o755,
        uid: 0,
        gid: 0,
        mtime: 0,
    }
}

/// firejail_file_header generates default, firejail compatible file headers.
pub fn firejail_file_header(mode_option: Option<u32>) -> backhand::NodeHeader {
    backhand::NodeHeader {
        #[cfg(unix)]
        permissions: (mode_option.unwrap_or(0o644) | 0o644) as u16,

        #[cfg(not(unix))]
        permissions: 0o644,

        uid: 0,
        gid: 0,
        mtime: 0,
    }
}

/// firejail_executable_header generates default, firejail compatible executable headers.
pub fn firejail_executable_header(mode_option: Option<u32>) -> backhand::NodeHeader {
    firejail_dir_header(mode_option)
}

/// firejail_symlink_header generates default, firejail compatible symlink headers.
pub fn firejail_symlink_header() -> backhand::NodeHeader {
    backhand::NodeHeader {
        permissions: 0o777,
        uid: 0,
        gid: 0,
        mtime: 0,
    }
}

/// AppImage generates AppImage packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct AppImage {
    base_dir: path::PathBuf,
    categories: Vec<String>,
    chipset: String,
    compressor: String,
    dest: BTreeMap<String, String>,
    dist: String,
    executable: String,
    filename: String,
    icon: String,
    name: String,
    rev: String,
    runtime: String,
    terminal: bool,
    version: String,
}

impl Petal for AppImage {
    /// Options:
    ///
    /// * pkg.base_dir (default `"appimage"`)
    /// * pkg.categories (required, nonempty) <https://specifications.freedesktop.org/menu/latest/category-registry.html>
    /// * pkg.chipset (required, nonblank)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.compressor (default `"zstd"`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.executable (required, nonblank)
    /// * pkg.petal.icon (required, nonblank)
    /// * pkg.petal.runtime (required, nonblank)
    /// * pkg.rev (default `""`)
    /// * pkg.terminal (default `false`)
    /// * pkg.version (required, nonblank)
    ///
    /// Copyright, license, and other metadata may be specified in:
    ///
    ///   `AppDir/usr/share/<identifier>.metainfo.xml`
    ///
    /// Runtime sources:
    ///
    /// * <https://github.com/AppImage/type2-runtime>
    /// * <https://github.com/VHSgunzo/uruntime>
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

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;

        let executable = petal.get("executable").cloned().unwrap_or_default();

        if executable.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.executable blank/missing",
            )));
        }

        self.executable = executable;

        let runtime = petal.get("runtime").cloned().unwrap_or_default();

        if runtime.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.runtime blank/missing",
            )));
        }

        self.runtime = runtime;

        let icon = petal.get("icon").cloned().unwrap_or_default();

        if icon.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.icon blank/missing",
            )));
        }

        self.icon = icon;

        let dest = pkg.dest.clone().unwrap_or_default();

        if !dest.contains_key("AppRun") {
            eprintln!("warning: missing dest.AppRun");
        }

        self.dest = dest;
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(String::from("appimage")));
        self.compressor = petal
            .get("compressor")
            .cloned()
            .unwrap_or(String::from("zstd"));
        self.dist = petal.get("dist").cloned().unwrap_or_default();
        self.rev = pkg.rev.clone().unwrap_or_default();
        self.terminal = pkg.terminal.unwrap_or_default();

        let mut basename = format!("{}-{}", self.name, self.version);

        if !self.rev.is_empty() {
            basename.push_str(&format!("-{}", self.rev));
        }

        basename.push_str(&format!("-{}", self.chipset));

        if !self.dist.is_empty() {
            basename.push_str(&format!(".{}", self.dist));
        }

        basename.push_str(".AppImage");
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
        let dest = self.dest.clone();
        let executable = self.executable.clone();
        let icon = self.icon.clone();
        let name = self.name.clone();
        let runtime = self.runtime.clone();

        let compressor = match self.compressor.as_str() {
            "gzip" => backhand::compression::Compressor::Gzip,
            "lz4" => backhand::compression::Compressor::Lz4,
            "lzma" => backhand::compression::Compressor::Lzma,
            "lzo" => backhand::compression::Compressor::Lzo,
            "uncompressed" => backhand::compression::Compressor::Uncompressed,
            "xz" => backhand::compression::Compressor::Xz,
            "zstd" => backhand::compression::Compressor::Zstd,
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown squashfs compressor: {}",
                    self.compressor,
                )));
            }
        };

        //
        // Generate desktop
        //

        let icon_pth = path::Path::new(&icon);
        let icon_basename = icon_pth
            .file_name()
            .ok_or(ChiriError::BasenameLookupError(icon_pth.into()))?
            .to_str()
            .ok_or(ChiriError::UnrenderablePathError(icon_pth.into()))?;
        let mut desktop_string = String::from("[Desktop Entry]\n");
        desktop_string.push_str("Type=Application\n");
        desktop_string.push_str("Version=1.0\n");
        desktop_string.push_str(&format!("Name={}\n", name));
        desktop_string.push_str(&format!("Exec={}\n", executable));
        desktop_string.push_str(&format!(
            "Icon={}\n",
            icon_pth
                .file_stem()
                .ok_or(ChiriError::ExtensionLookupError(icon_pth.into()))?
                .to_str()
                .ok_or(ChiriError::UnrenderablePathError(icon_pth.into()))?
        ));
        desktop_string.push_str(&format!("Terminal={}\n", self.terminal));
        desktop_string.push_str(&format!("Categories={}\n", self.categories.join(";")));
        let desktop_cursor = io::Cursor::new(desktop_string.as_bytes());
        let desktop_filename = format!("/{}.desktop", name);

        //
        // Generate squashfs
        //

        let mut squashfs_writer = backhand::FilesystemWriter::default();
        squashfs_writer.set_compressor(backhand::FilesystemCompressor::new(compressor, None)?);
        squashfs_writer.push_symlink(icon_basename, ".DirIcon", backhand::NodeHeader::default())?;
        squashfs_writer.push_file(desktop_cursor, desktop_filename, firejail_file_header(None))?;
        squashfs_writer.push_file_from_path(&icon, icon_basename, firejail_file_header(None))?;

        //
        // Generate AppDir
        //

        let mut dirs_squashed = HashSet::<path::PathBuf>::new();

        for (target, source) in dest {
            let target_string = target.clone();
            let target = path::Path::new(&target);
            let source = path::Path::new(&source);
            let metadata = source.metadata().with_path(source)?;
            let ancestors = path::Path::new(&target_string)
                .parent()
                .ok_or(ChiriError::ParentLookupError(target.to_path_buf()))?
                .ancestors()
                .into_iter()
                .filter(|e| !e.is_empty() && *e != target)
                .collect::<Vec<&path::Path>>()
                .into_iter()
                .rev();

            for ancestor in ancestors {
                let p = path::PathBuf::from(ancestor.as_os_str());
                let ancestor = p
                    .to_str()
                    .ok_or(ChiriError::UnrenderablePathError(p.clone()))?
                    .to_string();
                let ancestor_clean = clean_path::clean(ancestor);

                if !dirs_squashed.contains(&ancestor_clean) {
                    squashfs_writer.push_dir(&p, firejail_dir_header(None))?;
                    dirs_squashed.insert(ancestor_clean);
                }
            }

            if metadata.is_dir() {
                for entry in walkdir::WalkDir::new(source).sort_by_file_name() {
                    let entry = entry?;
                    let md = entry.metadata()?;
                    let entry_pth = entry.path();
                    let source_str = source
                        .to_str()
                        .ok_or(ChiriError::UnrenderablePathError(source.into()))?;
                    let entry_pth_relative = entry_pth.strip_prefix(source_str)?;
                    let entry_adoptee = target.join(entry_pth_relative);
                    let entry_adoptee_string = entry_adoptee
                        .to_str()
                        .ok_or(ChiriError::UnrenderablePathError(entry_adoptee.clone()))?
                        .to_string();

                    if md.is_dir() {
                        #[cfg(unix)]
                        let mode = Some(md.mode());
                        #[cfg(not(unix))]
                        let mode = None;

                        squashfs_writer
                            .push_dir(&entry_adoptee_string, firejail_dir_header(mode))?;
                        dirs_squashed.insert(clean_path::clean(entry_adoptee_string));
                    } else if md.is_symlink() {
                        let link_target = fs::read_link(entry_pth).with_path(entry_pth)?;
                        squashfs_writer.push_symlink(
                            link_target,
                            entry_adoptee_string,
                            firejail_symlink_header(),
                        )?;
                    } else if md.is_file() {
                        #[cfg(unix)]
                        let mode = Some(md.mode());
                        #[cfg(not(unix))]
                        let mode = None;

                        squashfs_writer.push_file_from_path(
                            entry_pth,
                            entry_adoptee_string,
                            firejail_file_header(mode),
                        )?;
                    } else {
                        return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                            entry_pth.into(),
                        ));
                    }
                }
            } else if metadata.is_symlink() {
                let link_target = fs::read_link(source).with_path(source)?;
                squashfs_writer.push_symlink(
                    link_target,
                    target_string,
                    firejail_symlink_header(),
                )?;
            } else if metadata.is_file() {
                #[cfg(unix)]
                let mode = Some(metadata.permissions().mode());
                #[cfg(not(unix))]
                let mode = None;

                squashfs_writer.push_file_from_path(
                    source,
                    target_string,
                    firejail_file_header(mode),
                )?;
            } else {
                return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                    source.into(),
                ));
            }
        }

        //
        // Generate AppImage
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let mut f = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;

        //
        // Generate .text segment
        //

        let runtime_content_bytes = fs::read(&runtime).with_path(runtime)?;
        f.write_all(&runtime_content_bytes)
            .with_path(&artifact_pth)?;

        //
        // Generate .data segment
        //

        squashfs_writer.write_with_offset(&mut f, runtime_content_bytes.len() as u64)?;

        #[cfg(unix)]
        fs::set_permissions(&artifact_pth, fs::Permissions::from_mode(0o755))
            .with_path(artifact_pth)?;

        Ok(())
    }
}
