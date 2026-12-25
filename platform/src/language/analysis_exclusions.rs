//! Default analysis exclusions. A root `.analysisignore` replaces IDE defaults.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::settings::{SettingKey, SettingScope, SettingsService};

pub const KEY: &str = crate::product_settings_key_prefix!("language.default-exclusions.patterns");
pub const IGNORE_FILE: &str = ".analysisignore";

const BUILT_INS: &[&str] = &[
    ".ccache",
    ".git",
    ".hg",
    ".jj",
    ".mypy_cache",
    ".next",
    ".parcel-cache",
    ".pnpm-store",
    ".pytest_cache",
    ".ruff_cache",
    ".svn",
    ".tox",
    ".venv",
    ".yarn",
    "CVS",
    "__pycache__",
    "node_modules",
    "/.cache/",
    "/.gradle/",
    "/bin/",
    "/dist/",
    "/obj/",
    "/out/",
    "/target/",
    "/venv/",
];

pub fn default_patterns() -> Vec<String> {
    BUILT_INS.iter().map(|line| (*line).to_owned()).collect()
}

pub fn validate_pattern(value: &str) -> bool {
    let body = value.strip_prefix('/').unwrap_or(value);
    let body = body.strip_suffix('/').unwrap_or(body);
    !body.is_empty()
        && !value.ends_with(' ')
        && !value.starts_with(['!', '#'])
        && !value.contains(['[', '\\'])
        && !value.chars().any(char::is_control)
        && body.split('/').all(|part| {
            !part.is_empty()
                && !matches!(part, "." | "..")
                && (part == "**" || !part.contains("**"))
        })
}

fn key() -> SettingKey<Vec<String>> {
    SettingKey::new(KEY, "core", SettingScope::Application, default_patterns()).with_validator(
        |patterns| {
            if let Some(line) = patterns.iter().find(|line| !validate_pattern(line)) {
                return Err(format!("不支持的排除模式：{line}"));
            }
            Ok(())
        },
    )
}

pub(crate) fn install_application_services(application: &Application) {
    application
        .settings_service()
        .register(&key())
        .expect("register default analysis exclusions");
}

pub fn load_patterns(settings: &SettingsService) -> Vec<String> {
    settings
        .get_in(&key(), SettingScope::Application)
        .ok()
        .flatten()
        .unwrap_or_else(default_patterns)
}

#[derive(Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct AnalysisExclusions {
    patterns: Vec<Pattern>,
}

impl AnalysisExclusions {
    pub fn for_root(root: &Path, settings: &SettingsService) -> Self {
        let patterns = match std::fs::read_to_string(root.join(IGNORE_FILE)) {
            Ok(contents) => contents
                .lines()
                .map(|line| line.trim_end_matches(' '))
                .filter(|line| validate_pattern(line))
                .map(str::to_owned)
                .collect(),
            Err(_) => load_patterns(settings),
        };
        Self::new(patterns)
    }

    fn new(mut patterns: Vec<String>) -> Self {
        patterns.sort_unstable();
        patterns.dedup();
        Self {
            patterns: patterns.into_iter().map(Pattern::new).collect(),
        }
    }

    /// Excluding a directory also excludes its descendants, not its similarly named siblings.
    pub fn contains(&self, root: &Path, path: &Path) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            return false;
        };
        relative
            .ancestors()
            .enumerate()
            .take_while(|(_, path)| !path.as_os_str().is_empty())
            .any(|(depth, path)| {
                self.patterns
                    .iter()
                    .any(|pattern| pattern.matches(path, depth > 0))
            })
    }

    /// Full scans already pruned the parent, so examine only the entry itself.
    pub(crate) fn excludes_entry(&self, root: &Path, path: &Path, is_dir: bool) -> bool {
        !self.patterns.is_empty()
            && path.strip_prefix(root).is_ok_and(|relative| {
                self.patterns
                    .iter()
                    .any(|pattern| pattern.matches(relative, is_dir))
            })
    }
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Pattern {
    segments: Vec<String>,
    anchored: bool,
    directory: bool,
}

impl Pattern {
    fn new(raw: String) -> Self {
        let body = raw.trim_matches('/');
        let simple = body.strip_prefix("**/").filter(|tail| !tail.contains('/'));
        let anchored = simple.is_none() && (raw.starts_with('/') || body.contains('/'));
        Self {
            segments: simple
                .unwrap_or(body)
                .split('/')
                .map(str::to_owned)
                .collect(),
            anchored,
            directory: raw.ends_with('/'),
        }
    }

    fn matches(&self, path: &Path, is_dir: bool) -> bool {
        if self.directory && !is_dir {
            return false;
        }
        if !self.anchored {
            return path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| component_matches(&self.segments[0], name));
        }
        let mut names = path.iter().peekable();
        let mut segments = self.segments.iter().peekable();
        let mut backtrack = None;
        while let Some(name) = names.peek() {
            match segments.peek() {
                Some(glob) if glob.as_str() == "**" => {
                    segments.next();
                    backtrack = Some((segments.clone(), names.clone()));
                }
                Some(glob)
                    if name
                        .to_str()
                        .is_some_and(|name| component_matches(glob, name)) =>
                {
                    segments.next();
                    names.next();
                }
                _ => {
                    let Some((rest, consumed)) = &mut backtrack else {
                        return false;
                    };
                    consumed.next();
                    names = consumed.clone();
                    segments = rest.clone();
                }
            }
        }
        segments.all(|segment| segment == "**")
    }
}

fn component_matches(glob: &str, name: &str) -> bool {
    if !glob.contains(['*', '?']) {
        return if cfg!(windows) {
            glob.eq_ignore_ascii_case(name)
        } else {
            glob == name
        };
    }
    let mut pattern = glob.chars().peekable();
    let mut text = name.chars().peekable();
    let mut star = None;
    while let Some(&character) = text.peek() {
        match pattern.peek() {
            Some('*') => {
                pattern.next();
                star = Some((pattern.clone(), text.clone()));
            }
            Some(expected)
                if *expected == '?'
                    || *expected == character
                    || (cfg!(windows) && expected.eq_ignore_ascii_case(&character)) =>
            {
                pattern.next();
                text.next();
            }
            _ => {
                let Some((rest, consumed)) = &mut star else {
                    return false;
                };
                consumed.next();
                pattern = rest.clone();
                text = consumed.clone();
            }
        }
    }
    pattern.all(|character| character == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analysis_exclusions_preserve_anchor_depth_and_directory_semantics() {
        let rules = AnalysisExclusions::new(
            [
                "/target/",
                "node_modules",
                "src/**/generated?.rs",
                "**/*.tmp",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        );
        let root = Path::new("project");
        for path in [
            "target/a.rs",
            "pkg/node_modules/a.rs",
            "src/generated一.rs",
            "src/deep/a/generated2.rs",
            "scratch/a.tmp",
        ] {
            assert!(rules.contains(root, &root.join(path)), "{path}");
        }
        for path in [
            "pkg/target/a.rs",
            "target",
            "src/generated12.rs",
            "foo/src/generated2.rs",
            "scratch/a.txt",
        ] {
            assert!(!rules.contains(root, &root.join(path)), "{path}");
        }
        assert!(!rules.contains(root, Path::new("another/target/a.rs")));
        assert!(
            [
                "", "#comment", "!restore", "[ab]", "a**b", "a/***/b", "//", "a\\b"
            ]
            .iter()
            .all(|line| !validate_pattern(line))
        );
    }
}
