use crate::buildsystem::{BuildSystem, DependencyCategory, Error};
use crate::dependencies::vague::VagueDependency;
use std::path::{Path, PathBuf};

#[derive(Debug)]
/// Representation of a GNOME Shell extension.
pub struct GnomeShellExtension {
    path: PathBuf,
}

#[derive(Debug, serde::Deserialize)]
struct Metadata {
    #[serde(rename = "shell-version")]
    shell_version: Option<Vec<String>>,
}

impl GnomeShellExtension {
    /// Create a new GNOME Shell extension instance.
    ///
    /// # Arguments
    /// * `path` - Path to the GNOME Shell extension directory
    ///
    /// # Returns
    /// A new GnomeShellExtension instance
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Check if a GNOME Shell extension exists at the specified path.
    ///
    /// # Arguments
    /// * `path` - Path to check for GNOME Shell extension
    ///
    /// # Returns
    /// true if metadata.json exists, false otherwise
    pub fn exists(path: &PathBuf) -> bool {
        path.join("metadata.json").exists()
    }

    /// Probe a directory to check if it contains a GNOME Shell extension.
    ///
    /// # Arguments
    /// * `path` - Path to check for GNOME Shell extension files
    ///
    /// # Returns
    /// Some(BuildSystem) if a GNOME Shell extension is found, None otherwise
    pub fn probe(path: &Path) -> Option<Box<dyn BuildSystem>> {
        if Self::exists(&path.to_path_buf()) {
            log::debug!("Found metadata.json , assuming gnome-shell extension.");
            Some(Box::new(Self::new(path.to_path_buf())))
        } else {
            None
        }
    }
}

impl BuildSystem for GnomeShellExtension {
    fn name(&self) -> &str {
        "gnome-shell-extension"
    }

    fn dist(
        &self,
        _session: &dyn crate::session::Session,
        _installer: &dyn crate::installer::Installer,
        _target_directory: &std::path::Path,
        _quiet: bool,
    ) -> Result<std::ffi::OsString, crate::buildsystem::Error> {
        todo!("Package the extension with gnome-extensions pack")
    }

    fn test(
        &self,
        _session: &dyn crate::session::Session,
        _installer: &dyn crate::installer::Installer,
    ) -> Result<(), crate::buildsystem::Error> {
        Ok(())
    }

    fn build(
        &self,
        _session: &dyn crate::session::Session,
        _installer: &dyn crate::installer::Installer,
    ) -> Result<(), crate::buildsystem::Error> {
        Ok(())
    }

    fn clean(
        &self,
        _session: &dyn crate::session::Session,
        _installer: &dyn crate::installer::Installer,
    ) -> Result<(), crate::buildsystem::Error> {
        Err(Error::Unimplemented)
    }

    fn install(
        &self,
        _session: &dyn crate::session::Session,
        _installer: &dyn crate::installer::Installer,
        _install_target: &crate::buildsystem::InstallTarget,
    ) -> Result<(), crate::buildsystem::Error> {
        todo!("Install the extension with gnome-extensions install")
    }

    fn get_declared_dependencies(
        &self,
        _session: &dyn crate::session::Session,
        _fixers: Option<&[&dyn crate::fix_build::BuildFixer<crate::installer::Error>]>,
    ) -> Result<
        Vec<(
            crate::buildsystem::DependencyCategory,
            Box<dyn crate::dependency::Dependency>,
        )>,
        crate::buildsystem::Error,
    > {
        let f = std::fs::File::open(self.path.join("metadata.json"))?;

        let metadata: Metadata = serde_json::from_reader(f)
            .map_err(|e| Error::Other(format!("Unable to parse metadata.json: {}", e)))?;

        let mut deps: Vec<(DependencyCategory, Box<dyn crate::dependency::Dependency>)> = vec![];
        if metadata.shell_version.is_some() {
            deps.push((
                DependencyCategory::Universal,
                Box::new(VagueDependency::simple("gnome-shell")),
            ));
        }

        Ok(deps)
    }

    fn get_declared_outputs(
        &self,
        _session: &dyn crate::session::Session,
        _fixers: Option<&[&dyn crate::fix_build::BuildFixer<crate::installer::Error>]>,
    ) -> Result<Vec<Box<dyn crate::output::Output>>, crate::buildsystem::Error> {
        Err(Error::Unimplemented)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_declared_dependencies() {
        let td = tempfile::tempdir().unwrap();
        let session = crate::session::plain::PlainSession::new();
        let ext = GnomeShellExtension::new(td.path().to_path_buf());

        std::fs::write(
            td.path().join("metadata.json"),
            r#"{"uuid": "example@example.com", "name": "Example", "description": "An example",
                "shell-version": ["45", "46"], "version": 1}"#,
        )
        .unwrap();
        let deps = ext.get_declared_dependencies(&session, None).unwrap();
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].0, DependencyCategory::Universal);
        let dep = deps[0]
            .1
            .as_any()
            .downcast_ref::<VagueDependency>()
            .unwrap();
        assert_eq!(dep.name, "gnome-shell");
        assert_eq!(dep.minimum_version, None);

        std::fs::write(td.path().join("metadata.json"), r#"{"name": "other"}"#).unwrap();
        assert!(ext
            .get_declared_dependencies(&session, None)
            .unwrap()
            .is_empty());

        std::fs::write(td.path().join("metadata.json"), "{").unwrap();
        assert!(ext.get_declared_dependencies(&session, None).is_err());
    }
}
