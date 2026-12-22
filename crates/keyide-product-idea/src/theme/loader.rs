//! 主题文件的只读 IO 边界（CONVENTIONS §2、§12）：把 JSON 读成 `ThemeSet`，剩下交给 `resolve`。
//! 这里只读不写——写盘仍然只有 `dock/persistence.rs` 一处。

use std::path::Path;
use std::sync::LazyLock;

use super::resolve::{self, Error as ResolveError, IdeTheme};
use super::schema::{IdeSection, ThemeSet};

/// 内置主题随二进制编译进去：主题目录缺失或被改坏时，界面仍然有唯一一份可信数值可用。
pub const BUILTIN_JSON: &str = crate::THEME_DARK_JSON;
pub const BUILTIN_LIGHT_JSON: &str = crate::THEME_LIGHT_JSON;

/// 内置主题在仓库里的路径，只为报错时能指到改得动的文件。
const BUILTIN_PATH: &str = crate::THEME_DARK_PATH;

/// 内置主题的那一段，同时充当所有主题的逐键回退表（§12）。
///
/// 用 `LazyLock` 而不是 gpui `Global`：它是解析后只读的常量表，不参与运行期状态迁移。
/// 两处 `expect` 成立的原因是——文件在本仓库里，且 `the_builtin_theme_resolves` 每次跑测试都会
/// 把它完整解析并解析成令牌，坏不掉。
fn builtin_section() -> &'static IdeSection {
    static DEFAULTS: LazyLock<IdeSection> = LazyLock::new(|| {
        let set: ThemeSet = keyide_platform::serde_json::from_str(BUILTIN_JSON)
            .expect("内置主题 JSON 必须能反序列化，见 tests::the_builtin_theme_resolves");
        set.themes
            .first()
            .and_then(|t| t.ide.clone())
            .expect("内置主题必须带 ide 段，同上")
    });
    &DEFAULTS
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// 目录或文件读不动。
    Unreadable { path: String, reason: String },
    /// JSON 结构不对。
    Malformed { path: String, reason: String },
    /// 结构对但令牌解不出。
    Resolve(ResolveError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unreadable { path, reason } => write!(f, "读不到主题文件 {path}: {reason}"),
            Error::Malformed { path, reason } => write!(f, "主题文件 {path} 格式不对: {reason}"),
            Error::Resolve(inner) => write!(f, "主题令牌解不开: {inner}"),
        }
    }
}

impl std::error::Error for Error {}

/// 内置主题，解析一次全程复用：深色在前（所有主题的逐键回退表），浅色在后。
pub fn builtin() -> &'static [std::sync::Arc<IdeTheme>] {
    static BUILTIN: LazyLock<Vec<std::sync::Arc<IdeTheme>>> = LazyLock::new(|| {
        try_builtin()
            .expect("内置主题必须解析成功，见 tests::the_builtin_theme_resolves")
            .into_iter()
            .map(std::sync::Arc::new)
            .collect()
    });
    &BUILTIN
}

/// 内置主题本身，所有降级路径的底（深色）。
pub fn builtin_default() -> std::sync::Arc<IdeTheme> {
    builtin()
        .first()
        .cloned()
        .expect("内置主题至少得有一份，见 tests::the_builtin_theme_resolves")
}

/// 解析内置深/浅两套主题。
pub(crate) fn try_builtin() -> Result<Vec<IdeTheme>, Error> {
    let mut out = parse_source(BUILTIN_JSON, BUILTIN_PATH)?;
    out.extend(parse_source(BUILTIN_LIGHT_JSON, crate::THEME_LIGHT_PATH)?);
    Ok(out)
}

/// 解析任意主题 JSON（产品目录文件或插件主题包）。
pub fn parse_source(src: &str, label: &str) -> Result<Vec<IdeTheme>, Error> {
    let set = parse(src).map_err(|reason| Error::Malformed {
        path: label.to_string(),
        reason,
    })?;
    resolve::build(&set, builtin_section()).map_err(Error::Resolve)
}

pub(crate) fn parse(src: &str) -> Result<ThemeSet, String> {
    keyide_platform::serde_json::from_str(src).map_err(|e| e.to_string())
}

/// 读一个目录里的 `*.json`，**逐文件**给结果：一个改坏的主题不该拖垮整个目录，也不该静默消失。
/// 目录不存在返回空——主题目录是可选的。
pub fn discover(dir: &Path) -> Vec<Result<IdeTheme, Error>> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            return vec![Err(Error::Unreadable {
                path: dir.display().to_string(),
                reason: e.to_string(),
            })];
        }
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        out.extend(load_file(&path));
    }
    out
}

fn load_file(path: &Path) -> Vec<Result<IdeTheme, Error>> {
    let unreadable = |e: std::io::Error| Error::Unreadable {
        path: path.display().to_string(),
        reason: e.to_string(),
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => return vec![Err(unreadable(e))],
    };
    match parse_source(&text, &path.display().to_string()) {
        Ok(themes) => themes.into_iter().map(Ok).collect(),
        Err(e) => vec![Err(e)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::resolve::unread_keys;

    #[test]
    fn the_builtin_theme_resolves() {
        let themes = builtin();
        assert_eq!(themes.len(), 2);
        assert_eq!(themes[0].name, "IDEA Islands Dark");
        assert_eq!(
            themes[0].mode,
            keyide_ui::api::kit::component::ThemeMode::Dark
        );
        assert_eq!(themes[1].name, "IDEA Islands Light");
        assert_eq!(
            themes[1].mode,
            keyide_ui::api::kit::component::ThemeMode::Light
        );
        assert_eq!(builtin_default().name, "IDEA Islands Dark");
    }

    #[test]
    fn every_component_key_in_the_builtin_theme_is_actually_read() {
        // 抄进表却没人读的值最坏：看起来有据可查，实际画面上根本没生效。
        for source in [BUILTIN_JSON, BUILTIN_LIGHT_JSON] {
            let set: ThemeSet = keyide_platform::serde_json::from_str(source).unwrap();
            let unread: Vec<String> = set.themes.iter().flat_map(unread_keys).collect();
            assert!(unread.is_empty(), "内置主题里有没人读的部件键: {unread:?}");
            let unread_syntax: Vec<String> = set
                .themes
                .iter()
                .flat_map(resolve::unread_syntax_keys)
                .collect();
            assert!(
                unread_syntax.is_empty(),
                "内置主题里有没人读的语法键: {unread_syntax:?}"
            );
        }
    }

    #[test]
    fn a_missing_theme_directory_yields_no_themes_and_no_error() {
        let dir = std::env::temp_dir().join("keyide-no-such-themes-dir");
        assert!(discover(&dir).is_empty());
    }

    #[test]
    fn one_broken_file_does_not_take_down_the_healthy_one() {
        let dir = std::env::temp_dir().join(format!("keyide-themes-{}", std::process::id()));
        // 先清场再建：末尾那句 `remove_dir_all` 只在断言全过时才跑得到——断言红、进程被中断、
        // 或旧版本（改名前的宽度用例曾共用这个目录名）留下的残骸，都会在 pid 复用时
        // 混进下一次 `discover`，让 ok/failed 凭空多一个而查不出原因。
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("broken.json"), "{ not json").unwrap();
        std::fs::write(dir.join("good.json"), BUILTIN_JSON).unwrap();

        let loaded = discover(&dir);
        let ok = loaded.iter().filter(|t| t.is_ok()).count();
        let failed = loaded.iter().filter(|t| t.is_err()).count();
        assert_eq!(ok, 1, "健康的那份必须仍然装上");
        assert_eq!(failed, 1, "坏掉的那份必须留下可报告的痕迹");

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
