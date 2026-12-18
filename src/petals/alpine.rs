use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::metadata::{ArchivePath, EntryMetadata};
use libarchive_oxide_core::{EntryKind, FilterId, FormatId};
use serde::{self, Deserialize, Serialize};
use sha1::Digest;
use tar::{Archive, Builder, EntryType, Header};
use tempfile;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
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

/// Alpine generates apk (Alpine Linux family) v2 packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Alpine {
    base_dir: path::PathBuf,
    chipset: String,
    commit: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    dest: BTreeMap<String, String>,
    epoch: String,
    filename: String,
    license: String,
    maintainer: String,
    name: String,
    origin: String,
    packager: String,
    provides: Vec<String>,
    replaces: Vec<String>,
    rev: String,
    summary: String,
    ts: Option<time::SystemTime>,
    url: String,
    version: String,
}

impl Petal for Alpine {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.conflicts (default `[]`)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.commit (default `""`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.epoch (default `""`)
    /// * pkg.petal.license (SPDX license expression, required, nonblank)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, default `""`)
    /// * pkg.petal.opsys (default `"alpine"`)
    /// * pkg.petal.origin (default `""`)
    /// * pkg.petal.packager (default `""`)
    /// * pkg.petal.summary (default `""`)
    /// * pkg.petal.url (default `""`)
    /// * pkg.provides (default `[]`)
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

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "chipset blank/missing",
            )));
        }

        self.chipset = chipset;

        let license = petal.get("license").cloned().unwrap_or_default();

        if license.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.license blank/missing",
            )));
        }

        self.license = license.to_string();
        let opsys = petal
            .get("opsys")
            .cloned()
            .unwrap_or(String::from("alpine"));
        let opsys_chipset = format!("{}/{}", opsys, self.chipset);
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(opsys_chipset));
        self.conflicts = pkg.conflicts.clone().unwrap_or_default();
        self.commit = petal.get("commit").cloned().unwrap_or_default().to_string();
        self.copyright = petal
            .get("copyright")
            .cloned()
            .unwrap_or_default()
            .to_string();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.epoch = petal.get("epoch").cloned().unwrap_or_default().to_string();
        self.filename = pkg
            .filename
            .clone()
            .unwrap_or(format!("{}-{}-r{}.apk", self.name, self.version, self.rev));
        self.maintainer = petal
            .get("maintainer")
            .cloned()
            .unwrap_or_default()
            .to_string();
        self.origin = petal.get("origin").cloned().unwrap_or_default().to_string();
        self.packager = petal
            .get("packager")
            .cloned()
            .unwrap_or_default()
            .to_string();
        self.provides = pkg.provides.clone().unwrap_or_default();
        self.replaces = pkg.replaces.clone().unwrap_or_default();
        self.summary = petal
            .get("summary")
            .cloned()
            .unwrap_or_default()
            .to_string();
        self.ts = chiri.now;
        self.url = petal.get("url").cloned().unwrap_or_default().to_string();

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
        let name = self.name.clone();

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

        if !self.copyright.is_empty() {
            let license_name = appdir_pth
                .join("usr")
                .join("share")
                .join("licenses")
                .join(&name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("COPYING");
            let copying_string = format!("Copyright: {}\n", self.copyright);
            fs::write(&license_file_pth, copying_string).with_path(license_file_pth)?;
        }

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
            trailing_dir_slash: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut data_posix_archive, appdir_pth, "", &attributes)?;
        data_posix_archive.finish()?;

        //
        // Generate headerless PAX data.tgz
        //

        let level = Compression::new(9);
        let data_headerless_pax_tgz_pth = t_pth.join("data.tgz");
        abuild_tar_hash(
            data_posix_tgz_pth,
            data_headerless_pax_tgz_pth.clone(),
            level,
        )?;

        //
        // Generate .PKGINFO
        //

        let mut pkginfo = format!("# Generated by chiri {}\n", env!("CARGO_PKG_VERSION"));
        pkginfo.push_str(&format!("pkgname = {}\n", name));
        pkginfo.push_str("pkgver = ");

        if !self.epoch.is_empty() {
            pkginfo.push_str(&format!("{}:", self.epoch));
        }

        pkginfo.push_str(&format!("{}-r{}\n", self.version, self.rev));

        if !self.summary.is_empty() {
            pkginfo.push_str(&format!("pkgdesc = {}\n", self.summary));
        }

        if !self.url.is_empty() {
            pkginfo.push_str(&format!("url = {}\n", self.url));
        }

        pkginfo.push_str(&format!(
            "builddate = {}\n",
            self.ts.unwrap().duration_since(time::UNIX_EPOCH)?.as_secs()
        ));

        if !self.packager.is_empty() {
            pkginfo.push_str(&format!("packager = {}\n", self.packager));
        }
        pkginfo.push_str(&format!("size = {size_b}\n"));
        pkginfo.push_str(&format!("arch = {}\n", self.chipset));

        if !self.origin.is_empty() {
            pkginfo.push_str(&format!("origin = {}\n", self.origin));
        }

        if !self.commit.is_empty() {
            pkginfo.push_str(&format!("commit = {}\n", self.commit));
        }

        if !self.maintainer.is_empty() {
            pkginfo.push_str(&format!("maintainer = {}\n", self.maintainer));
        }

        pkginfo.push_str(&format!("license = {}\n", self.license));

        for replacement in self.replaces.clone() {
            pkginfo.push_str(&format!("replaces = {replacement}\n"));
        }

        for conflict in self.conflicts.clone() {
            pkginfo.push_str(&format!("conflict = {conflict}\n"));
        }

        for provision in self.provides.clone() {
            pkginfo.push_str(&format!("provides = {provision}\n"));
        }

        for dependency in self.dependencies.clone() {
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

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&artifact_pth)
            .with_path(&artifact_pth)?;
        f.write_all(&control_tgz_bytes).with_path(&artifact_pth)?;
        f.write_all(&data_headerless_pax_tgz_bytes)
            .with_path(&artifact_pth)?;
        f.flush().with_path(artifact_pth)?;

        Ok(())
    }
}
