//! 状态栏 widget 管理器（UIF-6）：工厂注册/注销、上下文刷新、用户显隐/持久化、
//! 实例创建与释放、按侧别/顺序输出快照。

use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::status_bar::{STATUS_BAR_WIDGET_EP, StatusBarSide};
use keyide_platform::ui::status_bar::StatusBarWidgetFactoryDescriptor;

use super::{
    DescriptorStatusBarWidgetFactory, LegacyStatusBarWidgetFactory, StatusBarContext,
    StatusBarWidgetFactory, StatusBarWidgetInstance, StatusBarWidgetModel,
    application_factory_descriptors,
};

struct RegisteredFactory {
    factory: Rc<dyn StatusBarWidgetFactory>,
    seq: usize,
}

struct ActiveWidget {
    factory: Rc<dyn StatusBarWidgetFactory>,
    instance: Rc<dyn StatusBarWidgetInstance>,
    seq: usize,
}

/// widget 显隐状态持久化契约（产品用 `SettingsStore` 等实现）。
pub trait StatusBarWidgetPersistence {
    fn load(&self) -> BTreeMap<String, bool>;
    fn save(&self, state: &BTreeMap<String, bool>);
}

/// 可序列化/可比较的管理器显隐快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusBarWidgetsManagerSnapshot {
    pub user_enabled: BTreeMap<String, bool>,
}

/// 状态栏 widget 管理器（对应 IntelliJ `StatusBarWidgetsManager`）。
pub struct StatusBarWidgetsManager {
    factories: BTreeMap<String, RegisteredFactory>,
    next_seq: usize,
    user_enabled: BTreeMap<String, bool>,
    active: BTreeMap<String, ActiveWidget>,
    last_context: Option<StatusBarContext>,
}

impl Default for StatusBarWidgetsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusBarWidgetsManager {
    pub fn new() -> Self {
        Self {
            factories: BTreeMap::new(),
            next_seq: 0,
            user_enabled: BTreeMap::new(),
            active: BTreeMap::new(),
            last_context: None,
        }
    }

    /// 注册工厂；空 id 或重复 id 返回 `false`。
    pub fn register_factory(&mut self, factory: Rc<dyn StatusBarWidgetFactory>) -> bool {
        let id = factory.id().to_string();
        if id.trim().is_empty() || self.factories.contains_key(&id) {
            return false;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.factories
            .insert(id, RegisteredFactory { factory, seq });
        true
    }

    /// 注册 EP 描述符工厂（校验失败返回错误）。
    pub fn register_descriptor(
        &mut self,
        descriptor: StatusBarWidgetFactoryDescriptor,
    ) -> Result<bool, String> {
        descriptor.validate()?;
        Ok(self.register_factory(Rc::new(DescriptorStatusBarWidgetFactory::new(descriptor))))
    }

    /// 注册旧 `StatusBarWidget`（兼容适配）。
    pub fn register_legacy_widget(
        &mut self,
        widget: keyide_platform::status_bar::StatusBarWidget,
    ) -> bool {
        self.register_factory(Rc::new(LegacyStatusBarWidgetFactory::new(widget)))
    }

    /// 从应用扩展点注册全部工厂：新 `keyide.statusBarWidgetFactory` + 旧 `keyide.statusBar.widget`。
    /// 返回注册失败信息（描述符校验失败/重复 id）。
    pub fn register_application(&mut self, application: &Application) -> Vec<String> {
        let mut failures = Vec::new();
        for descriptor in application_factory_descriptors(application) {
            if let Err(error) = self.register_descriptor(descriptor) {
                failures.push(error);
            }
        }
        for entry in application.extensions().items(&STATUS_BAR_WIDGET_EP) {
            if !self.register_legacy_widget((*entry.value).clone()) {
                failures.push(format!("状态栏 widget 重复或无效: {}", entry.value.id));
            }
        }
        failures
    }

    /// 注销工厂并释放其活动实例。
    pub fn unregister_factory(&mut self, id: &str) -> bool {
        if let Some(active) = self.active.remove(id) {
            active.factory.dispose_widget(&active.instance);
        }
        self.user_enabled.remove(id);
        self.factories.remove(id).is_some()
    }

    pub fn factory_ids(&self) -> Vec<String> {
        self.factories.keys().cloned().collect()
    }

    pub fn has_factory(&self, id: &str) -> bool {
        self.factories.contains_key(id)
    }

    /// 默认是否启用（由工厂 `visible_by_default` 决定）。
    pub fn default_enabled(&self, id: &str) -> bool {
        self.factories
            .get(id)
            .is_some_and(|registered| registered.factory.visible_by_default())
    }

    /// 当前是否启用（用户显隐覆盖优先）。
    pub fn is_enabled(&self, id: &str) -> bool {
        if let Some(enabled) = self.user_enabled.get(id) {
            return *enabled;
        }
        self.default_enabled(id)
    }

    /// 用户切换显隐；未知工厂返回 `false`。立即释放被禁用的活动实例。
    pub fn set_user_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if !self.factories.contains_key(id) {
            return false;
        }
        let before = self.is_enabled(id);
        self.user_enabled.insert(id.to_string(), enabled);
        if !enabled && let Some(active) = self.active.remove(id) {
            active.factory.dispose_widget(&active.instance);
        }
        if enabled && let Some(context) = self.last_context.clone() {
            self.update(&context);
        }
        before != enabled
    }

    /// 清除所有用户覆盖，恢复默认显隐（并释放活动实例等待下一次刷新重建）。
    pub fn reset_defaults(&mut self) {
        self.user_enabled.clear();
        self.dispose_all();
    }

    /// 保存用户显隐覆盖。
    pub fn snapshot(&self) -> StatusBarWidgetsManagerSnapshot {
        StatusBarWidgetsManagerSnapshot {
            user_enabled: self.user_enabled.clone(),
        }
    }

    /// 恢复用户显隐覆盖。
    pub fn restore(&mut self, snapshot: &StatusBarWidgetsManagerSnapshot) {
        self.user_enabled = snapshot.user_enabled.clone();
        let disabled: Vec<String> = self
            .active
            .keys()
            .filter(|id| !self.is_enabled(id))
            .cloned()
            .collect();
        for id in disabled {
            if let Some(active) = self.active.remove(&id) {
                active.factory.dispose_widget(&active.instance);
            }
        }
    }

    pub fn save_to(&self, persistence: &dyn StatusBarWidgetPersistence) {
        persistence.save(&self.user_enabled);
    }

    pub fn load_from(&mut self, persistence: &dyn StatusBarWidgetPersistence) {
        self.user_enabled = persistence.load();
    }

    pub fn last_context(&self) -> Option<&StatusBarContext> {
        self.last_context.as_ref()
    }

    /// 按当前上下文刷新活动实例：创建新可用项、释放不可用/被禁用项；
    /// 编辑器类 widget 在活动文件变化时重建。
    pub fn update(&mut self, context: &StatusBarContext) {
        let previous_editor = self
            .last_context
            .as_ref()
            .and_then(|last| last.editor_file.clone());
        let editor_changed = previous_editor != context.editor_file;

        let desired: Vec<String> = self
            .factories
            .iter()
            .filter(|(id, registered)| {
                self.is_enabled(id)
                    && registered.factory.is_available(context)
                    && registered.factory.can_be_enabled_on(&context.project_type)
            })
            .map(|(id, _)| id.clone())
            .collect();

        // 释放不再需要或需要重建的实例。
        let stale: Vec<String> = self
            .active
            .iter()
            .filter(|(id, active)| {
                !desired.contains(id) || (editor_changed && active.factory.editor_based())
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            if let Some(active) = self.active.remove(&id) {
                active.factory.dispose_widget(&active.instance);
            }
        }

        for id in desired {
            if self.active.contains_key(&id) {
                continue;
            }
            let Some(registered) = self.factories.get(&id) else {
                continue;
            };
            let instance = registered.factory.create_widget(context);
            self.active.insert(
                id,
                ActiveWidget {
                    factory: Rc::clone(&registered.factory),
                    instance,
                    seq: registered.seq,
                },
            );
        }
        self.last_context = Some(context.clone());
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.active.contains_key(id)
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn active_widget(&self, id: &str) -> Option<Rc<dyn StatusBarWidgetInstance>> {
        self.active
            .get(id)
            .map(|active| Rc::clone(&active.instance))
    }

    /// 指定侧别的活动 widget 快照，按 (order, 注册顺序) 排序。
    pub fn widgets(&self, side: StatusBarSide) -> Vec<StatusBarWidgetModel> {
        let mut entries: Vec<(&String, &ActiveWidget)> = self
            .active
            .iter()
            .filter(|(_, active)| active.factory.side() == side)
            .collect();
        entries.sort_by_key(|(_, active)| (active.factory.order(), active.seq));
        entries
            .into_iter()
            .map(|(id, active)| StatusBarWidgetModel {
                id: id.clone(),
                display_name: active.instance.display_name(),
                text: active.instance.text(),
                tooltip: active.instance.tooltip(),
                icon: active.instance.icon(),
                command: active.instance.command(),
                side: active.factory.side(),
                order: active.factory.order(),
                editor_based: active.factory.editor_based(),
            })
            .collect()
    }

    /// 释放全部活动实例。
    pub fn dispose_all(&mut self) {
        let active = std::mem::take(&mut self.active);
        for (_, widget) in active {
            widget.factory.dispose_widget(&widget.instance);
        }
    }
}
