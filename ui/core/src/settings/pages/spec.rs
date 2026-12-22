//! 通用设置叶页的选项描述（R3-03）：每个 IDEA 目录叶页至少有一组真实控件
//! （复选框 / 单选组 / 数字 / 文本 / 路径 / 下拉），带默认值、范围校验与持久化 key。
//!
//! 选项按页 id 与所属分组给出；默认值取 IDEA 常见默认（如自动检测开启、4 空格缩进、
//! UTF-8、超时 30s）。持久化 key 形如 `idea.settings.<page_id>.<option_key>`（应用作用域）。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

type GenericPageSpecProvider = Arc<dyn Fn() -> Vec<SectionSpec> + Send + Sync>;

fn generic_page_spec_registry() -> &'static Mutex<BTreeMap<String, GenericPageSpecProvider>> {
    static REGISTRY: OnceLock<Mutex<BTreeMap<String, GenericPageSpecProvider>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// 插件注册 `generic.page` 表单规格（插件拥有页面数据，壳仍复用通用渲染器）。
pub fn register_generic_page_spec(
    page_id: impl Into<String>,
    provider: impl Fn() -> Vec<SectionSpec> + Send + Sync + 'static,
) {
    generic_page_spec_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(page_id.into(), Arc::new(provider));
}

/// 从插件注册表取出页面表单规格。
pub fn registered_page_spec(page_id: &str) -> Option<Vec<SectionSpec>> {
    let provider = generic_page_spec_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(page_id)
        .cloned()?;
    Some(provider())
}

#[derive(Clone, Copy, Debug)]
pub enum OptionKind {
    Bool {
        default: bool,
    },
    Int {
        default: i64,
        min: i64,
        max: i64,
    },
    Text {
        default: &'static str,
        placeholder: &'static str,
        required: bool,
    },
    Path {
        default: &'static str,
        placeholder: &'static str,
        required: bool,
    },
    Choice {
        default: &'static str,
        choices: &'static [&'static str],
    },
}

#[derive(Clone, Copy, Debug)]
pub struct OptionSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: OptionKind,
}

#[derive(Clone, Debug)]
pub struct SectionSpec {
    pub title: &'static str,
    #[allow(dead_code)]
    pub description: &'static str,
    pub options: Vec<OptionSpec>,
}

fn b(key: &'static str, label: &'static str, help: &'static str, default: bool) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Bool { default },
    }
}

fn i(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    default: i64,
    min: i64,
    max: i64,
) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Int { default, min, max },
    }
}

fn p(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    default: &'static str,
    placeholder: &'static str,
    required: bool,
) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Path {
            default,
            placeholder,
            required,
        },
    }
}

fn c(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    default: &'static str,
    choices: &'static [&'static str],
) -> OptionSpec {
    OptionSpec {
        key,
        label,
        help,
        kind: OptionKind::Choice { default, choices },
    }
}

fn sec(title: &'static str, description: &'static str, options: Vec<OptionSpec>) -> SectionSpec {
    SectionSpec {
        title,
        description,
        options,
    }
}

const ON_OFF_AUTO: &[&str] = &["自动检测", "始终启用", "禁用"];

/// 核心 `generic.page` 页中尚未逐页编写专用规格的冻结名单。
/// 这些页面目前仍使用受控兜底规格；禁止新增未登记的兜底页。
const FALLBACK_GENERIC_PAGES: &[&str] = &[
    "build.clouds",
    "build.debugger",
    "build.run-widget",
    "build.tools",
    "editor.code-editing",
    "editor.code.completion.inline",
    "editor.code.completion.popup",
    "editor.font",
    "editor.general.appearance",
    "editor.general.gutter-icons",
    "editor.general.tabs",
    "editor.inlay-hints",
    "language.default-exclusions",
    "language.template-data-languages",
    "tools.external-diff-tools",
    "tools.web-browsers.live-preview",
];

/// 一页的选项分组：插件注册规格 > 核心显式规格 > 冻结兜底；未知页返回空，
/// 严禁再为未知页即时编造通用选项。
pub fn page_spec(id: &str, title: &str, parent: &str, root: &str) -> Vec<SectionSpec> {
    if let Some(sections) = registered_page_spec(id) {
        return sections;
    }
    if let Some(sections) = super::fixture_specs::fixture_spec(id) {
        return sections;
    }
    if FALLBACK_GENERIC_PAGES.contains(&id) {
        return fallback_spec(id, title, parent, root);
    }
    Vec::new()
}

fn fallback_spec(id: &str, title: &str, parent: &str, root: &str) -> Vec<SectionSpec> {
    let is_lang = id.starts_with("language.");
    if is_lang {
        return vec![
            sec(
                "常规",
                "配置该语言/框架的启用方式与语言服务。",
                vec![
                    b(
                        "enabled",
                        "启用此语言支持",
                        "关闭后不再解析或检查对应文件。",
                        true,
                    ),
                    p(
                        "executable",
                        "语言服务或工具路径",
                        "留空使用 PATH 中的默认程序。",
                        "",
                        "例如工具可执行文件",
                        false,
                    ),
                    c(
                        "run_mode",
                        "运行方式",
                        "选择语言服务的启动策略。",
                        "自动检测",
                        &["自动检测", "始终启用", "禁用"],
                    ),
                    i("timeout_seconds", "超时（秒）", "范围 1–300。", 30, 1, 300),
                ],
            ),
            sec(
                "格式化与检查",
                "配置保存时格式化与诊断输出。",
                vec![
                    b(
                        "format_on_save",
                        "保存时格式化",
                        "保存文件时运行格式化工具。",
                        false,
                    ),
                    c(
                        "severity",
                        "问题显示级别",
                        "选择最低显示严重级别。",
                        "警告",
                        &["提示", "警告", "错误"],
                    ),
                ],
            ),
        ];
    }
    // 其他未知叶页（保持真实控件集与持久化）：按标题说明所属区域。
    let _ = (title, parent, root);
    vec![sec(
        "常规",
        "配置此设置页的启用状态与默认行为。",
        vec![
            b(
                "enabled",
                "启用此功能",
                "关闭后 IDE 不主动运行相关功能。",
                true,
            ),
            c(
                "mode",
                "模式",
                "选择默认运行模式。",
                "自动检测",
                ON_OFF_AUTO,
            ),
            i("timeout_seconds", "超时（秒）", "范围 1–600。", 30, 1, 600),
        ],
    )]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn fallback_generic_pages_are_frozen_and_unknown_pages_stay_empty() {
        let fallback = FALLBACK_GENERIC_PAGES
            .iter()
            .map(|id| (*id).to_string())
            .collect::<BTreeSet<_>>();
        let mut expected_fallback = BTreeSet::new();
        for page in crate::settings::builtin::registered_ide_pages() {
            let Some(factory) = page.descriptor.kind.factory_key() else {
                continue;
            };
            if factory != crate::settings::builtin::GENERIC_PAGE_FACTORY_KEY {
                continue;
            }
            let id = page.descriptor.id.as_str();
            if super::super::fixture_specs::fixture_spec(id).is_none() {
                assert!(
                    fallback.contains(id),
                    "核心 generic 页 {id} 缺少显式规格且未登记在 FALLBACK_GENERIC_PAGES"
                );
                expected_fallback.insert(id.to_string());
            }
        }
        assert_eq!(
            fallback, expected_fallback,
            "FALLBACK_GENERIC_PAGES 必须与真正缺少显式规格的核心 generic 页集合一致"
        );
        assert_eq!(fallback.len(), 16);
        assert!(
            page_spec("vendor.unknown", "未知页", "", "").is_empty(),
            "未知 generic 页不得再即时编造通用选项"
        );
    }
}
