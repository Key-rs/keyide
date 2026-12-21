//! 设置页工厂分发（SET-3）：通用壳只认识 `GroupOverview` / `SchemaForm` /
//! `Custom(factory_key)`；产品页与编译期插件通过工厂 key 注册/分发。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, Global, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};

use crate::design::Settings;
use crate::settings::ui::tree::{NodeKind, TreeNode};

/// 通用分组/父页总览工厂 key。
pub const GROUP_OVERVIEW_FACTORY_KEY: &str =
    keyide_platform::ui::settings::GROUP_OVERVIEW_FACTORY_KEY;
/// 通用 Schema 表单工厂 key（字段/选项/校验/重置/Apply/搜索）。
pub const SCHEMA_FORM_FACTORY_KEY: &str = keyide_platform::ui::settings::SCHEMA_FORM_FACTORY_KEY;

/// 页面工厂分类：统一壳只按这三种模式分发。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageFactoryMode {
    GroupOverview,
    SchemaForm,
    Custom(String),
}

/// 根据树节点判定页面工厂模式。
pub fn page_factory_mode(node: &TreeNode) -> PageFactoryMode {
    if node.kind == NodeKind::Group || node.has_children() {
        return PageFactoryMode::GroupOverview;
    }
    match node.factory_key.as_deref() {
        Some(GROUP_OVERVIEW_FACTORY_KEY) => PageFactoryMode::GroupOverview,
        Some(SCHEMA_FORM_FACTORY_KEY) => PageFactoryMode::SchemaForm,
        Some(key) if !key.is_empty() => PageFactoryMode::Custom(key.to_string()),
        _ => PageFactoryMode::Custom(String::new()),
    }
}

type NavigateFn = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// 页面工厂渲染上下文：提供通用导航等宿主能力。
#[derive(Clone)]
pub struct PageFactoryContext {
    navigate: NavigateFn,
}

impl PageFactoryContext {
    pub fn new(navigate: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        Self {
            navigate: Rc::new(navigate),
        }
    }

    pub fn navigate(&self, page_id: &str, window: &mut Window, cx: &mut App) {
        (self.navigate)(page_id, window, cx);
    }
}

/// 设置页渲染工厂契约：返回 `None` 视为程序错误（调用方不得显示占位卡片）。
pub trait SettingsPageFactory: 'static {
    fn render(
        &self,
        context: &PageFactoryContext,
        node: &TreeNode,
        style: &Settings,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement>;
}

/// 通用分组/父页总览工厂：标题说明 + 子页链接。
pub struct GroupOverview;

impl SettingsPageFactory for GroupOverview {
    fn render(
        &self,
        context: &PageFactoryContext,
        node: &TreeNode,
        s: &Settings,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyElement> {
        // VCS hub 等 ConfigurableGroup 总览实测：链接列缩进 24px、行高 16px、行距 5px（行距 21px）。
        let mut links = div().flex().flex_col().gap(px(5.)).pl(px(24.)).w_full();
        for child in &node.children {
            let child_id = child.id.clone();
            let navigate_context = context.clone();
            links = links.child(
                div()
                    .id(gpui_kit::SharedString::from(format!(
                        "settings-link-{}",
                        child.id
                    )))
                    .aria_label(child.title.clone())
                    .test_support()
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.link)
                    .cursor_pointer()
                    .hover(|style| style.text_color(s.link_hover))
                    .on_click(move |_: &ClickEvent, window, cx| {
                        navigate_context.navigate(&child_id, window, cx);
                    })
                    .child(child.title.clone()),
            );
        }
        Some(
            div()
                .id(gpui_kit::SharedString::from(format!(
                    "settings-overview-{}",
                    node.id
                )))
                .test_support()
                .flex()
                .flex_col()
                .gap(px(12.))
                .w_full()
                .max_w(px(760.))
                .child(
                    div()
                        .id("settings-overview-description")
                        .aria_label(node.description.clone())
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(node.description.clone()),
                )
                .child(
                    div()
                        .id("settings-overview-links")
                        .flex()
                        .flex_col()
                        .child(links),
                )
                .into_any_element(),
        )
    }
}

/// 自定义页面工厂注册表（编译期插件/宿主扩展钩子）。
#[derive(Default)]
pub struct SettingsPageFactoryRegistry {
    factories: BTreeMap<String, Rc<dyn SettingsPageFactory>>,
}

impl SettingsPageFactoryRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        factory_key: impl Into<String>,
        factory: Rc<dyn SettingsPageFactory>,
    ) -> Option<Rc<dyn SettingsPageFactory>> {
        self.factories.insert(factory_key.into(), factory)
    }

    pub fn unregister(&mut self, factory_key: &str) -> Option<Rc<dyn SettingsPageFactory>> {
        self.factories.remove(factory_key)
    }

    pub fn get(&self, factory_key: &str) -> Option<Rc<dyn SettingsPageFactory>> {
        self.factories.get(factory_key).cloned()
    }

    pub fn contains_key(&self, factory_key: &str) -> bool {
        self.factories.contains_key(factory_key)
    }

    pub fn keys(&self) -> Vec<String> {
        self.factories.keys().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.factories.len()
    }

    pub fn is_empty(&self) -> bool {
        self.factories.is_empty()
    }
}

struct GlobalSettingsPageFactories(RefCell<SettingsPageFactoryRegistry>);

impl Global for GlobalSettingsPageFactories {}

/// 注册编译期自定义页面工厂（同 key 覆盖旧工厂并返回被替换项）。
pub fn install_settings_page_factory(
    cx: &mut App,
    factory_key: impl Into<String>,
    factory: Rc<dyn SettingsPageFactory>,
) -> Option<Rc<dyn SettingsPageFactory>> {
    let factory_key = factory_key.into();
    if cx.try_global::<GlobalSettingsPageFactories>().is_none() {
        cx.set_global(GlobalSettingsPageFactories(RefCell::new(
            SettingsPageFactoryRegistry::new(),
        )));
    }
    cx.try_global::<GlobalSettingsPageFactories>()
        .expect("已安装页面工厂全局表")
        .0
        .borrow_mut()
        .register(factory_key, factory)
}

pub fn uninstall_settings_page_factory(
    cx: &mut App,
    factory_key: &str,
) -> Option<Rc<dyn SettingsPageFactory>> {
    cx.try_global::<GlobalSettingsPageFactories>()
        .and_then(|global| global.0.borrow_mut().unregister(factory_key))
}

pub fn settings_page_factory(cx: &App, factory_key: &str) -> Option<Rc<dyn SettingsPageFactory>> {
    cx.try_global::<GlobalSettingsPageFactories>()
        .and_then(|global| global.0.borrow().get(factory_key))
}

pub fn settings_page_factory_keys(cx: &App) -> Vec<String> {
    cx.try_global::<GlobalSettingsPageFactories>()
        .map(|global| global.0.borrow().keys())
        .unwrap_or_default()
}

/// 清空全局自定义页面工厂（测试隔离用）。
pub fn clear_settings_page_factories(cx: &mut App) {
    if cx.try_global::<GlobalSettingsPageFactories>().is_some() {
        cx.try_global::<GlobalSettingsPageFactories>()
            .expect("已安装页面工厂全局表")
            .0
            .borrow_mut()
            .factories
            .clear();
    }
}
