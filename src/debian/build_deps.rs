//! Debian build dependency handling.
//!
//! This module provides functionality for handling Debian build dependencies,
//! including tie-breaking between multiple potential dependencies.

use crate::dependencies::debian::DebianDependency;
use crate::dependencies::debian::TieBreaker;
use crate::session::Session;
use breezyshim::debian::apt::{Apt, LocalApt};
use std::cell::RefCell;
use std::collections::HashMap;

/// Tie-breaker for Debian build dependencies.
///
/// This tie-breaker selects the most commonly used dependency based on
/// analyzing build dependencies across all source packages in the APT cache.
pub struct BuildDependencyTieBreaker {
    /// Local APT instance for accessing package information
    apt: LocalApt,
    /// Cached counts of build dependency usage
    counts: RefCell<Option<HashMap<String, i32>>>,
}

impl BuildDependencyTieBreaker {
    /// Create a new BuildDependencyTieBreaker from a session.
    ///
    /// # Arguments
    /// * `session` - Session to use for accessing the local APT cache
    ///
    /// # Returns
    /// A new BuildDependencyTieBreaker instance
    pub fn from_session(session: &dyn Session) -> Self {
        Self {
            apt: LocalApt::new(Some(&session.location())).unwrap(),
            counts: RefCell::new(None),
        }
    }

    /// Try to create a new BuildDependencyTieBreaker from a session.
    ///
    /// This method attempts to create a BuildDependencyTieBreaker but returns
    /// an error if the LocalApt instance cannot be created (e.g., due to
    /// network restrictions or permission issues).
    ///
    /// # Arguments
    /// * `session` - Session to use for accessing the local APT cache
    ///
    /// # Returns
    /// Result containing a new BuildDependencyTieBreaker instance or an error
    pub fn try_from_session(session: &dyn Session) -> Result<Self, Box<dyn std::error::Error>> {
        let apt = LocalApt::new(Some(&session.location()))
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
        Ok(Self {
            apt,
            counts: RefCell::new(None),
        })
    }

    /// Count the occurrences of each build dependency across all source packages.
    ///
    /// This method scans all source packages in the APT cache and counts how many
    /// times each package is used as a build dependency.
    ///
    /// # Returns
    /// HashMap mapping package names to their usage count
    fn count(&self) -> HashMap<String, i32> {
        let mut counts = HashMap::new();
        for source in self.apt.iter_sources() {
            source
                .build_depends()
                .into_iter()
                .chain(source.build_depends_indep().into_iter())
                .chain(source.build_depends_arch().into_iter())
                .for_each(|r| {
                    for e in r.entries() {
                        e.relations().for_each(|r| {
                            if let Some(name) = r.try_name() {
                                let count = counts.entry(name).or_insert(0);
                                *count += 1;
                            }
                        });
                    }
                });
        }
        counts
    }
}

/// Implementation of TieBreaker for BuildDependencyTieBreaker.
impl TieBreaker for BuildDependencyTieBreaker {
    /// Break a tie between multiple Debian dependencies by selecting the most commonly used one.
    ///
    /// # Arguments
    /// * `reqs` - Slice of Debian dependency candidates to choose from
    ///
    /// # Returns
    /// The most commonly used dependency, or None if no candidates are available
    fn break_tie<'a>(&self, reqs: &[&'a DebianDependency]) -> Option<&'a DebianDependency> {
        if self.counts.borrow().is_none() {
            let counts = self.count();
            self.counts.replace(Some(counts));
        }

        let c = self.counts.borrow();
        let count = c.clone().unwrap();
        let mut by_count = HashMap::new();
        for req in reqs {
            let name = req.package_names().into_iter().next().unwrap();
            by_count.insert(req, count.get(&name).copied().unwrap_or(0));
        }
        if by_count.is_empty() {
            return None;
        }
        let top = by_count.iter().max_by_key(|k| k.1).unwrap();
        if *top.1 == 0 {
            // None of them is build-depended on (e.g. no Sources index), so don't guess.
            return None;
        }
        log::info!(
            "Breaking tie between [{:?}] to {:?} based on build-depends count",
            reqs.iter().map(|r| r.relation_string()).collect::<Vec<_>>(),
            top.0.relation_string(),
        );
        Some(*top.0)
    }
}

/// Tie-breaker that prefers the development package of the default Python.
///
/// Every Python version has its own development package with headers such as
/// `Python.h`. The default version is the one the `python3` package depends on
/// in the APT cache, so python3 does not have to be installed.
pub struct PythonDevTieBreaker {
    rootdir: std::path::PathBuf,
    package: std::cell::OnceCell<Option<String>>,
}

impl PythonDevTieBreaker {
    /// Create a PythonDevTieBreaker that reads the APT cache of a session.
    pub fn from_session(session: &dyn Session) -> Self {
        Self {
            rootdir: session.location(),
            package: std::cell::OnceCell::new(),
        }
    }
}

impl TieBreaker for PythonDevTieBreaker {
    fn break_tie<'a>(&self, reqs: &[&'a DebianDependency]) -> Option<&'a DebianDependency> {
        let package = self
            .package
            .get_or_init(|| {
                let apt = match LocalApt::new(Some(&self.rootdir)) {
                    Ok(apt) => apt,
                    Err(e) => {
                        log::warn!("Unable to read the APT cache for python3: {}", e);
                        return None;
                    }
                };
                let python3 = apt.iter_binary_by_name("python3").next()?;
                python3.depends()?.entries().find_map(|entry| {
                    entry.relations().find_map(|relation| {
                        let version = relation.try_name()?.strip_prefix("python3.")?.to_owned();
                        Some(format!("libpython3.{}-dev", version))
                    })
                })
            })
            .as_deref()?;
        let winner = reqs
            .iter()
            .find(|req| req.package_names().contains(package))?;
        log::info!(
            "Breaking tie between [{:?}] to {:?} based on the default Python version",
            reqs.iter().map(|r| r.relation_string()).collect::<Vec<_>>(),
            winner.relation_string(),
        );
        Some(*winner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::plain::PlainSession;

    /// Try to construct a tie-breaker, returning None when the local APT cache
    /// cannot be initialized (e.g. the test is not running as root and cannot
    /// write to the APT root directory).
    fn tie_breaker_or_skip(session: &dyn Session) -> Option<BuildDependencyTieBreaker> {
        match BuildDependencyTieBreaker::try_from_session(session) {
            Ok(tie_breaker) => Some(tie_breaker),
            Err(e) => {
                eprintln!("Skipping test, could not initialize local APT: {}", e);
                None
            }
        }
    }

    #[test]
    fn test_build_dependency_tie_breaker_from_session() {
        let session = PlainSession::new();
        let Some(_tie_breaker) = tie_breaker_or_skip(&session) else {
            return;
        };
    }

    #[test]
    fn test_build_dependency_tie_breaker_count_empty() {
        let session = PlainSession::new();
        let Some(tie_breaker) = tie_breaker_or_skip(&session) else {
            return;
        };

        // With no APT cache, count should return an empty HashMap
        let counts = tie_breaker.count();
        assert!(counts.is_empty());
    }

    #[test]
    fn test_build_dependency_tie_breaker_break_tie_empty() {
        let session = PlainSession::new();
        let Some(tie_breaker) = tie_breaker_or_skip(&session) else {
            return;
        };

        // With empty input, should return None
        let result = tie_breaker.break_tie(&[]);
        assert!(result.is_none());
    }

    #[test]
    fn test_build_dependency_tie_breaker_break_tie() {
        let session = PlainSession::new();
        let Some(tie_breaker) = tie_breaker_or_skip(&session) else {
            return;
        };
        let cargo = DebianDependency::simple("cargo");
        let rustup = DebianDependency::simple("rustup");

        tie_breaker
            .counts
            .replace(Some(HashMap::from([("cargo".to_string(), 3)])));
        assert_eq!(tie_breaker.break_tie(&[&rustup, &cargo]), Some(&cargo));

        tie_breaker.counts.replace(Some(HashMap::new()));
        assert_eq!(tie_breaker.break_tie(&[&rustup, &cargo]), None);
    }

    #[test]
    fn test_python_dev_tie_breaker() {
        let deps = [
            "pypy3-dev",
            "libpython3.14-dbg",
            "libpython3.15-dev",
            "libpython3.14-dev",
        ]
        .map(DebianDependency::simple);
        let tie_breaker = PythonDevTieBreaker {
            rootdir: "/".into(),
            package: Some("libpython3.14-dev".to_string()).into(),
        };
        assert_eq!(
            tie_breaker.break_tie(&[&deps[0], &deps[1], &deps[2], &deps[3]]),
            Some(&deps[3])
        );
        assert_eq!(tie_breaker.break_tie(&[&deps[0], &deps[1]]), None);

        let tie_breaker = PythonDevTieBreaker {
            rootdir: "/".into(),
            package: None.into(),
        };
        assert_eq!(tie_breaker.break_tie(&[&deps[0], &deps[3]]), None);
    }
}
