//! Configurable 提供者注册表与组合类型（G-2）：`ConfigurableProvider` 懒创建/释放生命周期、
//! `CompositeConfigurable` / `BoundCompositeConfigurable` / `BeanConfigurable` /
//! `TabbedConfigurable` / `SettingsEditorGroup`。
//!
//! 复用 `SettingsSession`/`Configurable` 契约与平台 typed settings 服务，不另造设置系统。

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use keyide_platform::serde::Serialize;
use keyide_platform::serde::de::DeserializeOwned;
use keyide_platform::settings::SettingsService;
use keyide_platform::settings::service::SettingKey;
use keyide_platform::ui::dialog::ValidationInfo;

use super::{Configurable, ConfigurableWrapper};

/// Configurable 提供者（对应 IntelliJ `ConfigurableProvider.createConfigurable()`）。
pub trait ConfigurableProvider {
    fn provider_id(&self) -> &str;
    fn configurable_id(&self) -> &str;
    /// 是否懒创建（默认：首次请求时创建）。
    fn lazy(&self) -> bool {
        true
    }
    fn create(&self) -> Rc<dyn Configurable>;
}

/// 闭包驱动的通用提供者（插件/产品页面注册时使用）。
pub struct FnConfigurableProvider {
    provider_id: String,
    configurable_id: String,
    lazy: bool,
    factory: Rc<dyn Fn() -> Rc<dyn Configurable>>,
}

impl FnConfigurableProvider {
    pub fn new(
        provider_id: impl Into<String>,
        configurable_id: impl Into<String>,
        factory: impl Fn() -> Rc<dyn Configurable> + 'static,
    ) -> Self {
        Self {
            provider_id: provider_id.into(),
            configurable_id: configurable_id.into(),
            lazy: true,
            factory: Rc::new(factory),
        }
    }

    pub fn lazy(mut self, lazy: bool) -> Self {
        self.lazy = lazy;
        self
    }
}

impl ConfigurableProvider for FnConfigurableProvider {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn configurable_id(&self) -> &str {
        &self.configurable_id
    }

    fn lazy(&self) -> bool {
        self.lazy
    }

    fn create(&self) -> Rc<dyn Configurable> {
        (self.factory)()
    }
}

/// 提供者生命周期计数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProviderLifecycleCounts {
    pub created: usize,
    pub released: usize,
    pub active: usize,
}

#[derive(Default)]
struct ProviderRegistryInner {
    providers: BTreeMap<String, Rc<dyn ConfigurableProvider>>,
    instances: BTreeMap<String, Rc<dyn Configurable>>,
    created: usize,
    released: usize,
}

/// Configurable 提供者实例注册表：按 configurable id 懒创建、缓存、释放。
#[derive(Clone, Default)]
pub struct ConfigurableProviderRegistry {
    inner: Rc<RefCell<ProviderRegistryInner>>,
}

impl ConfigurableProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, provider: Rc<dyn ConfigurableProvider>) -> Result<(), String> {
        if provider.provider_id().trim().is_empty() {
            return Err("ConfigurableProvider id 不能为空".to_string());
        }
        if provider.configurable_id().trim().is_empty() {
            return Err("ConfigurableProvider 缺少 configurable id".to_string());
        }
        let mut inner = self.inner.borrow_mut();
        let id = provider.configurable_id().to_string();
        if inner.providers.contains_key(&id) {
            return Err(format!("ConfigurableProvider 重复注册: {id}"));
        }
        inner.providers.insert(id, provider);
        Ok(())
    }

    pub fn unregister(&self, configurable_id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let removed_instance = inner.instances.remove(configurable_id);
        let removed_provider = inner.providers.remove(configurable_id).is_some();
        if let Some(instance) = removed_instance {
            instance.dispose_ui_resources();
            inner.released += 1;
        }
        removed_provider
    }

    pub fn provider_ids(&self) -> Vec<String> {
        self.inner.borrow().providers.keys().cloned().collect()
    }

    pub fn has_provider(&self, configurable_id: &str) -> bool {
        self.inner.borrow().providers.contains_key(configurable_id)
    }

    pub fn is_instantiated(&self, configurable_id: &str) -> bool {
        self.inner.borrow().instances.contains_key(configurable_id)
    }

    /// 获取 Configurable 实例：首次请求时按提供者工厂创建并缓存（懒创建）。
    pub fn configurable(&self, configurable_id: &str) -> Option<Rc<dyn Configurable>> {
        let provider = {
            let inner = self.inner.borrow();
            if let Some(instance) = inner.instances.get(configurable_id) {
                return Some(Rc::clone(instance));
            }
            Rc::clone(inner.providers.get(configurable_id)?)
        };
        let instance = provider.create();
        let mut inner = self.inner.borrow_mut();
        // 双检：创建期间可能有重入请求。
        if let Some(existing) = inner.instances.get(configurable_id) {
            return Some(Rc::clone(existing));
        }
        inner
            .instances
            .insert(configurable_id.to_string(), Rc::clone(&instance));
        inner.created += 1;
        Some(instance)
    }

    /// 释放实例（调用 `dispose_ui_resources`）；下次请求会重新创建。
    pub fn release(&self, configurable_id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(instance) = inner.instances.remove(configurable_id) else {
            return false;
        };
        instance.dispose_ui_resources();
        inner.released += 1;
        true
    }

    pub fn release_all(&self) -> usize {
        let ids: Vec<String> = self.inner.borrow().instances.keys().cloned().collect();
        ids.into_iter().filter(|id| self.release(id)).count()
    }

    pub fn lifecycle_counts(&self) -> ProviderLifecycleCounts {
        let inner = self.inner.borrow();
        ProviderLifecycleCounts {
            created: inner.created,
            released: inner.released,
            active: inner.instances.len(),
        }
    }

    /// 以给定 ID 包装后放入 `SettingsSession`（真实设置窗口路径）。
    pub fn wrapper(&self, configurable_id: &str) -> Option<ConfigurableWrapper> {
        self.configurable(configurable_id)
            .map(|configurable| ConfigurableWrapper::new(configurable_id, configurable))
    }
}

/// 组合 Configurable：多个子 Configurable 按顺序校验/应用/重置/释放。
pub struct CompositeConfigurable {
    pub id: String,
    pub title: String,
    children: Vec<Rc<dyn Configurable>>,
}

impl CompositeConfigurable {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            children: Vec::new(),
        }
    }

    pub fn add_child(mut self, child: Rc<dyn Configurable>) -> Self {
        self.children.push(child);
        self
    }

    pub fn with_children(
        mut self,
        children: impl IntoIterator<Item = Rc<dyn Configurable>>,
    ) -> Self {
        self.children.extend(children);
        self
    }

    pub fn children(&self) -> &[Rc<dyn Configurable>] {
        &self.children
    }

    pub fn child(&self, index: usize) -> Option<Rc<dyn Configurable>> {
        self.children.get(index).cloned()
    }
}

impl Configurable for CompositeConfigurable {
    fn create_component(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let mut root = div().flex().flex_col().w_full();
        for child in &self.children {
            root = root.child(child.create_component(window, cx));
        }
        root.into_any_element()
    }

    fn is_modified(&self) -> bool {
        self.children.iter().any(|child| child.is_modified())
    }

    fn validate(&self) -> Option<ValidationInfo> {
        self.children.iter().find_map(|child| child.validate())
    }

    fn apply(&self) -> Result<(), ValidationInfo> {
        if let Some(error) = self.validate() {
            return Err(error);
        }
        for child in &self.children {
            child.apply()?;
        }
        Ok(())
    }

    fn reset(&self) {
        for child in &self.children {
            child.reset();
        }
    }

    fn dispose_ui_resources(&self) {
        for child in &self.children {
            child.dispose_ui_resources();
        }
    }

    fn display_name(&self) -> String {
        self.title.clone()
    }

    fn preferred_focused_component(&self) -> Option<String> {
        self.children
            .iter()
            .find_map(|child| child.preferred_focused_component())
    }
}

/// 绑定作用域与持久化 key 的组合页（`BoundCompositeConfigurable`）。
pub struct BoundCompositeConfigurable {
    pub composite: CompositeConfigurable,
    pub scope: keyide_platform::settings::SettingScope,
    pub persist_keys: Vec<String>,
}

impl BoundCompositeConfigurable {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        scope: keyide_platform::settings::SettingScope,
        children: impl IntoIterator<Item = Rc<dyn Configurable>>,
    ) -> Self {
        Self {
            composite: CompositeConfigurable::new(id, title).with_children(children),
            scope,
            persist_keys: Vec::new(),
        }
    }

    pub fn with_persist_keys(mut self, keys: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.persist_keys = keys.into_iter().map(Into::into).collect();
        self
    }

    pub fn persist_keys(&self) -> &[String] {
        &self.persist_keys
    }

    pub fn scope(&self) -> keyide_platform::settings::SettingScope {
        self.scope
    }
}

impl Configurable for BoundCompositeConfigurable {
    fn create_component(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.composite.create_component(window, cx)
    }

    fn is_modified(&self) -> bool {
        self.composite.is_modified()
    }

    fn validate(&self) -> Option<ValidationInfo> {
        self.composite.validate()
    }

    fn apply(&self) -> Result<(), ValidationInfo> {
        self.composite.apply()
    }

    fn reset(&self) {
        self.composite.reset();
    }

    fn dispose_ui_resources(&self) {
        self.composite.dispose_ui_resources();
    }

    fn display_name(&self) -> String {
        self.composite.display_name()
    }

    fn preferred_focused_component(&self) -> Option<String> {
        self.composite.preferred_focused_component()
    }
}

type BeanValidator<T> = Rc<dyn Fn(&T) -> Result<(), String>>;

/// 绑定 typed settings key 的单值 Configurable（`BeanConfigurable`）。
pub struct BeanConfigurable<T>
where
    T: Clone + PartialEq + 'static,
{
    pub id: String,
    pub title: String,
    pub key: SettingKey<T>,
    service: SettingsService,
    value: RefCell<T>,
    saved: RefCell<T>,
    validator: Option<BeanValidator<T>>,
}

impl<T> BeanConfigurable<T>
where
    T: Clone + PartialEq + Serialize + DeserializeOwned + 'static,
{
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        key: SettingKey<T>,
        service: SettingsService,
    ) -> Self {
        let loaded = service
            .get(&key)
            .unwrap_or_else(|_| key.default_value().clone());
        Self {
            id: id.into(),
            title: title.into(),
            key,
            service,
            value: RefCell::new(loaded.clone()),
            saved: RefCell::new(loaded),
            validator: None,
        }
    }

    pub fn with_validator(
        mut self,
        validator: impl Fn(&T) -> Result<(), String> + 'static,
    ) -> Self {
        self.validator = Some(Rc::new(validator));
        self
    }

    pub fn value(&self) -> T {
        self.value.borrow().clone()
    }

    pub fn saved_value(&self) -> T {
        self.saved.borrow().clone()
    }

    pub fn set_value(&self, value: T) {
        *self.value.borrow_mut() = value;
    }
}

impl<T> Configurable for BeanConfigurable<T>
where
    T: Clone + PartialEq + Serialize + DeserializeOwned + 'static,
{
    fn create_component(&self, _window: &mut Window, _cx: &mut App) -> AnyElement {
        // 实际渲染由通用设置页按字段类型构造控件；Bean 只承载持久化/校验/脏态。
        div().into_any_element()
    }

    fn is_modified(&self) -> bool {
        *self.value.borrow() != *self.saved.borrow()
    }

    fn validate(&self) -> Option<ValidationInfo> {
        let value = self.value.borrow();
        self.validator
            .as_ref()
            .and_then(|validator| validator(&value).err())
            .map(ValidationInfo::new)
    }

    fn apply(&self) -> Result<(), ValidationInfo> {
        if let Some(error) = self.validate() {
            return Err(error);
        }
        let value = self.value.borrow().clone();
        self.service
            .set(&self.key, value.clone())
            .map_err(|error| ValidationInfo::new(error.to_string()))?;
        *self.saved.borrow_mut() = value;
        Ok(())
    }

    fn reset(&self) {
        *self.value.borrow_mut() = self.saved.borrow().clone();
    }

    fn display_name(&self) -> String {
        self.title.clone()
    }
}

/// 标签页组合 Configurable（`TabbedConfigurable`）：各标签子页共同校验/应用/重置。
pub struct TabEntry {
    pub id: String,
    pub label: String,
    pub configurable: Rc<dyn Configurable>,
}

pub struct TabbedConfigurable {
    pub id: String,
    pub title: String,
    tabs: Vec<TabEntry>,
    active: Cell<usize>,
}

impl TabbedConfigurable {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            tabs: Vec::new(),
            active: Cell::new(0),
        }
    }

    pub fn add_tab(
        mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        configurable: Rc<dyn Configurable>,
    ) -> Self {
        self.tabs.push(TabEntry {
            id: id.into(),
            label: label.into(),
            configurable,
        });
        self
    }

    pub fn tabs(&self) -> &[TabEntry] {
        &self.tabs
    }

    pub fn active_index(&self) -> usize {
        self.active.get()
    }

    pub fn active_tab(&self) -> Option<&TabEntry> {
        self.tabs.get(self.active.get())
    }

    pub fn select(&self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.active.set(index);
            true
        } else {
            false
        }
    }

    pub fn select_by_id(&self, id: &str) -> bool {
        match self.tabs.iter().position(|tab| tab.id == id) {
            Some(index) => {
                self.active.set(index);
                true
            }
            None => false,
        }
    }
}

impl Configurable for TabbedConfigurable {
    fn create_component(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        match self.active_tab() {
            Some(tab) => tab.configurable.create_component(window, cx),
            None => div().into_any_element(),
        }
    }

    fn is_modified(&self) -> bool {
        self.tabs.iter().any(|tab| tab.configurable.is_modified())
    }

    fn validate(&self) -> Option<ValidationInfo> {
        self.tabs.iter().find_map(|tab| tab.configurable.validate())
    }

    fn apply(&self) -> Result<(), ValidationInfo> {
        if let Some(error) = self.validate() {
            return Err(error);
        }
        for tab in &self.tabs {
            tab.configurable.apply()?;
        }
        Ok(())
    }

    fn reset(&self) {
        for tab in &self.tabs {
            tab.configurable.reset();
        }
    }

    fn dispose_ui_resources(&self) {
        for tab in &self.tabs {
            tab.configurable.dispose_ui_resources();
        }
    }

    fn display_name(&self) -> String {
        self.title.clone()
    }

    fn preferred_focused_component(&self) -> Option<String> {
        self.active_tab()
            .and_then(|tab| tab.configurable.preferred_focused_component())
    }
}

/// 设置编辑器分组（`SettingsEditorGroup`）：按 configurable id 选择活动页。
pub struct SettingsEditorGroup {
    pub editor_id: String,
    entries: Vec<(String, Rc<dyn Configurable>)>,
    active: Cell<Option<usize>>,
}

impl SettingsEditorGroup {
    pub fn new(editor_id: impl Into<String>) -> Self {
        Self {
            editor_id: editor_id.into(),
            entries: Vec::new(),
            active: Cell::new(None),
        }
    }

    pub fn add(&mut self, configurable_id: impl Into<String>, configurable: Rc<dyn Configurable>) {
        self.entries.push((configurable_id.into(), configurable));
    }

    pub fn ids(&self) -> Vec<&str> {
        self.entries.iter().map(|(id, _)| id.as_str()).collect()
    }

    pub fn select(&self, configurable_id: &str) -> bool {
        match self
            .entries
            .iter()
            .position(|(id, _)| id == configurable_id)
        {
            Some(index) => {
                self.active.set(Some(index));
                true
            }
            None => false,
        }
    }

    pub fn active_id(&self) -> Option<&str> {
        self.active
            .get()
            .and_then(|index| self.entries.get(index))
            .map(|(id, _)| id.as_str())
    }

    pub fn active_configurable(&self) -> Option<Rc<dyn Configurable>> {
        self.active
            .get()
            .and_then(|index| self.entries.get(index))
            .map(|(_, configurable)| Rc::clone(configurable))
    }

    pub fn apply_all(&self) -> Result<(), ValidationInfo> {
        for (_, configurable) in &self.entries {
            configurable.apply()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::settings::{SettingScope, SettingsStore};
    use std::cell::Cell as StdCell;

    struct ProbeConfigurable {
        name: String,
        modified: Cell<bool>,
        validated: StdCell<u32>,
        applied: StdCell<u32>,
        reset_calls: StdCell<u32>,
        disposed: StdCell<u32>,
        fail_validate: bool,
        fail_apply: bool,
    }

    impl ProbeConfigurable {
        fn new(name: &str) -> Rc<Self> {
            Rc::new(Self {
                name: name.to_string(),
                modified: Cell::new(false),
                validated: StdCell::new(0),
                applied: StdCell::new(0),
                reset_calls: StdCell::new(0),
                disposed: StdCell::new(0),
                fail_validate: false,
                fail_apply: false,
            })
        }

        fn failing(name: &str) -> Rc<Self> {
            Rc::new(Self {
                name: name.to_string(),
                modified: Cell::new(false),
                validated: StdCell::new(0),
                applied: StdCell::new(0),
                reset_calls: StdCell::new(0),
                disposed: StdCell::new(0),
                fail_validate: true,
                fail_apply: false,
            })
        }
    }

    impl Configurable for ProbeConfigurable {
        fn is_modified(&self) -> bool {
            self.modified.get()
        }

        fn validate(&self) -> Option<ValidationInfo> {
            self.validated.set(self.validated.get() + 1);
            if self.fail_validate {
                Some(ValidationInfo::new(format!("{} 校验失败", self.name)))
            } else {
                None
            }
        }

        fn apply(&self) -> Result<(), ValidationInfo> {
            self.applied.set(self.applied.get() + 1);
            if self.fail_apply {
                return Err(ValidationInfo::new(format!("{} 应用失败", self.name)));
            }
            self.modified.set(false);
            Ok(())
        }

        fn reset(&self) {
            self.reset_calls.set(self.reset_calls.get() + 1);
            self.modified.set(false);
        }

        fn dispose_ui_resources(&self) {
            self.disposed.set(self.disposed.get() + 1);
        }

        fn display_name(&self) -> String {
            self.name.clone()
        }
    }

    #[test]
    fn provider_registry_lazily_creates_caches_releases_and_recreates() {
        let registry = ConfigurableProviderRegistry::new();
        let created = Rc::new(StdCell::new(0u32));
        let created_clone = Rc::clone(&created);
        let instances: Rc<RefCell<Vec<Rc<ProbeConfigurable>>>> = Rc::new(RefCell::new(Vec::new()));
        let instances_clone = Rc::clone(&instances);
        let provider = Rc::new(FnConfigurableProvider::new(
            "probe-provider",
            "probe.page",
            move || {
                created_clone.set(created_clone.get() + 1);
                let instance = ProbeConfigurable::new("probe");
                instances_clone.borrow_mut().push(Rc::clone(&instance));
                instance
            },
        ));
        assert!(registry.register(provider.clone()).is_ok());
        assert!(
            registry.register(provider).is_err(),
            "重复 configurable id 拒绝"
        );
        assert_eq!(registry.provider_ids(), vec!["probe.page".to_string()]);
        assert!(!registry.is_instantiated("probe.page"));
        assert_eq!(created.get(), 0, "懒创建：未请求不实例化");
        assert_eq!(
            registry.lifecycle_counts(),
            ProviderLifecycleCounts {
                created: 0,
                released: 0,
                active: 0
            }
        );

        let first = registry.configurable("probe.page").expect("首次创建");
        let second = registry.configurable("probe.page").expect("缓存命中");
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(created.get(), 1);
        assert!(registry.is_instantiated("probe.page"));
        assert_eq!(registry.lifecycle_counts().created, 1);
        assert_eq!(registry.lifecycle_counts().active, 1);

        assert!(registry.wrapper("probe.page").is_some());
        assert!(registry.release("probe.page"));
        assert!(!registry.release("probe.page"), "重复释放返回 false");
        assert_eq!(instances.borrow()[0].disposed.get(), 1);
        assert_eq!(registry.lifecycle_counts().released, 1);
        assert_eq!(registry.lifecycle_counts().active, 0);

        let recreated = registry.configurable("probe.page").expect("释放后可重建");
        assert_ne!(Rc::as_ptr(&first), Rc::as_ptr(&recreated));
        assert_eq!(created.get(), 2);
        assert_eq!(registry.release_all(), 1);
        assert!(registry.configurable("missing").is_none());
        assert!(registry.unregister("probe.page"));
        assert!(!registry.unregister("probe.page"));
        assert!(registry.configurable("probe.page").is_none());
    }

    #[test]
    fn composite_bound_and_tabbed_delegate_validation_apply_reset_dispose() {
        let a = ProbeConfigurable::new("a");
        let b = ProbeConfigurable::new("b");
        a.modified.set(true);
        let composite = CompositeConfigurable::new("comp", "组合页")
            .add_child(Rc::clone(&a) as Rc<dyn Configurable>)
            .add_child(Rc::clone(&b) as Rc<dyn Configurable>);
        assert_eq!(composite.children().len(), 2);
        assert!(composite.child(1).is_some());
        assert!(composite.child(5).is_none());
        assert_eq!(composite.display_name(), "组合页");
        assert!(composite.is_modified());
        assert!(composite.validate().is_none());
        composite.apply().expect("apply");
        assert!(!composite.is_modified());
        assert_eq!(a.applied.get(), 1);
        assert_eq!(b.applied.get(), 1);
        composite.reset();
        assert_eq!(a.reset_calls.get(), 1);
        composite.dispose_ui_resources();
        assert_eq!(a.disposed.get(), 1);
        assert_eq!(b.disposed.get(), 1);

        // 校验失败阻止任何子项 apply
        let failing = ProbeConfigurable::failing("bad");
        let ok = ProbeConfigurable::new("ok");
        let composite_fail = CompositeConfigurable::new("bad-comp", "失败页").with_children([
            Rc::clone(&failing) as Rc<dyn Configurable>,
            Rc::clone(&ok) as Rc<dyn Configurable>,
        ]);
        let error = composite_fail.apply().unwrap_err();
        assert!(error.message.contains("校验失败"));
        assert_eq!(ok.applied.get(), 0);

        let bound = BoundCompositeConfigurable::new(
            "bound",
            "绑定页",
            SettingScope::Project,
            [Rc::clone(&ok) as Rc<dyn Configurable>],
        )
        .with_persist_keys(["a.b", "c.d"]);
        assert_eq!(bound.scope(), SettingScope::Project);
        assert_eq!(
            bound.persist_keys(),
            &["a.b".to_string(), "c.d".to_string()]
        );
        assert_eq!(bound.display_name(), "绑定页");
        bound.apply().expect("bound apply");
        assert_eq!(ok.applied.get(), 1);

        let tab_a = ProbeConfigurable::new("tab-a");
        let tab_b = ProbeConfigurable::new("tab-b");
        tab_b.modified.set(true);
        let tabbed = TabbedConfigurable::new("tabs", "标签页")
            .add_tab("a", "A", Rc::clone(&tab_a) as Rc<dyn Configurable>)
            .add_tab("b", "B", Rc::clone(&tab_b) as Rc<dyn Configurable>);
        assert_eq!(tabbed.active_index(), 0);
        assert_eq!(tabbed.active_tab().map(|tab| tab.id.as_str()), Some("a"));
        assert!(!tabbed.select(99));
        assert!(tabbed.select_by_id("b"));
        assert_eq!(tabbed.active_tab().map(|tab| tab.label.as_str()), Some("B"));
        assert!(!tabbed.select_by_id("missing"));
        assert!(tabbed.is_modified());
        tabbed.apply().expect("tabbed apply");
        assert_eq!(tab_a.applied.get(), 1);
        assert_eq!(tab_b.applied.get(), 1);
        tabbed.reset();
        assert_eq!(tab_b.reset_calls.get(), 1);
        tabbed.dispose_ui_resources();
        assert_eq!(tab_a.disposed.get(), 1);

        let mut group = SettingsEditorGroup::new("keymap.editor");
        group.add("page-a", Rc::clone(&tab_a) as Rc<dyn Configurable>);
        group.add("page-b", Rc::clone(&tab_b) as Rc<dyn Configurable>);
        assert_eq!(group.ids(), vec!["page-a", "page-b"]);
        assert!(group.active_id().is_none());
        assert!(group.select("page-b"));
        assert_eq!(group.active_id(), Some("page-b"));
        assert!(!group.select("nope"));
        assert!(group.active_configurable().is_some());
        group.apply_all().expect("group apply");
    }

    #[test]
    fn bean_configurable_persists_validates_resets_and_disposes_through_settings() {
        let dir = std::env::temp_dir().join(format!("keyide-ui-bean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let service = SettingsService::new();
        service.attach_store(SettingScope::Application, SettingsStore::new(dir.clone()));
        let key: SettingKey<i64> = SettingKey::new(
            "test.bean.port",
            "bean-test",
            SettingScope::Application,
            8080,
        );
        service.register(&key).expect("注册 typed key");
        let bean = BeanConfigurable::new("bean.port", "端口设置", key, service.clone())
            .with_validator(|value| {
                if (1..=65535).contains(value) {
                    Ok(())
                } else {
                    Err("端口范围 1..=65535".to_string())
                }
            });
        assert_eq!(bean.display_name(), "端口设置");
        assert_eq!(bean.value(), 8080);
        assert!(!bean.is_modified());

        bean.set_value(0);
        assert!(bean.is_modified());
        let error = bean.apply().unwrap_err();
        assert_eq!(error.message, "端口范围 1..=65535");
        bean.reset();
        assert_eq!(bean.value(), 8080);
        assert!(!bean.is_modified());

        bean.set_value(9090);
        bean.apply().expect("合法值写盘");
        assert!(!bean.is_modified());
        assert_eq!(bean.saved_value(), 9090);
        // 重新从 settings 读取
        let reloaded = BeanConfigurable::new(
            "bean.port",
            "端口设置",
            SettingKey::new(
                "test.bean.port",
                "bean-test",
                SettingScope::Application,
                1_i64,
            ),
            service.clone(),
        );
        // 新 key 定义默认值不同但同名已注册，读取走已注册定义默认 8080 → 落盘 9090
        assert_eq!(reloaded.value(), 9090);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
