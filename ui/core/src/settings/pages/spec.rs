//! Typed option specifications for plugin-contributed generic settings pages.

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

pub(super) fn has_registered_page_spec(page_id: &str) -> bool {
    generic_page_spec_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains_key(page_id)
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
