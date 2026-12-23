use serde::{self, Deserialize, Serialize};
use tempfile;

use std::collections::BTreeMap;
use std::fs;
use std::path;

use crate::{
    Chiri, Petal, Pkg,
    error::{ChiriError, ResultExt},
};

/// Rpm generates RHEL family packages.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Rpm {
    base_dir: path::PathBuf,
    chipset: String,
    conflicts: Vec<String>,
    copyright: String,
    dependencies: Vec<String>,
    description: String,
    dest: BTreeMap<String, String>,
    dist: String,
    filename: String,
    license: String,
    maintainer: String,
    manufacturer: String,
    name: String,
    rev: String,
    summary: String,
    url: String,
    version: String,
}

/// at_split parses RPM package ID's.
fn at_split(package: &str) -> Result<(String, String), ChiriError> {
    let parts: Vec<&str> = package.split('@').collect();

    if parts.len() > 2 {
        return Err(ChiriError::ValidationError(format!(
            "invalid rpm dependency: {package}"
        )));
    }

    let name = parts[0];
    let version = if parts.len() > 1 { parts[1] } else { "" };

    if name.is_empty() {
        return Err(ChiriError::ValidationError(format!(
            "blank package name in rpm dependency: {package}"
        )));
    }

    Ok((name.to_string(), version.to_string()))
}

impl Petal for Rpm {
    /// Options:
    ///
    /// * pkg.base_dir (default `"rpm"`)
    /// * pkg.chipset (required, nonblank)
    /// * pkg.conflicts (default `[]`)
    /// * pkg.dependencies (default `[]`)
    /// * pkg.dest (hashmap of target path -> source path, , default `{}`)
    /// * pkg.filename (optional)
    /// * pkg.name (required, nonblank)
    /// * pkg.petal.copyright (default `""`)
    /// * pkg.petal.description (default `""`)
    /// * pkg.petal.dist (default `""`)
    /// * pkg.petal.license (SPDX license expression, required, nonblank)
    /// * pkg.petal.maintainer (RFC 5322 Mailbox, default `""`)
    /// * pkg.petal.manufacturer (default `""`)
    /// * pkg.petal.summary (required, nonblank)
    /// * pkg.petal.url (default `""`)
    /// * pkg.rev (default `""`)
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

        self.license = license;

        let summary = petal.get("summary").cloned().unwrap_or_default();

        if summary.is_empty() {
            return Err(ChiriError::ValidationError(String::from(
                "petal.summary blank/missing",
            )));
        }

        self.summary = summary;
        self.base_dir = chiri
            .artifacts
            .clone()
            .unwrap()
            .join(pkg.base_dir.clone().unwrap_or(String::from("rpm")));
        self.conflicts = pkg.conflicts.clone().unwrap_or_default();
        self.copyright = petal.get("copyright").cloned().unwrap_or_default();
        self.dependencies = pkg.dependencies.clone().unwrap_or_default();
        self.description = petal.get("description").cloned().unwrap_or_default();
        self.dest = pkg.dest.clone().unwrap_or_default();
        self.dist = petal.get("dist").cloned().unwrap_or_default();
        self.maintainer = petal.get("maintainer").cloned().unwrap_or_default();
        self.manufacturer = petal.get("manufacturer").cloned().unwrap_or_default();
        self.rev = pkg.rev.clone().unwrap_or_default();
        self.url = petal.get("url").cloned().unwrap_or_default();
        let mut basename = format!("{}-{}", self.name, self.version);

        if !self.rev.is_empty() {
            basename.push_str(&format!("-{}", self.rev));
        }

        if !self.dist.is_empty() {
            basename.push_str(&format!(".{}", self.dist));
        }

        if !self.chipset.is_empty() {
            basename.push_str(&format!(".{}", self.chipset));
        }

        basename.push_str(".rpm");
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
        let conflicts = self.conflicts.clone();
        let dependencies = self.dependencies.clone();
        let description = self.description.clone();
        let dest = self.dest.clone();
        let maintainer = self.maintainer.clone();
        let manufacturer = self.manufacturer.clone();
        let rev = self.rev.clone();
        let url = self.url.clone();

        //
        // Generate RPM
        //

        let mut rpm_pkg = rpm::PackageBuilder::new(
            &self.name,
            &self.version,
            &self.license,
            &self.chipset,
            &self.summary,
        );

        if !rev.is_empty() {
            rpm_pkg.release(rev);
        }

        if !description.is_empty() {
            rpm_pkg.description(description);
        }

        if !dependencies.is_empty() {
            for dependency in dependencies {
                let (package_name, package_version) = at_split(&dependency)?;

                let dependency_rpm = if package_version.is_empty() {
                    rpm::Dependency::any(package_name)
                } else {
                    rpm::Dependency::greater_eq(package_name, package_version)
                };

                rpm_pkg.requires(dependency_rpm);
            }
        }

        if !conflicts.is_empty() {
            for conflict in conflicts {
                let (package_name, package_version) = at_split(&conflict)?;

                let conflict_rpm = if package_version.is_empty() {
                    rpm::Dependency::any(package_name)
                } else {
                    rpm::Dependency::greater_eq(package_name, package_version)
                };

                rpm_pkg.conflicts(conflict_rpm);
            }
        }

        if !maintainer.is_empty() {
            rpm_pkg.packager(maintainer);
        }

        if !url.is_empty() {
            rpm_pkg.url(url);
        }

        if !manufacturer.is_empty() {
            rpm_pkg.vendor(manufacturer);
        }

        let build_config = rpm::BuildConfig::default().compression(rpm::CompressionType::Gzip);
        rpm_pkg.using_config(build_config);

        //
        // Generate COPYING
        //

        let mut eula = String::from("");

        if !self.copyright.is_empty() {
            eula.push_str(&format!("{}\n", self.copyright));
        }

        eula.push_str(&format!("{}\n", self.license));

        let t = tempfile::tempdir().with_path("<tmp>")?;
        let copying_pth = t.path().join("COPYING");
        fs::write(&copying_pth, eula).with_path(&copying_pth)?;
        let copying_entry_pth = format!("/usr/share/licenses/{}/COPYING", self.name);
        let copying_options = rpm::FileOptions::new(copying_entry_pth);
        rpm_pkg.with_file(copying_pth, copying_options)?;

        for (target, source) in dest {
            let target = format!("/{target}");
            let target = path::Path::new(&target);
            let source = path::Path::new(&source);
            let metadata = fs::metadata(source).with_path(source)?;

            if metadata.is_dir() {
                for entry in walkdir::WalkDir::new(source).sort_by_file_name() {
                    let entry = entry?;
                    let entry_pth = entry.path();
                    let md = entry.metadata()?;

                    if md.is_dir() {
                        continue;
                    }

                    let entry_adoptee = target.join(entry_pth.strip_prefix(source)?);
                    let entry_adoptee_string = entry_adoptee
                        .to_str()
                        .ok_or(ChiriError::UnrenderablePathError(entry_adoptee.clone()))?
                        .to_string();

                    if md.is_symlink() {
                        let link_target = fs::read_link(entry_pth).with_path(entry_pth)?;
                        rpm_pkg.with_symlink(rpm::FileOptions::symlink(
                            entry_adoptee_string,
                            link_target
                                .to_str()
                                .ok_or(ChiriError::UnrenderablePathError(link_target.clone()))?,
                        ))?;

                        continue;
                    }

                    if !md.is_file() {
                        return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                            entry_pth.into(),
                        ));
                    }

                    let options = rpm::FileOptions::new(&entry_adoptee_string);
                    rpm_pkg.with_file(entry_pth, options)?;
                }
            } else if metadata.is_symlink() {
                let target_pth = target
                    .to_str()
                    .ok_or(ChiriError::UnrenderablePathError(target.into()))?;
                let link_target = fs::read_link(source).with_path(source)?;
                rpm_pkg.with_symlink(rpm::FileOptions::symlink(
                    target_pth,
                    link_target
                        .to_str()
                        .ok_or(ChiriError::UnrenderablePathError(link_target.clone()))?,
                ))?;
            } else if metadata.is_file() {
                let target_pth = target
                    .to_str()
                    .ok_or(ChiriError::UnrenderablePathError(target.into()))?;
                let options = rpm::FileOptions::new(target_pth);
                rpm_pkg.with_file(source, options)?;
            } else {
                return Err(ChiriError::UnsupportedFileSystemFileTypeError(
                    source.into(),
                ));
            }
        }

        fs::create_dir_all(&base_dir).with_path(base_dir)?;
        let artifact_pth = self.artifact_path();
        rpm_pkg.build()?.write_file(artifact_pth)?;

        Ok(())
    }
}
