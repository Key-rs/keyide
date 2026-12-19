//! 产品组合根注入的宿主钩子（F-10）：通用层只认识钩子形状，不引用具体产品类型。

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{App, Global, Window};

use crate::runtime::workspace::WorkspaceSession;

/// 面板服务安装钩子（产品注入树面板等投影服务）。
pub type PanelServicesInstaller = Rc<dyn Fn(&mut App, &WorkspaceSession)>;
/// 应用级无参钩子（入口菜单安装、面板工厂登记等）。
pub type AppHook = Rc<dyn Fn(&mut App)>;
/// 本地历史窗口打开钩子（产品注入对话框实现）。
pub type LocalHistoryOpener = Rc<dyn Fn(Option<PathBuf>, &mut Window, &mut App)>;
/// 只读健康检查钩子。
pub type HealthCheckHook = Rc<dyn Fn(&App)>;

/// 产品提供的运行时与启动钩子；未安装时调用方显式走中性降级。
pub struct ProductHooks {
    pub install_panel_services: PanelServicesInstaller,
    pub install_settings_entry_menu: AppHook,
    pub register_panel_factories: AppHook,
    pub local_history_open: LocalHistoryOpener,
    pub health_check: HealthCheckHook,
}

struct ProductHooksState(Option<Rc<ProductHooks>>);

impl Global for ProductHooksState {}

/// 安装产品钩子（组合根在启动阶段调用；覆盖已有实现）。
pub fn install_product_hooks(cx: &mut App, hooks: ProductHooks) {
    cx.set_global(ProductHooksState(Some(Rc::new(hooks))));
}

/// 当前产品钩子；未安装返回 `None`。
pub fn product_hooks(cx: &App) -> Option<Rc<ProductHooks>> {
    cx.try_global::<ProductHooksState>()
        .and_then(|state| state.0.clone())
}

/// 调用产品本地历史窗口打开钩子；未安装返回 `false`。
pub fn open_local_history(cx: &mut App, file: Option<PathBuf>, window: &mut Window) -> bool {
    let Some(hooks) = product_hooks(cx) else {
        return false;
    };
    (hooks.local_history_open)(file, window, cx);
    true
}
