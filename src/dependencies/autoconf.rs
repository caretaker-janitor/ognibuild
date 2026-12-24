use crate::dependency::{Dependency, DependencyFamily};
use crate::session::Session;
use serde::{Deserialize, Serialize};

/// Dependency on an Autoconf macro.
///
/// This represents a dependency on a specific Autoconf macro that can be
/// used in configure.ac files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoconfMacroDependency {
    /// Name of the Autoconf macro
    macro_name: String,
}

impl AutoconfMacroDependency {
    /// Create a new AutoconfMacroDependency.
    ///
    /// # Arguments
    /// * `macro_name` - Name of the Autoconf macro
    ///
    /// # Returns
    /// A new AutoconfMacroDependency instance
    pub fn new(macro_name: &str) -> Self {
        Self {
            macro_name: macro_name.to_string(),
        }
    }
}

impl Dependency for AutoconfMacroDependency {
    /// Returns the family name for this dependency type.
    ///
    /// # Returns
    /// The string "autoconf-macro"
    fn family(&self) -> &'static str {
        "autoconf-macro"
    }

    /// Checks if the Autoconf macro is present in the system.
    ///
    /// # Arguments
    /// * `_session` - The session in which to check
    ///
    /// # Returns
    /// This method is not implemented yet and will panic if called
    fn present(&self, _session: &dyn Session) -> bool {
        todo!()
    }

    /// Checks if the Autoconf macro is present in the project.
    ///
    /// # Arguments
    /// * `_session` - The session in which to check
    ///
    /// # Returns
    /// This method is not implemented yet and will panic if called
    fn project_present(&self, _session: &dyn Session) -> bool {
        todo!()
    }

    /// Returns this dependency as a trait object.
    ///
    /// # Returns
    /// Reference to this object as a trait object
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

inventory::submit! { DependencyFamily::new::<AutoconfMacroDependency>("autoconf-macro") }

/// Create a regular expression to find a macro definition in M4 files.
///
/// This function generates a regex pattern that can match various ways a macro
/// might be defined in M4 files (via AC_DEFUN, AU_ALIAS, or m4_copy).
///
/// # Arguments
/// * `macro` - Name of the Autoconf macro to search for
///
/// # Returns
/// Regular expression string pattern for finding the macro definition
#[cfg(any(feature = "debian", test))]
fn m4_macro_regex(r#macro: &str) -> String {
    let defun_prefix = regex::escape(format!("AC_DEFUN([{}],", r#macro).as_str());
    let au_alias_prefix = regex::escape(format!("AU_ALIAS([{}],", r#macro).as_str());
    let m4_copy = format!(r"m4_copy\(.*,\s*\[{}\]\)", regex::escape(r#macro));
    [
        "(",
        &defun_prefix,
        "|",
        &au_alias_prefix,
        "|",
        &m4_copy,
        ")",
    ]
    .concat()
}

#[cfg(feature = "debian")]
/// Find a local M4 macro file that contains the definition of a given macro.
///
/// Searches `aclocal_dir` (`/usr/share/aclocal` outside tests) for files
/// containing the definition of the specified macro.
///
/// # Arguments
/// * `aclocal_dir` - Directory with the M4 files to search
/// * `macro` - Name of the Autoconf macro to search for
///
/// # Returns
/// Path to the M4 file containing the macro definition, or None if not found
fn find_local_m4_macro(aclocal_dir: &std::path::Path, r#macro: &str) -> Option<String> {
    // TODO(jelmer): Query some external service that can search all binary packages?
    let p = regex::bytes::Regex::new(&m4_macro_regex(r#macro)).unwrap();
    let entries = match std::fs::read_dir(aclocal_dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        r => r.unwrap(),
    };
    for entry in entries {
        let entry = entry.unwrap();
        if !entry.metadata().unwrap().is_file() {
            continue;
        }
        // M4 files are not always UTF-8, so match on bytes.
        let content = std::fs::read(entry.path()).unwrap();
        if content.split(|b| *b == b'\n').any(|line| p.is_match(line)) {
            return Some(entry.path().to_str().unwrap().to_string());
        }
    }
    None
}

#[cfg(feature = "debian")]
impl crate::dependencies::debian::IntoDebianDependency for AutoconfMacroDependency {
    /// Convert this dependency to a list of Debian package dependencies.
    ///
    /// Attempts to find the Debian packages that provide the Autoconf macro by
    /// searching for M4 files in standard locations.
    ///
    /// # Arguments
    /// * `apt` - The APT package manager to use for queries
    ///
    /// # Returns
    /// A list of Debian package dependencies if found, or None if not found
    fn try_into_debian_dependency(
        &self,
        apt: &crate::debian::apt::AptManager,
    ) -> std::option::Option<std::vec::Vec<crate::dependencies::debian::DebianDependency>> {
        let path =
            find_local_m4_macro(std::path::Path::new("/usr/share/aclocal"), &self.macro_name);
        if path.is_none() {
            log::info!("No local m4 file found defining {}", self.macro_name);
            return None;
        }
        Some(
            apt.get_packages_for_paths(vec![path.as_ref().unwrap()], false, false)
                .unwrap()
                .iter()
                .map(|p| crate::dependencies::debian::DebianDependency::simple(p.as_str()))
                .collect(),
        )
    }
}

impl crate::buildlog::ToDependency for buildlog_consultant::problems::common::MissingAutoconfMacro {
    /// Convert a MissingAutoconfMacro problem to a Dependency.
    ///
    /// # Returns
    /// An AutoconfMacroDependency boxed as a Dependency trait object
    fn to_dependency(&self) -> Option<Box<dyn Dependency>> {
        Some(Box::new(AutoconfMacroDependency::new(&self.r#macro)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_autoconf_macro_dependency_new() {
        let dependency = AutoconfMacroDependency::new("PKG_CHECK_MODULES");
        assert_eq!(dependency.macro_name, "PKG_CHECK_MODULES");
    }

    #[test]
    fn test_autoconf_macro_dependency_family() {
        let dependency = AutoconfMacroDependency::new("PKG_CHECK_MODULES");
        assert_eq!(dependency.family(), "autoconf-macro");
    }

    #[cfg(feature = "debian")]
    #[test]
    fn test_find_local_m4_macro() {
        let td = tempfile::tempdir().unwrap();
        std::fs::write(
            td.path().join("gts.m4"),
            b"# St\xe9phane\nAC_DEFUN([GTS_PATH],\n",
        )
        .unwrap();
        std::fs::write(td.path().join("pkg.m4"), b"AC_DEFUN([PKG_CHECK_MODULES],\n").unwrap();
        assert_eq!(
            find_local_m4_macro(td.path(), "PKG_CHECK_MODULES"),
            Some(td.path().join("pkg.m4").to_str().unwrap().to_string())
        );
        assert_eq!(
            find_local_m4_macro(td.path(), "GTS_PATH"),
            Some(td.path().join("gts.m4").to_str().unwrap().to_string())
        );
        assert_eq!(find_local_m4_macro(td.path(), "MISSING_MACRO"), None);
        assert_eq!(
            find_local_m4_macro(&td.path().join("missing"), "PKG_CHECK_MODULES"),
            None
        );
    }

    #[test]
    fn test_m4_macro_regex() {
        let regex = m4_macro_regex("PKG_CHECK_MODULES");

        // Test AC_DEFUN matching
        assert!(regex::Regex::new(&regex)
            .unwrap()
            .is_match("AC_DEFUN([PKG_CHECK_MODULES],"));

        // Test AU_ALIAS matching
        assert!(regex::Regex::new(&regex)
            .unwrap()
            .is_match("AU_ALIAS([PKG_CHECK_MODULES],"));

        // Test m4_copy matching
        assert!(regex::Regex::new(&regex)
            .unwrap()
            .is_match("m4_copy([SOME_MACRO], [PKG_CHECK_MODULES])"));

        // Test negative case
        assert!(!regex::Regex::new(&regex)
            .unwrap()
            .is_match("PKG_CHECK_MODULES"));
    }
}
