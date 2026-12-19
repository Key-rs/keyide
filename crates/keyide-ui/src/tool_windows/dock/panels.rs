//! 停靠面板工厂解析与视图创建（F-6）：统一把 `Registry` 里的懒工厂实例化成 gpui-kit 面板。
//! 多窗口上下文由组合根通过 `PanelFactoryInvoker` 注入（没有注入时直接调用工厂）。

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::dock::{BasePanelView, register_panel};
use gpui_kit::{App, Global, ReadGlobal as _, Window};

use crate::panels::{PanelFactory, PanelName};
use crate::tool_windows::registry::Registry;

/// 面板工厂调用上下文注入点（组合根用来给工厂铺设本窗口会话全局）。
pub type PanelFactoryInvoker =
    Rc<dyn Fn(PanelFactory, &mut Window, &mut App) -> Arc<dyn BasePanelView>>;

struct PanelFactoryInvokerState(Option<PanelFactoryInvoker>);

impl Global for PanelFactoryInvokerState {}

pub fn install_panel_factory_invoker(cx: &mut App, invoker: PanelFactoryInvoker) {
    cx.set_global(PanelFactoryInvokerState(Some(invoker)));
}

/// 在宿主上下文里执行面板工厂；未安装宿主注入时直接调用。
pub fn create_panel(
    factory: &PanelFactory,
    window: &mut Window,
    cx: &mut App,
) -> Arc<dyn BasePanelView> {
    if let Some(invoker) = cx
        .try_global::<PanelFactoryInvokerState>()
        .and_then(|state| state.0.clone())
    {
        invoker(factory.clone(), window, cx)
    } else {
        factory(window, cx)
    }
}

/// 按名字造一块面板的带外观句柄；名字没注册就返回 `None`。
pub fn handle(
    name: PanelName,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<dyn BasePanelView>> {
    let factory = Registry::global(cx).find(name)?.factory.clone();
    Some(create_panel(&factory, window, cx))
}

/// 把注册表里的面板名登记给 gpui-kit 停靠区（存档恢复时按 `panel_name` 找回内容）。
pub fn register(cx: &mut App) {
    let entries: Vec<(PanelName, PanelFactory)> = Registry::global(cx)
        .tool_windows()
        .iter()
        .map(|contribution| (contribution.name, contribution.factory.clone()))
        .collect();
    for (name, factory) in entries {
        register_panel(cx, name.0, move |_, window, cx| {
            create_panel(&factory, window, cx)
        });
    }
}
