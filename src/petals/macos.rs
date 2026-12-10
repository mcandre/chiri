use flate2::Compression;
use flate2::write::GzEncoder;
use libarchive_oxide::CpioDialect;
use libarchive_oxide::stream::ArchiveWriter;
use tempfile;

use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path;
use std::time;

use crate::{
    ArchiveEntry, Attributes, Chiri, EntryType, FileMetadata, Pkg, XarWriter, add_dir_header,
    add_file_with_root, bom,
    error::{ChiriError, ResultExt},
    petal::Petal,
    recursive_file_size_bytes,
};

pub use crate::xar;

fn build_file_metadata(entry_type: EntryType, mode: u32, attr: &Attributes) -> FileMetadata {
    let mut meta = FileMetadata::new()
        .with_type(entry_type)
        .with_mode(mode)
        .with_compression(false);

    match (attr.uid, attr.gid) {
        (Some(uid), Some(gid)) => {
            meta = meta.with_owner(uid, gid);
        }
        (Some(uid), None) => {
            meta.uid = Some(uid);
        }
        (None, Some(gid)) => {
            meta.gid = Some(gid);
        }
        (None, None) => {}
    }

    if let (Some(uname), Some(gname)) = (&attr.uname, &attr.gname) {
        meta = meta.with_names(uname.clone(), gname.clone());
    } else {
        if let Some(ref uname) = attr.uname {
            meta.user = Some(uname.clone());
        }
        if let Some(ref gname) = attr.gname {
            meta.group = Some(gname.clone());
        }
    }

    if let Some(mtime) = attr.mtime
        && let Ok(dur) = mtime.duration_since(time::UNIX_EPOCH)
    {
        meta = meta.with_mtime(dur.as_secs().to_string());
    }

    meta
}

fn add_dir_to_xar(
    writer: &mut XarWriter,
    entry_path: &str,
    attr: &Attributes,
) -> Result<(), ChiriError> {
    let meta = build_file_metadata(EntryType::Directory, 0o755, attr);
    writer.add_entry(ArchiveEntry::new(entry_path, Vec::new()).with_metadata(meta));
    Ok(())
}

fn add_file_to_xar(
    writer: &mut XarWriter,
    source: &path::Path,
    entry_path: &str,
    attr: &Attributes,
) -> Result<(), ChiriError> {
    let md = fs::symlink_metadata(source).with_path(source)?;
    #[cfg(unix)]
    let mode = md.mode();
    #[cfg(not(unix))]
    let mode = 0o644;

    let data = fs::read(source).with_path(source)?;
    let meta = build_file_metadata(EntryType::File, mode, attr);
    writer.add_entry(ArchiveEntry::new(entry_path, data).with_metadata(meta));
    Ok(())
}

fn add_dir_tree_to_xar(
    writer: &mut XarWriter,
    source_root: &path::Path,
    target_root: &str,
    attr: &Attributes,
) -> Result<(), ChiriError> {
    for entry in walkdir::WalkDir::new(source_root)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = entry?;
        let orig_pathbuf = entry.path();
        let rel_path = orig_pathbuf
            .strip_prefix(source_root)
            .unwrap_or(path::Path::new(""));

        let xar_path = if rel_path.as_os_str().is_empty() {
            target_root.to_string()
        } else {
            let rel_str = rel_path
                .to_str()
                .ok_or_else(|| ChiriError::UnrenderablePathError(rel_path.to_path_buf()))?;
            format!("{target_root}/{rel_str}")
        };

        let md = fs::symlink_metadata(orig_pathbuf).with_path(orig_pathbuf)?;

        if md.is_dir() {
            add_dir_to_xar(writer, &xar_path, attr)?;
        } else if md.is_symlink() {
            let link_target = fs::read_link(orig_pathbuf).with_path(orig_pathbuf)?;
            let link_str = link_target
                .to_str()
                .ok_or_else(|| ChiriError::UnrenderablePathError(link_target.clone()))?;
            #[cfg(unix)]
            let mode = md.mode();
            #[cfg(not(unix))]
            let mode = 0o777;

            let meta = build_file_metadata(EntryType::Symlink, mode, attr);
            writer.add_entry(
                ArchiveEntry::new(xar_path, link_str.as_bytes().to_vec()).with_metadata(meta),
            );
        } else if md.is_file() {
            add_file_to_xar(writer, orig_pathbuf, &xar_path, attr)?;
        } else {
            return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                orig_pathbuf.to_path_buf(),
            ));
        }
    }

    Ok(())
}

impl Petal {
    /// emit_macos generates macOS packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (default `"macos"`)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.gid (optional)
    /// * pkg.petal.gname (optional)
    /// * pkg.petal.identifier (required, nonblank)
    /// * pkg.petal.license (SPDX license expression, default `""`)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.rev (default `""`)
    /// * pkg.petal.uid (optional)
    /// * pkg.petal.uname (optional)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_macos(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let now = time::SystemTime::now();
        let blank = String::new();
        let macos = String::from("macos");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let base_dir = petal.get("base_dir").unwrap_or(&macos);
        let dist = petal.get("dist").unwrap_or(&blank);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let identifier = petal.get("identifier").unwrap_or(&blank);
        let copyright = petal.get("copyright").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let mut uid = Some(0u32);

        if let Some(uid_string) = petal.get("uid") {
            uid = Some(uid_string.parse::<u32>().map_err(|_| {
                ChiriError::ValidationError(format!("invalid u32: uid: {uid_string}"))
            })?);
        }

        let mut gid = Some(0u32);

        if let Some(gid_string) = petal.get("gid") {
            gid = Some(gid_string.parse::<u32>().map_err(|_| {
                ChiriError::ValidationError(format!("invalid u32: gid: {gid_string}"))
            })?);
        }

        let uname = petal.get("uname").cloned();
        let gname = petal.get("gname").cloned();
        let dest = pkg.dest.clone().unwrap_or_default();

        if identifier.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.identifier blank/missing",
            )));
        }

        //
        // Generate base.pkg/
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let pkg_dir = t_pth.join("pkg");
        let base_pkg_dir = pkg_dir.join("base.pkg");
        fs::create_dir_all(&base_pkg_dir).with_path(&base_pkg_dir)?;

        //
        // Generate AppDir
        //

        let appdir_pth = t_pth.join("AppDir");
        fs::create_dir_all(&appdir_pth).with_path(&appdir_pth)?;

        for (target, source) in &dest {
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

        let mtime = fs::FileTimes::new().set_modified(now);

        for entry in walkdir::WalkDir::new(&appdir_pth) {
            let entry = entry?;
            let entry_pth = entry.path();
            fs::set_times(entry_pth, mtime).with_path(entry_pth)?;
        }

        //
        // Generate Bom
        //

        let bom_filename = base_pkg_dir.join("Bom");
        bom::create_bom(&appdir_pth, uid, gid)?.write(&bom_filename)?;

        //
        // Generate Payload (gzip-compressed CPIO odc archive)
        //

        let payload_filename = base_pkg_dir.join("Payload");
        let mut cpio_archive =
            ArchiveWriter::with_cpio_dialect(Vec::new(), CpioDialect::Odc, Default::default());

        let payload_attributes = Attributes {
            uid,
            gid,
            uname,
            gname,
            atime: None,
            mtime: Some(now),
            nlink: None,
            trailing_dir_slash: None,
            skip_explicit_dirs: None,
        };

        for entry in walkdir::WalkDir::new(&appdir_pth).sort_by_file_name() {
            let mut payload_attribute = payload_attributes.clone();
            let entry = entry?;
            let entry_pth = entry.path();
            let metadata = entry_pth.metadata().with_path(entry_pth)?;
            let entry_pth_relative = entry_pth.strip_prefix(&appdir_pth)?;
            let entry_pth_relative_string = entry_pth_relative
                .to_str()
                .ok_or(ChiriError::UnrenderablePathError(entry_pth_relative.into()))?;
            payload_attribute.nlink = Some(metadata.nlink() as u32);

            if entry_pth_relative_string.is_empty() {
                add_dir_header(&mut cpio_archive, ".", &payload_attribute)?;
                continue;
            }

            let target = format!("./{entry_pth_relative_string}");

            if metadata.is_dir() {
                add_dir_header(&mut cpio_archive, target, &payload_attribute)?;
                continue;
            }

            if metadata.is_file() {
                add_file_with_root(&mut cpio_archive, entry_pth, target, &payload_attribute)?;
            }
        }

        let cpio_bytes = cpio_archive.finish()?;
        let mut gz_encoder = GzEncoder::new(Vec::new(), Compression::default());
        gz_encoder.write_all(&cpio_bytes).with_path("<tmp>")?;
        let payload_gz_bytes = gz_encoder.finish().with_path("<tmp>")?;
        fs::write(&payload_filename, payload_gz_bytes).with_path(&payload_filename)?;

        //
        // Generate PackageInfo
        //

        let mut total_size_b = 0u64;

        for source in dest.values() {
            total_size_b += recursive_file_size_bytes(source)?;
        }

        let metrics_kib = ((total_size_b as f64) / 1024.0f64).ceil() as u64;
        let metrics_files = walkdir::WalkDir::new(&appdir_pth)
            .into_iter()
            .collect::<Vec<_>>()
            .len() as u64;

        let mut packageinfo_string = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>");
        packageinfo_string.push_str(&format!("\n<pkg-info auth=\"root\" format-version=\"2\" identifier=\"{identifier}\" install-location=\"/\" version=\"{version}\">"));
        packageinfo_string.push_str(&format!(
            "\n    <payload installKBytes=\"{metrics_kib}\" numberOfFiles=\"{metrics_files}\" />"
        ));
        packageinfo_string.push_str("\n    <scripts/>");
        packageinfo_string.push_str("\n</pkg-info>");
        packageinfo_string.push('\n');

        let packageinfo_filename = base_pkg_dir.join("PackageInfo");
        fs::write(&packageinfo_filename, packageinfo_string).with_path(&packageinfo_filename)?;

        let resources_dir = pkg_dir.join("Resources");
        let should_generate_eula = !copyright.is_empty() || !license.is_empty();

        if should_generate_eula {
            //
            // Generate Resources
            //

            fs::create_dir_all(&resources_dir).with_path(&resources_dir)?;

            //
            // Generate license.html
            //

            let mut license_string = String::from("<!doctype html>");
            license_string.push_str("\n<html>");
            license_string.push_str("\n<head>");
            license_string.push_str("\n    <meta charset=\"utf-8\">");
            license_string
                .push_str("\n    <meta name=\"viewport\" content=\"width=device-width\">");
            license_string.push_str("\n    <title>License</title>");
            license_string.push_str("\n</head>");
            license_string.push_str("\n<body>");

            if !copyright.is_empty() {
                license_string.push_str(&format!("\n<p>{copyright}</p>"));
            }

            if !license.is_empty() {
                license_string.push_str(&format!("\n<p>{license}</p>"));
            }

            license_string.push_str("\n</body>");
            license_string.push_str("\n</html>");
            license_string.push('\n');

            let license_filename = resources_dir.join("license.html");
            fs::write(&license_filename, license_string).with_path(license_filename)?;
        }

        //
        // Generate Distribution
        //

        let authoring_tool = "com.github.mcandre.chiri";
        let authoring_tool_version = env!("CARGO_PKG_VERSION");
        let authoring_tool_build = "1";

        let mut distribution_string = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>");
        distribution_string.push_str(&format!("\n<installer-script minSpecVersion=\"1.000000\" authoringTool=\"{authoring_tool}\" authoringToolVersion=\"{authoring_tool_version}\" authoringToolBuild=\"{authoring_tool_build}\">"));
        distribution_string.push_str(&format!("\n    <title>{name}</title>"));

        if should_generate_eula {
            distribution_string
                .push_str("\n    <license file=\"license.html\" mime-type=\"text/html\" />");
        }

        distribution_string
            .push_str("\n    <options customize=\"never\" allow-external-scripts=\"no\" />");
        distribution_string.push_str("\n    <domains enable_anywhere=\"true\" />");
        distribution_string.push_str("\n    <domains enable_localSystem=\"true\" />");
        distribution_string.push_str("\n    <choices-outline>");
        distribution_string.push_str("\n        <line choice=\"choice1\" />");
        distribution_string.push_str("\n    </choices-outline>");
        distribution_string.push_str("\n    <choice id=\"choice1\" title=\"base\">");
        distribution_string.push_str(&format!(
            "\n        <pkg-ref id=\"{identifier}.base.pkg\" />"
        ));
        distribution_string.push_str("\n    </choice>");
        distribution_string.push_str(&format!("\n    <pkg-ref id=\"{identifier}.base.pkg\" installKBytes=\"{metrics_kib}\" version=\"{version}\" auth=\"Root\">#base.pkg</pkg-ref>"));
        distribution_string.push_str("\n</installer-script>");
        distribution_string.push('\n');

        let distribution_filename = pkg_dir.join("Distribution");
        fs::write(&distribution_filename, distribution_string).with_path(&distribution_filename)?;

        //
        // Generate PKG (XAR)
        //

        let pkg_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&pkg_artifacts_root).with_path(&pkg_artifacts_root)?;

        let mut basename = String::from(name);

        if !chipset.is_empty() {
            basename.push('-');
            basename.push_str(chipset);
        }

        basename.push('-');
        basename.push_str(version);

        if !rev.is_empty() {
            basename.push('-');
            basename.push_str(rev);
        }

        if !dist.is_empty() {
            basename.push('-');
            basename.push_str(dist);
        }

        basename.push_str(".pkg");

        let filename = petal.get("filename").unwrap_or(&basename);
        let artifact_filename = pkg_artifacts_root.join(filename);

        let spec_attributes = Attributes {
            uid: Some(0u32),
            gid: Some(0u32),
            uname: Some(String::from("root")),
            gname: Some(String::from("root")),
            atime: None,
            mtime: Some(now),
            nlink: None,
            trailing_dir_slash: None,
            skip_explicit_dirs: None,
        };

        let mut xar_writer = XarWriter::new();
        add_dir_to_xar(&mut xar_writer, "base.pkg", &spec_attributes)?;
        add_file_to_xar(
            &mut xar_writer,
            &payload_filename,
            "base.pkg/Payload",
            &spec_attributes,
        )?;
        add_file_to_xar(
            &mut xar_writer,
            &bom_filename,
            "base.pkg/Bom",
            &spec_attributes,
        )?;
        add_file_to_xar(
            &mut xar_writer,
            &packageinfo_filename,
            "base.pkg/PackageInfo",
            &spec_attributes,
        )?;

        if should_generate_eula {
            add_dir_tree_to_xar(
                &mut xar_writer,
                &resources_dir,
                "Resources",
                &spec_attributes,
            )?;
        }

        add_file_to_xar(
            &mut xar_writer,
            &distribution_filename,
            "Distribution",
            &spec_attributes,
        )?;

        let xar_bytes = xar_writer.to_bytes().with_path(&artifact_filename)?;
        fs::write(&artifact_filename, xar_bytes).with_path(&artifact_filename)?;

        Ok(())
    }
}
