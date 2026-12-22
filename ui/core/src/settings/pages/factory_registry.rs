//! 外部设置页工厂注册表（编译期插件向通用设置壳注册页面模块）。
//!
//! 插件 crate 在 `Plugin::contribute` 中调用 [`register_page_factory`]；插件页描述符仍通过
//! 平台扩展点贡献，本注册表只负责把 `factory_key` 映射到页面模块构造器，避免产品包直接依赖
//! 插件页面实现。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::api::kit::{Context, Window};
use crate::settings::pages::SettingsPagesHost;
use crate::settings::ui::page_module::{PageInitContext, SettingsPageModule};

pub type SettingsPageFactory = Arc<
    dyn Fn(
            &mut Window,
            &mut Context<SettingsPagesHost>,
            &PageInitContext,
        ) -> Box<dyn SettingsPageModule<SettingsPagesHost>>
        + Send
        + Sync,
>;

fn registry() -> &'static Mutex<BTreeMap<String, SettingsPageFactory>> {
    static REGISTRY: OnceLock<Mutex<BTreeMap<String, SettingsPageFactory>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// 注册插件设置页工厂（同一 key 重复注册保持幂等覆盖）。
pub fn register_page_factory(key: impl Into<String>, factory: SettingsPageFactory) {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(key.into(), factory);
}

/// 当前已注册的全部页面工厂（测试/诊断）。
pub fn page_factories() -> Vec<SettingsPageFactory> {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .values()
        .cloned()
        .collect()
}

/// 按 factory key 取单个页面工厂（宿主按需懒实例化插件页）。
pub fn page_factory(key: &str) -> Option<SettingsPageFactory> {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(key)
        .cloned()
}
