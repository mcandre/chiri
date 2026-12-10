use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use sha1::Digest;
use tar::{Archive, Builder, EntryType, Header};
use tempfile;

use std::fs;
use std::io::{Read, Write};
use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    petal::Petal,
    recursive_file_size_bytes, write_all_data,
};

/// TAR_BLOCK_SIZE aligns tar blocks.
const TAR_BLOCK_SIZE: usize = 512;

/// format_pax_record generates PAX extended attribute records.
pub fn format_pax_record(key: &str, value: &str) -> String {
    let body = format!(" {key}={value}\n");
    let mut total_len = body.len() + 1;
    loop {
        let digits = total_len.to_string().len();
        let candidate = digits + body.len();
        if candidate == total_len {
            return format!("{total_len}{body}");
        }
        total_len = candidate;
    }
}

/// PAX_KEY_SHA1 labels apk v2 file checksums.
pub const PAX_KEY_SHA1: &str = "APK-TOOLS.checksum.SHA1";

/// truncate_utf8 truncates UTF-8 runes.
fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// append_pax_checksum inserts checksum PAX attributes for degenerate package managers.
fn append_pax_checksum<W: Write, P: AsRef<path::Path>>(
    builder: &mut Builder<W>,
    entry_path: &path::Path,
    checksum_hex: &str,
    output_gz: P,
) -> Result<(), ChiriError> {
    let record = format_pax_record(PAX_KEY_SHA1, checksum_hex);
    let pax_bytes = record.as_bytes();

    let mut pax_header = Header::new_ustar();
    pax_header.set_entry_type(EntryType::XHeader);
    pax_header.set_size(pax_bytes.len() as u64);
    pax_header.set_mode(0o644);
    pax_header.set_uid(0);
    pax_header.set_gid(0);
    pax_header.set_mtime(0);

    let pax_name = format!("PaxHeader/{}", entry_path.display());
    let truncated_name = truncate_utf8(&pax_name, 99);
    pax_header.set_path(truncated_name).with_path(&output_gz)?;
    pax_header.set_cksum();

    builder
        .append(&pax_header, pax_bytes)
        .with_path(&output_gz)?;

    Ok(())
}

/// abuild_tar_hash injects PAX extended attributes, a la `abuild-tar --hash`.
pub fn abuild_tar_hash<P: AsRef<path::Path>>(
    input_gz: P,
    output_gz: P,
    level: Compression,
) -> Result<(), ChiriError> {
    let input_file = fs::File::open(&input_gz).with_path(&input_gz)?;
    let mut archive = Archive::new(GzDecoder::new(input_file));
    let output_file = fs::File::create(&output_gz).with_path(&output_gz)?;
    let gz_encoder = GzEncoder::new(output_file, level);
    let mut builder = Builder::new(gz_encoder);

    for entry_res in archive.entries().with_path(&input_gz)? {
        let mut entry = entry_res.with_path(&input_gz)?;
        let entry_type = entry.header().entry_type();

        if matches!(
            entry_type,
            EntryType::XHeader
                | EntryType::XGlobalHeader
                | EntryType::GNULongName
                | EntryType::GNULongLink
        ) {
            continue;
        }

        let is_regular = entry_type == EntryType::Regular || entry_type == EntryType::Continuous;
        let entry_path = entry.path().with_path(&input_gz)?.into_owned();

        // Read/hash payload bytes and buffer or spool large entries as needed.
        let mut payload = Vec::new();
        entry.read_to_end(&mut payload).with_path(&input_gz)?;

        if is_regular {
            let checksum_bytes = sha1::Sha1::digest(&payload);
            let checksum_hex = hex::encode(checksum_bytes);
            append_pax_checksum(&mut builder, &entry_path, &checksum_hex, &output_gz)?;
        }

        let mut header: Header = entry.header().clone();
        header.set_size(payload.len() as u64);
        header.set_cksum();
        builder
            .append(&header, payload.as_slice())
            .with_path(&output_gz)?;
    }

    let gz_encoder = builder.into_inner().with_path(&output_gz)?;
    gz_encoder.finish().with_path(output_gz)?;

    Ok(())
}

/// abuild_tar_cut strips padding trailers from tarballs, a la Alpine Linux `abuild-tar --cut`.
fn abuild_tar_cut(control_tgz_bytes: &[u8], level: Compression) -> Result<Vec<u8>, std::io::Error> {
    let mut decoder = GzDecoder::new(control_tgz_bytes);
    let mut raw_tar = Vec::new();
    decoder.read_to_end(&mut raw_tar)?;

    let mut end = raw_tar.len();

    // If the stream ends with a partial block, step back to the last full block boundary.
    if end % TAR_BLOCK_SIZE != 0 {
        end -= end % TAR_BLOCK_SIZE;
    }

    // Remove trailing 512-byte blocks that consist solely of zero bytes.
    while end >= TAR_BLOCK_SIZE {
        let block = &raw_tar[end - TAR_BLOCK_SIZE..end];
        if block.iter().all(|&b| b == 0) {
            end -= TAR_BLOCK_SIZE;
        } else {
            break;
        }
    }

    let trimmed_tar = &raw_tar[..end];
    let mut encoder = GzEncoder::new(Vec::new(), level);
    encoder.write_all(trimmed_tar)?;
    encoder.finish()
}

impl Petal {
    /// emit_alpine generates apk (Alpine Linux family) v2 packages.
    ///
    /// Options:
    ///
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.petal.base_dir (optional)
    /// * pkg.petal.chipset (required, nonblank)
    /// * pkg.petal.commit (default `""`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.dependencies (whitespace separated, default `""`)
    /// * pkg.petal.epoch (default `""`)
    /// * pkg.petal.filename (optional)
    /// * pkg.petal.license (SPDX license expression, required, nonblank)
    /// * pkg.petal.maintainer (default `""`)
    /// * pkg.petal.name (required, nonblank)
    /// * pkg.petal.origin (default `""`)
    /// * pkg.petal.packager (default `""`)
    /// * pkg.petal.provides (default `""`)
    /// * pkg.petal.replaces (default `""`)
    /// * pkg.petal.rev (required, nonblank)
    /// * pkg.petal.summary (default `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.petal.version (required, nonblank)
    pub fn emit_alpine(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let now = time::SystemTime::now();
        let blank = String::new();
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let epoch = petal.get("epoch").unwrap_or(&blank);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let conflict: Vec<&str> = petal
            .get("conflict")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let copyright = petal.get("copyright").unwrap_or(&blank);
        let license = petal.get("license").unwrap_or(&blank);
        let commit = petal.get("commit").unwrap_or(&blank);
        let maintainer = petal.get("maintainer").unwrap_or(&blank);
        let origin = petal.get("origin").unwrap_or(&blank);
        let packager = petal.get("packager").unwrap_or(&blank);
        let provides: Vec<&str> = petal
            .get("provides")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let summary = petal.get("summary").unwrap_or(&blank);
        let replaces: Vec<&str> = petal
            .get("replaces")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let url = petal.get("url").unwrap_or(&blank);
        let dependencies: Vec<&str> = petal
            .get("dependencies")
            .unwrap_or(&blank)
            .split_whitespace()
            .filter(|e| !e.is_empty())
            .collect();
        let dest = pkg.dest.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.chipset blank/missing",
            )));
        }

        let alpine_chipset = format!("alpine/{chipset}");
        let base_dir = petal.get("base_dir").unwrap_or(&alpine_chipset);

        if license.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.license blank/missing",
            )));
        }

        if rev.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.rev blank/missing",
            )));
        }

        //
        // Generate AppDir
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let appdir_pth = t_pth.join("AppDir");
        fs::create_dir_all(&appdir_pth).with_path(&appdir_pth)?;

        //
        // Generate COPYING
        //

        if !copyright.is_empty() {
            let license_name = appdir_pth
                .join("usr")
                .join("share")
                .join("licenses")
                .join(name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("COPYING");
            let copying_string = format!("Copyright: {copyright}\n");
            fs::write(&license_file_pth, copying_string).with_path(license_file_pth)?;
        }

        let level = Compression::new(9);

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

        let size_b = recursive_file_size_bytes(&appdir_pth)?;

        //
        // Generate data.posix.tgz
        //

        let data_posix_tgz_pth = t_pth.join("data.posix.tgz");
        let data_posix_file =
            fs::File::create(&data_posix_tgz_pth).with_path(&data_posix_tgz_pth)?;
        let mut data_posix_archive = ArchiveWriter::with_filter(
            data_posix_file,
            FormatId::Tar,
            Some(FilterId::Gzip),
            Default::default(),
        )?;

        let attributes = Attributes {
            uid: None,
            gid: None,
            uname: None,
            gname: None,
            atime: None,
            mtime: None,
            nlink: None,
            trailing_dir_slash: Some(true),
            skip_explicit_dirs: None,
        };

        add_dir_with_root(&mut data_posix_archive, appdir_pth, "", &attributes)?;
        data_posix_archive.finish()?;

        //
        // Generate headerless PAX data.tgz
        //

        let data_headerless_pax_tgz_pth = t_pth.join("data.tgz");
        abuild_tar_hash(
            data_posix_tgz_pth,
            data_headerless_pax_tgz_pth.clone(),
            level,
        )?;

        //
        // Generate .PKGINFO
        //

        let chiri_version = env!("CARGO_PKG_VERSION");
        let mut pkginfo = format!("# Generated by chiri {chiri_version}\n");
        pkginfo.push_str(&format!("pkgname = {name}\n"));
        pkginfo.push_str("pkgver = ");

        if !epoch.is_empty() {
            pkginfo.push_str(&format!("{epoch}:"));
        }

        pkginfo.push_str(&format!("{version}-r{rev}\n"));

        if !summary.is_empty() {
            pkginfo.push_str(&format!("pkgdesc = {summary}\n"));
        }

        if !url.is_empty() {
            pkginfo.push_str(&format!("url = {url}\n"));
        }

        let now_epoch = now.duration_since(time::UNIX_EPOCH)?.as_secs();
        pkginfo.push_str(&format!("builddate = {now_epoch}\n"));

        if !packager.is_empty() {
            pkginfo.push_str(&format!("packager = {packager}\n"));
        }
        pkginfo.push_str(&format!("size = {size_b}\n"));
        pkginfo.push_str(&format!("arch = {chipset}\n"));

        if !origin.is_empty() {
            pkginfo.push_str(&format!("origin = {origin}\n"));
        }

        if !commit.is_empty() {
            pkginfo.push_str(&format!("commit = {commit}\n"));
        }

        if !maintainer.is_empty() {
            pkginfo.push_str(&format!("maintainer = {maintainer}\n"));
        }

        pkginfo.push_str(&format!("license = {license}\n"));

        for replacement in replaces {
            pkginfo.push_str(&format!("replaces = {replacement}\n"));
        }

        for c in conflict {
            pkginfo.push_str(&format!("conflict = {c}\n"));
        }

        for provision in provides {
            pkginfo.push_str(&format!("provides = {provision}\n"));
        }

        for dependency in dependencies {
            pkginfo.push_str(&format!("depend = {dependency}\n"));
        }

        let data_headerless_pax_tgz_bytes =
            fs::read(&data_headerless_pax_tgz_pth).with_path(&data_headerless_pax_tgz_pth)?;
        let datahash_bytes = sha2::Sha256::digest(&data_headerless_pax_tgz_bytes);
        let datahash_hex = hex::encode(datahash_bytes);
        pkginfo.push_str(&format!("datahash = {datahash_hex}\n"));
        let pkginfo_bytes = pkginfo.as_bytes();

        //
        // Generate control.tgz
        //

        let control_tgz_pth = t_pth.join("control.tgz");
        let control_file = fs::File::create(&control_tgz_pth).with_path(&control_tgz_pth)?;
        let mut control_archive = ArchiveWriter::with_filter(
            control_file,
            FormatId::Tar,
            Some(FilterId::Gzip),
            Default::default(),
        )?;
        let pkginfo_meta =
            EntryMetadata::builder(EntryKind::File, ArchivePath::from_utf8(".PKGINFO"))
                .mode(Some(0o644))
                .size(Some(pkginfo_bytes.len() as u64))
                .build();
        control_archive.start_entry(&pkginfo_meta)?;
        write_all_data(&mut control_archive, pkginfo_bytes)?;
        control_archive.end_entry()?;
        control_archive.finish()?;
        let mut control_tgz_bytes = fs::read(&control_tgz_pth).with_path(&control_tgz_pth)?;
        control_tgz_bytes = abuild_tar_cut(&control_tgz_bytes, level).with_path(control_tgz_pth)?;

        //
        // Generate APK
        //

        let basename = format!("{name}-{version}-r{rev}.apk");
        let filename = petal.get("filename").unwrap_or(&basename);
        let apk_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&apk_artifacts_root).with_path(&apk_artifacts_root)?;
        let apk_artifact_pth = apk_artifacts_root.join(filename);
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&apk_artifact_pth)
            .with_path(&apk_artifact_pth)?;
        f.write_all(&control_tgz_bytes)
            .with_path(&apk_artifact_pth)?;
        f.write_all(&data_headerless_pax_tgz_bytes)
            .with_path(&apk_artifact_pth)?;
        f.flush().with_path(apk_artifact_pth)?;

        Ok(())
    }
}
