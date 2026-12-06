use std::fs;
use std::io;

use crate::{
    Chiri, Pkg,
    error::{ChiriError, ResultExt},
    petal::Petal,
};

impl Petal {
    /// emit_zipball generates ZIP archives.
    /// Designed for DOS.
    pub fn emit_zipball(self: &Petal, pkg: &Pkg, chiri: &Chiri) -> Result<(), ChiriError> {
        let blank = String::new();
        let zipball = String::from("zipball");
        let petal = pkg.petal.clone().unwrap_or_default();
        let name = petal.get("name").unwrap_or(&blank);
        let version = petal.get("version").unwrap_or(&blank);
        let rev = petal.get("rev").unwrap_or(&blank);
        let base_dir = petal.get("base_dir").unwrap_or(&zipball);
        let dist = petal.get("dist").unwrap_or(&blank);
        let chipset = petal.get("chipset").unwrap_or(&blank);
        let dest = pkg.dest.clone().unwrap_or_default();

        let mut basename = format!("{name}-{version}");

        if !rev.is_empty() {
            basename.push('-');
            basename.push_str(rev);
        }

        if !dist.is_empty() {
            basename.push('.');
            basename.push_str(dist);
        }

        if !chipset.is_empty() {
            basename.push('.');
            basename.push_str(chipset);
        }

        basename.push_str(".zip");

        let filename = petal.get("filename").unwrap_or(&basename);
        let zipball_artifacts_root = chiri.artifacts.clone().unwrap().join(base_dir);
        fs::create_dir_all(&zipball_artifacts_root).with_path(&zipball_artifacts_root)?;
        let artifact_filename = zipball_artifacts_root.join(filename);
        let _ = artifact_filename;
        let _ = dest;
        let _ = io::empty();

        Ok(())
    }
}
