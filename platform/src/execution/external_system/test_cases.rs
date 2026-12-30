//! Named test cases exposed by an external build system for a selected project target.

use std::path::PathBuf;

use super::ImportOptions;

pub struct TestCaseRequest {
    pub project_root: PathBuf,
    pub target: String,
    pub target_root: PathBuf,
    pub options: ImportOptions,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalTestCase {
    /// Adapter-specific suite key, unique within the target. Also shown to distinguish equal names.
    pub suite: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestCaseLaunch {
    Run,
    Debug,
}
