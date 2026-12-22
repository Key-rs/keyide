//! 语义化版本与版本区间：平台共享的版本契约，供插件清单、更新器与后续插件目录共用。

use std::fmt;

/// 语义化版本（主/次/修订，忽略 `-pre` / `+build` 后缀）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// 解析 `1` / `1.2` / `1.2.3`（可带 `-pre`/`+build` 后缀）。拒绝空串、非数字、超过 3 段。
    pub fn parse(text: &str) -> Result<Self, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("版本字符串为空".to_string());
        }
        let core = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
        if core.is_empty() {
            return Err(format!("版本字符串 `{text}` 缺少主版本号"));
        }
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() > 3 {
            return Err(format!("版本 `{text}` 超过三段数字（major.minor.patch）"));
        }
        let mut numbers = [0u64; 3];
        for (index, part) in parts.iter().enumerate() {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("版本 `{text}` 的 `{part}` 不是非负整数"));
            }
            numbers[index] = part
                .parse::<u64>()
                .map_err(|_| format!("版本 `{text}` 的 `{part}` 超出范围"))?;
        }
        Ok(Self::new(numbers[0], numbers[1], numbers[2]))
    }

    pub fn display(self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// 闭区间版本要求：`min_version <= actual <= max_version`（缺省一端表示不限）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VersionRange {
    pub min: Option<Version>,
    pub max: Option<Version>,
}

impl VersionRange {
    pub fn new(min: Option<Version>, max: Option<Version>) -> Self {
        Self { min, max }
    }

    pub fn contains(&self, version: Version) -> bool {
        self.min.is_none_or(|min| version >= min) && self.max.is_none_or(|max| version <= max)
    }

    pub fn is_unbounded(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }

    pub fn describe(&self) -> String {
        match (self.min, self.max) {
            (Some(min), Some(max)) => format!("[{min}, {max}]"),
            (Some(min), None) => format!(">= {min}"),
            (None, Some(max)) => format!("<= {max}"),
            (None, None) => "任意版本".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_one_to_three_numeric_segments_and_rejects_invalid() {
        assert_eq!(Version::parse("1").unwrap(), Version::new(1, 0, 0));
        assert_eq!(Version::parse(" 1.2 ").unwrap(), Version::new(1, 2, 0));
        assert_eq!(
            Version::parse("1.2.3-beta+meta").unwrap(),
            Version::new(1, 2, 3)
        );
        for invalid in ["", " ", "1.x", "1.2.3.4", "v1.0.0", "1..2", ".1"] {
            assert!(Version::parse(invalid).is_err(), "{invalid:?} 应无效");
        }
    }

    #[test]
    fn range_checks_closed_bounds_and_unbounded() {
        let range = VersionRange::new(Some(Version::new(1, 2, 0)), Some(Version::new(1, 3, 0)));
        assert!(range.contains(Version::new(1, 2, 0)));
        assert!(range.contains(Version::new(1, 3, 0)));
        assert!(!range.contains(Version::new(1, 1, 9)));
        assert!(!range.contains(Version::new(1, 3, 1)));
        assert!(VersionRange::default().is_unbounded());
        assert!(VersionRange::default().contains(Version::new(9, 9, 9)));
    }
}
