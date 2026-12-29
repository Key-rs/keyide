//! 插件包版本：SemVer 2.0 的严格解析、展示与排序（不依赖外部版本库）。

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// SemVer 2.0 版本。构建元数据参与解析与展示，但不参与优先级比较。
#[derive(Clone, Debug)]
pub struct PluginVersion {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PrereleaseId>,
    build: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum PrereleaseId {
    Numeric(u64),
    Text(String),
}

impl PrereleaseId {
    fn parse(raw: &str) -> Result<Self, String> {
        if raw.is_empty() {
            return Err("预发布标识不能为空".to_string());
        }
        if !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(format!(
                "预发布标识 `{raw}` 只能包含 ASCII 字母、数字和 `-`"
            ));
        }
        if raw.bytes().all(|b| b.is_ascii_digit()) {
            if raw.len() > 1 && raw.starts_with('0') {
                return Err(format!("数字预发布标识 `{raw}` 不能有前导零"));
            }
            return raw
                .parse::<u64>()
                .map(Self::Numeric)
                .map_err(|_| format!("数字预发布标识 `{raw}` 超出范围"));
        }
        Ok(Self::Text(raw.to_string()))
    }

    fn as_string(&self) -> String {
        match self {
            Self::Numeric(value) => value.to_string(),
            Self::Text(text) => text.clone(),
        }
    }
}

impl PluginVersion {
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            prerelease: Vec::new(),
            build: Vec::new(),
        }
    }

    pub const fn major(&self) -> u64 {
        self.major
    }

    pub const fn minor(&self) -> u64 {
        self.minor
    }

    pub const fn patch(&self) -> u64 {
        self.patch
    }

    /// 解析 `MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]`；核心三段必须齐全，数字不能有前导零。
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("版本为空".to_string());
        }
        let (without_build, build) = match text.split_once('+') {
            Some((core, build)) => {
                if build.contains('+') {
                    return Err(format!("版本 `{text}` 含多个 `+`"));
                }
                (core, parse_build(build, text)?)
            }
            None => (text, Vec::new()),
        };
        let (core, prerelease) = match without_build.split_once('-') {
            Some((core, pre)) => (core, parse_prerelease(pre, text)?),
            None => (without_build, Vec::new()),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("版本 `{text}` 必须是 MAJOR.MINOR.PATCH 三段"));
        }
        let mut numbers = [0u64; 3];
        for (index, part) in parts.iter().enumerate() {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("版本 `{text}` 的 `{part}` 不是非负整数"));
            }
            if part.len() > 1 && part.starts_with('0') {
                return Err(format!("版本 `{text}` 的 `{part}` 不能有前导零"));
            }
            numbers[index] = part
                .parse()
                .map_err(|_| format!("版本 `{text}` 的 `{part}` 超出范围"))?;
        }
        Ok(Self {
            major: numbers[0],
            minor: numbers[1],
            patch: numbers[2],
            prerelease,
            build,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.prerelease.is_empty()
    }
}

fn parse_prerelease(pre: &str, full: &str) -> Result<Vec<PrereleaseId>, String> {
    if pre.is_empty() {
        return Err(format!("版本 `{full}` 的预发布部分为空"));
    }
    pre.split('.')
        .map(PrereleaseId::parse)
        .collect::<Result<Vec<_>, _>>()
}

fn parse_build(build: &str, full: &str) -> Result<Vec<String>, String> {
    if build.is_empty() {
        return Err(format!("版本 `{full}` 的构建元数据为空"));
    }
    let mut identifiers = Vec::new();
    for raw in build.split('.') {
        if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(format!(
                "版本 `{full}` 的构建标识 `{raw}` 只能包含 ASCII 字母、数字和 `-`"
            ));
        }
        identifiers.push(raw.to_string());
    }
    Ok(identifiers)
}

impl fmt::Display for PluginVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.prerelease.is_empty() {
            let pre: Vec<String> = self
                .prerelease
                .iter()
                .map(PrereleaseId::as_string)
                .collect();
            write!(f, "-{}", pre.join("."))?;
        }
        if !self.build.is_empty() {
            write!(f, "+{}", self.build.join("."))?;
        }
        Ok(())
    }
}

impl PartialEq for PluginVersion {
    fn eq(&self, other: &Self) -> bool {
        self.major == other.major
            && self.minor == other.minor
            && self.patch == other.patch
            && self.prerelease == other.prerelease
    }
}

impl Eq for PluginVersion {}

impl FromStr for PluginVersion {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl Ord for PluginVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then(self.minor.cmp(&other.minor))
            .then(self.patch.cmp(&other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    // 有预发布标识的版本低于同核心版本的正式版。
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => self.prerelease.cmp(&other.prerelease),
                },
            )
    }
}

impl PartialOrd for PluginVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PrereleaseId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(left), Self::Numeric(right)) => left.cmp(right),
            (Self::Numeric(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::Text(left), Self::Text(right)) => left.cmp(right),
        }
    }
}

impl PartialOrd for PrereleaseId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Serialize for PluginVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for PluginVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}
