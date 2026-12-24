use libarchive_oxide::stream::ArchiveWriter;
use libarchive_oxide_core::{FilterId, FormatId};
use md5::Digest;
use serde::{self, Deserialize, Serialize};
use tempfile;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path;
use std::time;

use crate::{
    Attributes, Chiri, Petal, Pkg, add_dir_with_root,
    error::{ChiriError, ResultExt},
    recursive_file_size_bytes,
};

/// Pet generates Puppy Linux family packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Pet {
    base_dir: path::PathBuf,
    categories: Vec<String>,
    chipset: String,
    compressor: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    dest: BTreeMap<String, String>,
    filename: String,
    license: String,
    name: String,
    opsys: String,
    os_version: String,
    path: String,
    repo: String,
    rev: String,
    stem: String,
    summary: String,
    ts: Option<time::SystemTime>,
    version: String,
}

impl Petal for Pet {
    /// Options:
    ///
    /// * pkg.base_dir (optional)
    /// * pkg.categories (default `[]`) <https://github.com/puppylinux-woof-CE/woof-CE/blob/testing/woof-code/rootfs-skeleton/usr/bin/dir2pet>
    /// * pkg.chipset (default `""`)
    /// * pkg.conflicts (default `[]`)
    /// * pkg.dependencies (default `[]`) <https://bkhome.org/archive/puppylinux/woof/pkg-db-format.htm>
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.compressor (default `"xz"`)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.license (default `""`)
    /// * pkg.petal.opsys (default `"puppy"`)
    /// * pkg.petal.os_version (default `""`)
    /// * pkg.petal.path (default `""`)
    /// * pkg.petal.repo (default `""`)
    /// * pkg.repo (optional)
    /// * pkg.rev (default `""`)
    /// * pkg.summary (default `""`)
    /// * pkg.version (required, nonblank)
    fn build(&mut self, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = pkg.name.clone().unwrap_or_default();

        if name.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "name blank/missing",
            )));
        }

        if name.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "name: invalid content: pipe (|)",
            )));
        }

        self.name = name;

        let version = pkg.version.clone().unwrap_or_default();

        if version.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "version blank/missing",
            )));
        }

        if version.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "version: invalid content: pipe (|)",
            )));
        }

        self.version = version;

        let rev = pkg.rev.clone().unwrap_or_default();

        if rev.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "rev: invalid content: pipe (|)",
            )));
        }

        self.rev = rev;

        let compressor = petal
            .get("compressor")
            .cloned()
            .unwrap_or(String::from("xz"));

        if compressor.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.compressor blank",
            )));
        }

        self.compressor = compressor;

        let categories = pkg.categories.clone().unwrap_or_default();

        if categories.iter().any(|e| e.contains('|')) {
            return Err(ChiriError::ValidationError(String::from(
                "categories: invalid content: pipe (|)",
            )));
        }

        self.categories = categories;

        let chipset = pkg.chipset.clone().unwrap_or_default();

        if chipset.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "chipset: invalid content: pipe (|)",
            )));
        }

        self.chipset = chipset;

        let conflicts = pkg.conflicts.clone().unwrap_or_default();

        if conflicts.iter().any(|e| e.contains('|')) {
            return Err(ChiriError::ValidationError(String::from(
                "conflicts: invalid content: pipe (|)",
            )));
        }

        self.conflicts = conflicts;

        let dependencies = pkg.dependencies.clone().unwrap_or_default();

        if dependencies.iter().any(|e| e.contains('|')) {
            return Err(ChiriError::ValidationError(String::from(
                "dependencies: invalid content: pipe (|)",
            )));
        }

        self.dependencies = dependencies;

        let opsys = petal.get("opsys").cloned().unwrap_or(String::from("puppy"));

        if opsys.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "petal.opsys: invalid content: pipe (|)",
            )));
        }

        self.opsys = opsys;

        let os_version = petal.get("os_version").cloned().unwrap_or_default();

        if os_version.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "petal.os_version: invalid content: pipe (|)",
            )));
        }

        self.os_version = os_version;

        let path = petal.get("path").cloned().unwrap_or_default();

        if path.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "petal.path: invalid content: pipe (|)",
            )));
        }

        self.path = path;

        let repo = petal.get("repo").cloned().unwrap_or_default();

        if repo.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "petal.repo: invalid content: pipe (|)",
            )));
        }

        self.repo = repo;

        let summary = petal.get("summary").cloned().unwrap_or_default();

        if summary.contains('|') {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary: invalid content: pipe (|)",
            )));
        }

        self.summary = summary;
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.license = petal.get("license").cloned().unwrap_or_default();
        self.ts = chiri.now;

        let mut base_dir = self.opsys.clone();

        if !self.os_version.is_empty() {
            base_dir.push_str(&format!("-{}", self.os_version));
        }

        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(base_dir));

        let mut stem = format!("{}-{}", self.name, self.version);

        if !self.rev.is_empty() {
            stem.push_str(&format!("-{}", self.rev));
        }

        if !self.chipset.is_empty() {
            stem.push_str(&format!("-{}", self.chipset));
        }

        self.stem = stem;
        let basename = format!("{}.pet", self.stem);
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
        let categories = self.categories.clone();
        let conflicts = self.conflicts.clone();
        let compressor = self.compressor.clone();
        let dependencies = self.dependencies.clone();
        let dest = self.dest.clone();
        let filename = self.filename.clone();
        let name = self.name.clone();
        let stem = self.stem.clone();

        let filter: Option<FilterId> = match self.compressor.as_str() {
            "gzip" => Some(FilterId::Gzip),
            "xz" => Some(FilterId::Xz),
            "zstd" => Some(FilterId::Zstd),
            _ => {
                return Err(ChiriError::ValidationError(format!(
                    "unknown compression format: {compressor}",
                )));
            }
        };

        //
        // Generate AppDir
        //

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let t_pth = t.path();
        let appdir_pth = t_pth.join("AppDir");
        let stem_pth = appdir_pth.join(stem);
        fs::create_dir_all(&stem_pth).with_path(&stem_pth)?;

        //
        // Generate LICENSE
        //

        if !self.copyright.is_empty() || !self.license.is_empty() {
            let license_name = stem_pth
                .join("usr")
                .join("share")
                .join("licenses")
                .join(&name);
            fs::create_dir_all(&license_name).with_path(&license_name)?;
            let license_file_pth = license_name.join("LICENSE");

            let mut license_contents = String::new();

            if !self.copyright.is_empty() {
                license_contents.push_str(&format!("Copyright: {}\n", self.copyright));
            }

            if !self.license.is_empty() {
                license_contents.push_str(&format!("License: {}\n", self.license));
            }

            fs::write(&license_file_pth, license_contents).with_path(license_file_pth)?;
        }

        for (target, source) in dest {
            let target = stem_pth.join(target.trim_start_matches('/'));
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

        let size_kib = recursive_file_size_bytes(&appdir_pth)? / 1024;

        //
        // Generate pet.spec
        //

        let mut pet_spec = format!("{}|{}|{}|{}|", self.stem, name, self.version, self.rev);

        let mut categories_cased = Vec::<String>::new();

        for (i, category) in categories.iter().enumerate() {
            let category_cased = if i == 0 {
                String::from(category)
            } else {
                category.to_lowercase()
            };

            categories_cased.push(category_cased);
        }

        let categories_cased_string = categories_cased.join(";");

        pet_spec.push_str(&format!("{}|", categories_cased_string));
        pet_spec.push_str(&format!("{}K|", size_kib));
        pet_spec.push_str(&format!("{}|", self.path));
        pet_spec.push_str(&format!("{}|", self.filename));

        let mut dependencies_signed = Vec::<String>::new();

        for dependency in dependencies {
            let dependency_signed = format!("+{dependency}");
            dependencies_signed.push(dependency_signed);
        }

        for conflict in conflicts {
            let dependency_signed = format!("-{conflict}");
            dependencies_signed.push(dependency_signed);
        }

        let dependencies_string = dependencies_signed.join(",");

        pet_spec.push_str(&format!("{}|", dependencies_string));
        pet_spec.push_str(&format!("{}|", self.summary));
        pet_spec.push_str(&format!("{}|", self.opsys));
        pet_spec.push_str(&format!("{}|", self.os_version));
        pet_spec.push_str(&format!("{}|\n", self.repo));
        let pet_spec_pth = stem_pth.join("pet.specs");
        fs::write(&pet_spec_pth, pet_spec).with_path(pet_spec_pth)?;

        //
        // Generate payload
        //

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let payload_pth = t_pth.join(filename);
        let f_payload = fs::File::create(&payload_pth).with_path(&payload_pth)?;
        let mut archive =
            ArchiveWriter::with_filter(f_payload, FormatId::Tar, filter, Default::default())?;

        let attributes = Attributes {
            mtime: Some(self.ts.unwrap()),
            trailing_dir_slash: Some(true),
            ..Default::default()
        };

        add_dir_with_root(&mut archive, appdir_pth, "", &attributes)?;
        archive.finish()?;

        //
        // Generate MD5
        //

        let payload_bytes = fs::read(&payload_pth).with_path(&payload_pth)?;
        let md5_bytes = md5::Md5::digest(&payload_bytes);
        let md5_hex = hex::encode(md5_bytes);
        let md5_hex_bytes = md5_hex.as_bytes();

        //
        // Generate PET
        //

        let artifact_pth = self.artifact_path();
        let mut f_artifact = fs::File::create(&artifact_pth).with_path(&artifact_pth)?;
        f_artifact
            .write_all(&payload_bytes)
            .with_path(&artifact_pth)?;
        f_artifact
            .write_all(md5_hex_bytes)
            .with_path(&artifact_pth)?;

        Ok(())
    }
}
