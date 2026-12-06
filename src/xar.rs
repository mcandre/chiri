/// Gemini
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

const XAR_MAGIC: u32 = 0x78617221; // "xar!"
const XAR_HEADER_SIZE: u16 = 28;
const XAR_VERSION: u16 = 1;
const XAR_CKSUM_SHA1: u32 = 1;
const SHA1_DIGEST_LEN: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryType {
    File,
    Directory,
    Symlink,
    Other(String),
}

impl EntryType {
    pub fn as_xar_str(&self) -> &str {
        match self {
            EntryType::File => "file",
            EntryType::Directory => "directory",
            EntryType::Symlink => "symlink",
            EntryType::Other(s) => s.as_str(),
        }
    }

    pub fn from_xar_str(s: &str) -> Self {
        match s {
            "file" => EntryType::File,
            "directory" => EntryType::Directory,
            "symlink" => EntryType::Symlink,
            other => EntryType::Other(other.to_string()),
        }
    }
}

/// Overridable metadata for an archive entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMetadata {
    pub entry_type: EntryType,
    /// Unix permission/mode bits stored as octal in XAR (e.g., `0o644` -> `"0644"`).
    pub mode: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    pub user: Option<String>,
    pub group: Option<String>,
    /// Modification time (e.g., ISO-8601 / RFC-3339 string such as `"2026-01-01T00:00:00Z"`).
    pub mtime: Option<String>,
    /// Whether to compress this entry's data in the heap. Defaults to `false`.
    pub compress: bool,
    /// Optional extra raw XML elements injected inside `<file>...</file>`.
    pub extra_xml: Vec<String>,
}

impl Default for FileMetadata {
    fn default() -> Self {
        Self {
            entry_type: EntryType::File,
            mode: Some(0o644),
            uid: Some(0),
            gid: Some(0),
            user: None,
            group: None,
            mtime: None,
            compress: false,
            extra_xml: Vec::new(),
        }
    }
}

impl FileMetadata {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_mode(mut self, mode: u32) -> Self {
        self.mode = Some(mode);
        self
    }

    pub fn with_owner(mut self, uid: u32, gid: u32) -> Self {
        self.uid = Some(uid);
        self.gid = Some(gid);
        self
    }

    pub fn with_names(mut self, user: impl Into<String>, group: impl Into<String>) -> Self {
        self.user = Some(user.into());
        self.group = Some(group.into());
        self
    }

    pub fn with_mtime(mut self, mtime: impl Into<String>) -> Self {
        self.mtime = Some(mtime.into());
        self
    }

    pub fn with_type(mut self, entry_type: EntryType) -> Self {
        self.entry_type = entry_type;
        self
    }

    pub fn with_compression(mut self, compress: bool) -> Self {
        self.compress = compress;
        self
    }

    pub fn with_extra_xml(mut self, xml_snippet: impl Into<String>) -> Self {
        self.extra_xml.push(xml_snippet.into());
        self
    }
}

#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    pub name: String,
    pub metadata: FileMetadata,
    pub data: Vec<u8>,
}

impl ArchiveEntry {
    pub fn new(name: impl Into<String>, data: impl Into<Vec<u8>>) -> Self {
        Self {
            name: name.into(),
            metadata: FileMetadata::default(),
            data: data.into(),
        }
    }

    pub fn with_metadata(mut self, metadata: FileMetadata) -> Self {
        self.metadata = metadata;
        self
    }

    /// Override metadata fields in place (only `Some` fields on `patch` overwrite existing values).
    pub fn override_metadata(&mut self, patch: &MetadataOverride) {
        if let Some(ref t) = patch.entry_type {
            self.metadata.entry_type = t.clone();
        }
        if let Some(m) = patch.mode {
            self.metadata.mode = Some(m);
        }
        if let Some(u) = patch.uid {
            self.metadata.uid = Some(u);
        }
        if let Some(g) = patch.gid {
            self.metadata.gid = Some(g);
        }
        if let Some(ref user) = patch.user {
            self.metadata.user = Some(user.clone());
        }
        if let Some(ref group) = patch.group {
            self.metadata.group = Some(group.clone());
        }
        if let Some(ref mtime) = patch.mtime {
            self.metadata.mtime = Some(mtime.clone());
        }
        if let Some(compress) = patch.compress {
            self.metadata.compress = compress;
        }
        if !patch.extra_xml.is_empty() {
            self.metadata
                .extra_xml
                .extend(patch.extra_xml.iter().cloned());
        }
    }
}

/// Partial metadata patch for overriding fields on an entry or across matching entries.
#[derive(Debug, Clone, Default)]
pub struct MetadataOverride {
    pub entry_type: Option<EntryType>,
    pub mode: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    pub user: Option<String>,
    pub group: Option<String>,
    pub mtime: Option<String>,
    pub compress: Option<bool>,
    pub extra_xml: Vec<String>,
}

impl MetadataOverride {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mode(mut self, mode: u32) -> Self {
        self.mode = Some(mode);
        self
    }

    pub fn uid(mut self, uid: u32) -> Self {
        self.uid = Some(uid);
        self
    }

    pub fn gid(mut self, gid: u32) -> Self {
        self.gid = Some(gid);
        self
    }

    pub fn user(mut self, user: impl Into<String>) -> Self {
        self.user = Some(user.into());
        self
    }

    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn mtime(mut self, mtime: impl Into<String>) -> Self {
        self.mtime = Some(mtime.into());
        self
    }

    pub fn entry_type(mut self, entry_type: EntryType) -> Self {
        self.entry_type = Some(entry_type);
        self
    }

    pub fn compress(mut self, compress: bool) -> Self {
        self.compress = Some(compress);
        self
    }
}

/// Builder / writer for creating XAR archives.
#[derive(Debug, Default)]
pub struct XarWriter {
    entries: Vec<ArchiveEntry>,
    overrides_by_name: BTreeMap<String, MetadataOverride>,
}

impl XarWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_entry(&mut self, entry: ArchiveEntry) -> &mut Self {
        self.entries.push(entry);
        self
    }

    pub fn add_file(&mut self, name: impl Into<String>, data: impl Into<Vec<u8>>) -> &mut Self {
        self.entries.push(ArchiveEntry::new(name, data));
        self
    }

    /// Register a metadata override for a given entry name (applied during `write`).
    pub fn set_metadata_override(
        &mut self,
        name: impl Into<String>,
        override_meta: MetadataOverride,
    ) -> &mut Self {
        self.overrides_by_name.insert(name.into(), override_meta);
        self
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> io::Result<()> {
        // Reserve bytes 0..SHA1_DIGEST_LEN in the heap for the SHA-1 digest of the compressed TOC.
        let mut heap = vec![0u8; SHA1_DIGEST_LEN];
        let mut toc_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xar>\n<toc>\n  <checksum style=\"sha1\">\n    <size>20</size>\n    <offset>0</offset>\n  </checksum>\n",
        );

        for (idx, raw_entry) in self.entries.iter().enumerate() {
            let mut entry = raw_entry.clone();
            if let Some(patch) = self.overrides_by_name.get(&entry.name) {
                entry.override_metadata(patch);
            }

            let id = idx + 1;
            let uncompressed_size = entry.data.len() as u64;
            let has_data = entry.metadata.entry_type == EntryType::File && !entry.data.is_empty();

            let (heap_offset, stored_len, encoding_style, archived_sha1, extracted_sha1) =
                if has_data {
                    let offset = heap.len() as u64;
                    let ext_digest = sha1_hex(&entry.data);
                    if entry.metadata.compress {
                        let compressed = zlib_encode_stored(&entry.data);
                        let len = compressed.len() as u64;
                        let arc_digest = sha1_hex(&compressed);
                        heap.extend_from_slice(&compressed);
                        (
                            Some(offset),
                            Some(len),
                            Some("application/x-gzip"),
                            Some(arc_digest),
                            Some(ext_digest),
                        )
                    } else {
                        let len = entry.data.len() as u64;
                        heap.extend_from_slice(&entry.data);
                        (
                            Some(offset),
                            Some(len),
                            Some("application/octet-stream"),
                            Some(ext_digest.clone()),
                            Some(ext_digest),
                        )
                    }
                } else {
                    (None, None, None, None, None)
                };

            let _ = writeln!(toc_xml, "  <file id=\"{id}\">");
            let _ = writeln!(toc_xml, "    <name>{}</name>", xml_escape(&entry.name));
            let _ = writeln!(
                toc_xml,
                "    <type>{}</type>",
                xml_escape(entry.metadata.entry_type.as_xar_str())
            );
            if let Some(mode) = entry.metadata.mode {
                let _ = writeln!(toc_xml, "    <mode>{:04o}</mode>", mode & 0o7777);
            }
            if let Some(uid) = entry.metadata.uid {
                let _ = writeln!(toc_xml, "    <uid>{uid}</uid>");
            }
            if let Some(gid) = entry.metadata.gid {
                let _ = writeln!(toc_xml, "    <gid>{gid}</gid>");
            }
            if let Some(ref user) = entry.metadata.user {
                let _ = writeln!(toc_xml, "    <user>{}</user>", xml_escape(user));
            }
            if let Some(ref group) = entry.metadata.group {
                let _ = writeln!(toc_xml, "    <group>{}</group>", xml_escape(group));
            }
            if let Some(ref mtime) = entry.metadata.mtime {
                let _ = writeln!(toc_xml, "    <mtime>{}</mtime>", xml_escape(mtime));
            }
            for extra in &entry.metadata.extra_xml {
                let _ = writeln!(toc_xml, "    {extra}");
            }
            if let (Some(off), Some(len), Some(enc), Some(arc_hex), Some(ext_hex)) = (
                heap_offset,
                stored_len,
                encoding_style,
                archived_sha1,
                extracted_sha1,
            ) {
                let _ = writeln!(toc_xml, "    <data>");
                let _ = writeln!(toc_xml, "      <offset>{off}</offset>");
                let _ = writeln!(toc_xml, "      <length>{len}</length>");
                let _ = writeln!(toc_xml, "      <size>{uncompressed_size}</size>");
                let _ = writeln!(
                    toc_xml,
                    "      <archived-checksum style=\"sha1\">{arc_hex}</archived-checksum>"
                );
                let _ = writeln!(
                    toc_xml,
                    "      <extracted-checksum style=\"sha1\">{ext_hex}</extracted-checksum>"
                );
                let _ = writeln!(toc_xml, "      <encoding style=\"{enc}\"/>");
                let _ = writeln!(toc_xml, "    </data>");
            }
            let _ = writeln!(toc_xml, "  </file>");
        }

        toc_xml.push_str("</toc>\n</xar>\n");

        let toc_uncompressed = toc_xml.as_bytes();
        let toc_compressed = zlib_encode_stored(toc_uncompressed);
        let toc_digest = sha1_bytes(&toc_compressed);
        heap[0..SHA1_DIGEST_LEN].copy_from_slice(&toc_digest);

        let mut header = [0u8; XAR_HEADER_SIZE as usize];
        header[0..4].copy_from_slice(&XAR_MAGIC.to_be_bytes());
        header[4..6].copy_from_slice(&XAR_HEADER_SIZE.to_be_bytes());
        header[6..8].copy_from_slice(&XAR_VERSION.to_be_bytes());
        header[8..16].copy_from_slice(&(toc_compressed.len() as u64).to_be_bytes());
        header[16..24].copy_from_slice(&(toc_uncompressed.len() as u64).to_be_bytes());
        header[24..28].copy_from_slice(&XAR_CKSUM_SHA1.to_be_bytes());

        writer.write_all(&header)?;
        writer.write_all(&toc_compressed)?;
        writer.write_all(&heap)?;
        Ok(())
    }

    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        self.write_to(&mut buf)?;
        Ok(buf)
    }
}

fn sha1_bytes(msg: &[u8]) -> [u8; SHA1_DIGEST_LEN] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xefcdab89;
    let mut h2: u32 = 0x98badcfe;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xc3d2e1f0;

    let bit_len = (msg.len() as u64) * 8;
    let mut padded = Vec::with_capacity(msg.len() + 72);
    padded.extend_from_slice(msg);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..(i + 1) * 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdcu32),
                _ => (b ^ c ^ d, 0xca62c1d6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; SHA1_DIGEST_LEN];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn sha1_hex(msg: &[u8]) -> String {
    let digest = sha1_bytes(msg);
    let mut s = String::with_capacity(SHA1_DIGEST_LEN * 2);
    for b in digest {
        let _ = write!(s, "{b:02x}");
    }
    s
}

#[derive(Debug, Clone)]
pub struct TocEntry {
    pub name: String,
    pub metadata: FileMetadata,
    pub heap_offset: Option<u64>,
    pub heap_length: Option<u64>,
    pub uncompressed_size: Option<u64>,
    pub encoding: Option<String>,
}

/// Seekable reader for XAR archives.
pub struct XarReader<R: Read + Seek> {
    inner: R,
    heap_start: u64,
    entries: Vec<TocEntry>,
}

impl<R: Read + Seek> XarReader<R> {
    pub fn new(mut inner: R) -> io::Result<Self> {
        inner.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; XAR_HEADER_SIZE as usize];
        inner.read_exact(&mut header)?;

        let magic = u32::from_be_bytes(header[0..4].try_into().unwrap());
        if magic != XAR_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid XAR magic header",
            ));
        }

        let header_size = u16::from_be_bytes(header[4..6].try_into().unwrap()) as u64;
        if header_size < XAR_HEADER_SIZE as u64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid XAR header size",
            ));
        }

        let toc_comp_len = u64::from_be_bytes(header[8..16].try_into().unwrap());
        let _toc_uncomp_len = u64::from_be_bytes(header[16..24].try_into().unwrap());

        inner.seek(SeekFrom::Start(header_size))?;
        let mut toc_comp = vec![0u8; toc_comp_len as usize];
        inner.read_exact(&mut toc_comp)?;

        let heap_start = header_size + toc_comp_len;
        let toc_xml_bytes = zlib_decode(&toc_comp)?;
        let toc_xml = String::from_utf8(toc_xml_bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let entries = parse_toc_entries(&toc_xml)?;
        Ok(Self {
            inner,
            heap_start,
            entries,
        })
    }

    pub fn entries(&self) -> &[TocEntry] {
        &self.entries
    }

    pub fn read_entry_data(&mut self, index: usize) -> io::Result<Vec<u8>> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "entry index out of bounds"))?
            .clone();

        let (Some(off), Some(len)) = (entry.heap_offset, entry.heap_length) else {
            return Ok(Vec::new());
        };

        self.inner.seek(SeekFrom::Start(self.heap_start + off))?;
        let mut raw = vec![0u8; len as usize];
        self.inner.read_exact(&mut raw)?;

        if entry.metadata.compress {
            zlib_decode(&raw)
        } else {
            Ok(raw)
        }
    }
}

impl XarReader<Cursor<Vec<u8>>> {
    pub fn from_bytes(bytes: Vec<u8>) -> io::Result<Self> {
        Self::new(Cursor::new(bytes))
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn extract_tag_text<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start_pos = xml.find(&open)?;
    let after_open = &xml[start_pos + open.len()..];
    let gt_pos = after_open.find('>')?;
    let content_start = start_pos + open.len() + gt_pos + 1;
    let end_pos = xml[content_start..].find(&close)?;
    Some(&xml[content_start..content_start + end_pos])
}

fn extract_attr<'a>(tag_fragment: &'a str, attr: &str) -> Option<&'a str> {
    let needle = format!("{attr}=\"");
    let start = tag_fragment.find(&needle)? + needle.len();
    let end = tag_fragment[start..].find('"')?;
    Some(&tag_fragment[start..start + end])
}

fn parse_toc_entries(toc_xml: &str) -> io::Result<Vec<TocEntry>> {
    let mut entries = Vec::new();
    let mut cursor = 0;

    while let Some(rel_start) = toc_xml[cursor..].find("<file") {
        let abs_start = cursor + rel_start;
        let Some(rel_end) = toc_xml[abs_start..].find("</file>") else {
            break;
        };
        let abs_end = abs_start + rel_end + "</file>".len();
        let block = &toc_xml[abs_start..abs_end];
        cursor = abs_end;

        let name = extract_tag_text(block, "name")
            .map(xml_unescape)
            .unwrap_or_default();
        let entry_type = extract_tag_text(block, "type")
            .map(EntryType::from_xar_str)
            .unwrap_or(EntryType::File);
        let mode =
            extract_tag_text(block, "mode").and_then(|s| u32::from_str_radix(s.trim(), 8).ok());
        let uid = extract_tag_text(block, "uid").and_then(|s| s.trim().parse().ok());
        let gid = extract_tag_text(block, "gid").and_then(|s| s.trim().parse().ok());
        let user = extract_tag_text(block, "user").map(xml_unescape);
        let group = extract_tag_text(block, "group").map(xml_unescape);
        let mtime = extract_tag_text(block, "mtime").map(xml_unescape);

        let (heap_offset, heap_length, uncompressed_size, encoding, compress) =
            if let Some(data_block) = extract_tag_text(block, "data") {
                let off = extract_tag_text(data_block, "offset")
                    .and_then(|s| s.trim().parse::<u64>().ok());
                let len = extract_tag_text(data_block, "length")
                    .and_then(|s| s.trim().parse::<u64>().ok());
                let sz =
                    extract_tag_text(data_block, "size").and_then(|s| s.trim().parse::<u64>().ok());
                let enc = data_block
                    .find("<encoding")
                    .and_then(|p| extract_attr(&data_block[p..], "style"))
                    .map(str::to_string);
                let is_comp = matches!(enc.as_deref(), Some("application/x-gzip") | Some("zlib"));
                (off, len, sz, enc, is_comp)
            } else {
                (None, None, None, None, false)
            };

        entries.push(TocEntry {
            name,
            metadata: FileMetadata {
                entry_type,
                mode,
                uid,
                gid,
                user,
                group,
                mtime,
                compress,
                extra_xml: Vec::new(),
            },
            heap_offset,
            heap_length,
            uncompressed_size,
            encoding,
        });
    }

    Ok(entries)
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

/// Wraps `data` in an RFC 1950 zlib container using uncompressed DEFLATE blocks (`BTYPE = 00`).
pub fn zlib_encode_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    out.push(0x78);
    out.push(0x01);

    let mut pos = 0;
    loop {
        let chunk_len = (data.len() - pos).min(u16::MAX as usize);
        let is_final = pos + chunk_len == data.len();
        out.push(if is_final { 0x01 } else { 0x00 });
        let len_u16 = chunk_len as u16;
        let nlen_u16 = !len_u16;
        out.extend_from_slice(&len_u16.to_le_bytes());
        out.extend_from_slice(&nlen_u16.to_le_bytes());
        out.extend_from_slice(&data[pos..pos + chunk_len]);
        pos += chunk_len;
        if is_final {
            break;
        }
    }

    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Minimal pure-Rust DEFLATE + zlib decoder supporting stored (0), fixed Huffman (1), and dynamic Huffman (2) blocks.
pub fn zlib_decode(input: &[u8]) -> io::Result<Vec<u8>> {
    if input.len() < 6 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "zlib stream too short",
        ));
    }
    let cmf = input[0];
    let flg = input[1];
    if (cmf & 0x0f) != 8 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported zlib compression method",
        ));
    }
    if ((u16::from(cmf) * 256 + u16::from(flg)) % 31) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid zlib header checksum",
        ));
    }
    if (flg & 0x20) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "preset dictionary not supported",
        ));
    }

    let deflate_bytes = &input[2..input.len() - 4];
    let expected_adler = u32::from_be_bytes(input[input.len() - 4..].try_into().unwrap());

    let out = inflate_deflate(deflate_bytes)?;
    let actual_adler = adler32(&out);
    if actual_adler != expected_adler {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "zlib adler32 checksum mismatch",
        ));
    }
    Ok(out)
}

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn ensure_bits(&mut self, n: u8) -> io::Result<()> {
        while self.bit_cnt < n {
            if self.byte_pos >= self.data.len() {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "unexpected end of deflate stream",
                ));
            }
            self.bit_buf |= (self.data[self.byte_pos] as u32) << self.bit_cnt;
            self.byte_pos += 1;
            self.bit_cnt += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, n: u8) -> io::Result<u32> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure_bits(n)?;
        let mask = (1u32 << n) - 1;
        let val = self.bit_buf & mask;
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Ok(val)
    }

    fn align_to_byte(&mut self) {
        let drop = self.bit_cnt % 8;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
    }

    fn read_u16_le(&mut self) -> io::Result<u16> {
        self.align_to_byte();
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok((hi << 8) | lo)
    }

    fn read_exact_bytes(&mut self, len: usize) -> io::Result<Vec<u8>> {
        self.align_to_byte();
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(self.read_bits(8)? as u8);
        }
        Ok(out)
    }
}

struct HuffmanTree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffmanTree {
    fn from_lengths(lengths: &[u8]) -> io::Result<Self> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if len > 15 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid huffman code length",
                ));
            }
            if len > 0 {
                counts[len as usize] += 1;
            }
        }

        let mut offsets = [0usize; 16];
        let mut code = 0usize;
        for bits in 1..=15 {
            code = (code + counts[bits - 1] as usize) << 1;
            offsets[bits] = code;
        }

        let mut next_code = [0usize; 16];
        next_code[1..=15].copy_from_slice(&offsets[1..=15]);
        let mut code_to_sym: Vec<(usize, u8, u16)> = Vec::new();
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let c = next_code[len as usize];
                next_code[len as usize] += 1;
                code_to_sym.push((c, len, sym as u16));
            }
        }
        code_to_sym.sort_by_key(|item| (item.1, item.0));
        let symbols: Vec<u16> = code_to_sym.into_iter().map(|(_, _, sym)| sym).collect();

        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> io::Result<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;

        for len in 1..=15 {
            let bit = br.read_bits(1)? as i32;
            code = (code << 1) | bit;
            let count = self.counts[len] as i32;
            if code - count < first {
                let idx = (index + (code - first)) as usize;
                return self.symbols.get(idx).copied().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid huffman symbol")
                });
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }

        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "huffman code not found",
        ))
    }
}

fn fixed_huffman_trees() -> io::Result<(HuffmanTree, HuffmanTree)> {
    let mut lit_len = [0u8; 288];
    for item in &mut lit_len[0..=143] {
        *item = 8;
    }
    for item in &mut lit_len[144..=255] {
        *item = 9;
    }
    for item in &mut lit_len[256..=279] {
        *item = 7;
    }
    for item in &mut lit_len[280..=287] {
        *item = 8;
    }
    let dist_len = [5u8; 32];
    Ok((
        HuffmanTree::from_lengths(&lit_len)?,
        HuffmanTree::from_lengths(&dist_len)?,
    ))
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn inflate_deflate(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut br = BitReader::new(data);
    let mut out = Vec::new();

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;

        match btype {
            0 => {
                let len = br.read_u16_le()? as usize;
                let nlen = br.read_u16_le()?;
                if (len as u16) != !nlen {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid stored block length",
                    ));
                }
                let block = br.read_exact_bytes(len)?;
                out.extend_from_slice(&block);
            }
            1 | 2 => {
                let (lit_tree, dist_tree) = if btype == 1 {
                    fixed_huffman_trees()?
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;

                    let mut cl_lens = [0u8; 19];
                    for &idx in CL_ORDER.iter().take(hclen) {
                        cl_lens[idx] = br.read_bits(3)? as u8;
                    }
                    let cl_tree = HuffmanTree::from_lengths(&cl_lens)?;

                    let mut lengths = Vec::with_capacity(hlit + hdist);
                    while lengths.len() < hlit + hdist {
                        let sym = cl_tree.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths.last().ok_or_else(|| {
                                    io::Error::new(
                                        io::ErrorKind::InvalidData,
                                        "repeat without prior",
                                    )
                                })?;
                                let rep = br.read_bits(2)? as usize + 3;
                                lengths.extend(std::iter::repeat_n(prev, rep));
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                lengths.extend(std::iter::repeat_n(0u8, rep));
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                lengths.extend(std::iter::repeat_n(0u8, rep));
                            }
                            _ => {
                                return Err(io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    "invalid code length symbol",
                                ));
                            }
                        }
                    }

                    (
                        HuffmanTree::from_lengths(&lengths[..hlit])?,
                        HuffmanTree::from_lengths(&lengths[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_tree.decode(&mut br)?;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let l_idx = (sym - 257) as usize;
                        if l_idx >= LEN_BASE.len() {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "invalid length code",
                            ));
                        }
                        let extra_l = br.read_bits(LEN_EXTRA[l_idx])? as usize;
                        let length = LEN_BASE[l_idx] as usize + extra_l;

                        let d_sym = dist_tree.decode(&mut br)? as usize;
                        if d_sym >= DIST_BASE.len() {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "invalid distance code",
                            ));
                        }
                        let extra_d = br.read_bits(DIST_EXTRA[d_sym])? as usize;
                        let distance = DIST_BASE[d_sym] as usize + extra_d;

                        if distance == 0 || distance > out.len() {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "invalid back-reference distance",
                            ));
                        }
                        for _ in 0..length {
                            let b = out[out.len() - distance];
                            out.push(b);
                        }
                    }
                }
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "reserved deflate block type",
                ));
            }
        }

        if bfinal != 0 {
            break;
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_default_uncompressed_and_metadata_override() {
        let mut writer = XarWriter::new();
        writer.add_file("hello.txt", b"hello world\n".to_vec());
        writer.add_entry(
            ArchiveEntry::new("script.sh", b"#!/bin/sh\necho hi\n".to_vec()).with_metadata(
                FileMetadata::new()
                    .with_mode(0o644)
                    .with_owner(1000, 1000)
                    .with_names("alice", "staff")
                    .with_mtime("2025-01-01T00:00:00Z"),
            ),
        );

        writer.set_metadata_override(
            "hello.txt",
            MetadataOverride::new()
                .mode(0o600)
                .user("root")
                .group("wheel")
                .mtime("2026-12-06T00:00:00Z"),
        );
        writer.set_metadata_override(
            "script.sh",
            MetadataOverride::new().mode(0o755).uid(0).gid(0),
        );

        let archive_bytes = writer.to_bytes().unwrap();
        assert_eq!(&archive_bytes[0..4], b"xar!");
        assert_eq!(
            u32::from_be_bytes(archive_bytes[24..28].try_into().unwrap()),
            XAR_CKSUM_SHA1
        );

        let mut reader = XarReader::from_bytes(archive_bytes).unwrap();
        assert_eq!(reader.entries().len(), 2);

        let e0 = &reader.entries()[0];
        assert_eq!(e0.name, "hello.txt");
        assert_eq!(e0.metadata.mode, Some(0o600));
        assert_eq!(e0.metadata.user.as_deref(), Some("root"));
        assert_eq!(e0.metadata.group.as_deref(), Some("wheel"));
        assert_eq!(e0.metadata.mtime.as_deref(), Some("2026-12-06T00:00:00Z"));
        assert!(!e0.metadata.compress);
        assert_eq!(e0.heap_offset, Some(20));
        assert_eq!(e0.heap_length, Some(12));
        assert_eq!(reader.read_entry_data(0).unwrap(), b"hello world\n");

        let e1 = &reader.entries()[1];
        assert_eq!(e1.name, "script.sh");
        assert_eq!(e1.metadata.mode, Some(0o755));
        assert_eq!(e1.metadata.uid, Some(0));
        assert_eq!(e1.metadata.gid, Some(0));
        assert_eq!(e1.metadata.user.as_deref(), Some("alice"));
        assert_eq!(reader.read_entry_data(1).unwrap(), b"#!/bin/sh\necho hi\n");
    }
}
