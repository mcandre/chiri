use backhand;
use clean_path;

#[cfg(unix)]
use walkdir::os::unix::MetadataExt;

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use std::str::FromStr;

use crate::{
    Chiri, Pkg,
    error::{ChiriError, ResultExt},
    petal::Petal,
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

impl Petal {
    /// emit_appimage generates AppImage packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (default `"appimage"`)
    /// * pkg.petal.categories (required, nonblank)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.compressor (default `"zstd"`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.executable (required, nonblank)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.icon (required, nonblank)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.rev (default `""`)
    /// * pkg.petal.runtime (required, nonblank)
    /// * pkg.petal.term (default `false`)
    /// * pkg.petal.version (required, nonblank)
    ///
    /// Copyright, license, and other metadata may be specified in:
    ///
    ///   `AppDir/usr/share/<identifier>.metainfo.xml`
    ///
    /// Runtime sources:
    ///
    /// * <https://github.com/AppImage/type2-runtime>
    /// * <https://github.com/VHSgunzo/uruntime>
    pub fn emit_appimage(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        #[cfg(not(unix))]
        eprintln!("warning: lossy source media file system metadata in non-unix environments");

        let blank = String::new();
        let appimage = String::from("appimage");
        let zstd = String::from("zstd");
        let terminal = String::from("false");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let runtime = petal.get("runtime").unwrap_or(&blank);
        let base_dir = petal.get("base_dir").unwrap_or(&appimage);
        let dist = petal.get("dist").unwrap_or(&blank);
        let categories = petal.get("categories").unwrap_or(&blank);
        let compressor = petal.get("compressor").unwrap_or(&zstd);
        let term = <bool as FromStr>::from_str(petal.get("terminal").unwrap_or(&terminal))?;
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let executable = petal.get("executable").unwrap_or(&blank);
        let icon = petal.get("icon").unwrap_or(&blank);
        let dest = pkg.dest.clone().unwrap_or_default();

        let compressor = match compressor.as_str() {
            "gzip" => backhand::compression::Compressor::Gzip,
            "lz4" => backhand::compression::Compressor::Lz4,
            "lzma" => backhand::compression::Compressor::Lzma,
            "lzo" => backhand::compression::Compressor::Lzo,
            "uncompressed" => backhand::compression::Compressor::Uncompressed,
            "xz" => backhand::compression::Compressor::Xz,
            "zstd" => backhand::compression::Compressor::Zstd,
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown squashfs compressor: {compressor}"
                )));
            }
        };

        if categories.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.categories blank/missing",
            )));
        }

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.chipset blank/missing",
            )));
        }

        if executable.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.executable blank/missing",
            )));
        }

        if icon.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.icon blank/missing",
            )));
        }

        if runtime.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.runtime blank/missing",
            )));
        }

        if !dest.contains_key("AppRun") {
            eprintln!("warning: missing dest.AppRun");
        }

        let icon_pth = path::Path::new(icon);
        let icon_basename = icon_pth
            .file_name()
            .ok_or(ChiriError::BasenameLookupError(icon_pth.into()))?
            .to_str()
            .ok_or(ChiriError::UnrenderablePathError(icon_pth.into()))?;
        let icon_sans_extension = icon_pth
            .file_stem()
            .ok_or(ChiriError::ExtensionLookupError(icon_pth.into()))?
            .to_str()
            .ok_or(ChiriError::UnrenderablePathError(icon_pth.into()))?;

        //
        // Generate desktop
        //

        let mut desktop_string = String::from("[Desktop Entry]");
        desktop_string.push_str("\nType=Application");
        desktop_string.push_str("\nVersion=1.0");
        desktop_string.push_str(&format!("\nName={name}"));
        desktop_string.push_str(&format!("\nExec={executable}"));
        desktop_string.push_str(&format!("\nIcon={icon_sans_extension}"));
        desktop_string.push_str(&format!("\nTerminal={term}"));
        desktop_string.push_str(&format!("\nCategories={categories}"));
        let desktop_cursor = io::Cursor::new(desktop_string.as_bytes());
        let desktop_filename = format!("/{name}.desktop");

        //
        // Generate squashfs
        //

        let mut squashfs_writer = backhand::FilesystemWriter::default();
        squashfs_writer.set_compressor(backhand::FilesystemCompressor::new(compressor, None)?);
        squashfs_writer.push_symlink(icon_basename, ".DirIcon", backhand::NodeHeader::default())?;
        squashfs_writer.push_file(desktop_cursor, desktop_filename, firejail_file_header(None))?;
        squashfs_writer.push_file_from_path(icon, icon_basename, firejail_file_header(None))?;

        //
        // Generate AppDir
        //

        let mut dirs_squashed = HashSet::<path::PathBuf>::new();

        for (target, source) in &dest {
            let target_string = target;
            let target = path::Path::new(&target);
            let source = path::Path::new(source);
            let metadata = source.metadata().with_path(source)?;
            let ancestors = path::Path::new(&target_string)
                .parent()
                .ok_or(ChiriError::ParentLookupError(target_string.into()))?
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

        let mut basename = format!("{name}-{version}");

        if !rev.is_empty() {
            basename.push('-');
            basename.push_str(rev);
        }

        basename.push('-');
        basename.push_str(chipset);

        if !dist.is_empty() {
            basename.push('.');
            basename.push_str(dist);
        }

        basename.push_str(".AppImage");

        let filename = petal.get("filename").unwrap_or(&basename);
        let appimage_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&appimage_artifacts_root).with_path(&appimage_artifacts_root)?;
        let artifact_filename = appimage_artifacts_root.join(filename);
        let mut f = fs::File::create(&artifact_filename).with_path(&artifact_filename)?;

        //
        // Generate .text segment
        //

        let runtime_content_bytes = fs::read(runtime).with_path(runtime)?;
        f.write_all(&runtime_content_bytes)
            .with_path(&artifact_filename)?;

        //
        // Generate .data segment
        //

        squashfs_writer.write_with_offset(&mut f, runtime_content_bytes.len() as u64)?;

        #[cfg(unix)]
        fs::set_permissions(&artifact_filename, fs::Permissions::from_mode(0o755))
            .with_path(artifact_filename)?;

        Ok(())
    }
}
