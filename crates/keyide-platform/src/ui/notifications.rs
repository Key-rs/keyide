//! 通知框架契约（UIF-6）：`NotificationGroupDescriptor` / `NotificationGroupManager` 与
//! `keyide.notificationGroup` 扩展点。
//!
//! 对应 IntelliJ `NotificationGroup`/`NotificationGroupManager` 的声明式部分；
//! 平台 `crate::notifications::NotificationService` 继续承载发布/去重/历史/静音/动作事件流，
//! 并通过描述符扩展显示类型/分组动作/权重。旧 `keyide.notification.group` EP 兼容保留。

use std::collections::BTreeMap;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::notifications::{
    NOTIFICATION_GROUP_EP, NotificationAction, NotificationGroup, NotificationGroupId,
};
use crate::plugin::PluginHost;

/// 通知显示类型（对应 IntelliJ `NotificationDisplayType`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NotificationDisplayType {
    /// 普通气泡（自动消失）。
    #[default]
    Balloon,
    /// 粘性气泡（需手动关闭）。
    StickyBalloon,
    /// 仅进入工具窗/通知中心。
    ToolWindow,
    /// 仅记录日志/历史，不弹气泡。
    LogOnly,
    /// 不显示（仅服务端记录）。
    None,
}

impl NotificationDisplayType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Balloon => "balloon",
            Self::StickyBalloon => "stickyBalloon",
            Self::ToolWindow => "toolWindow",
            Self::LogOnly => "logOnly",
            Self::None => "none",
        }
    }

    pub fn allows_balloon(self) -> bool {
        matches!(self, Self::Balloon | Self::StickyBalloon)
    }

    pub fn is_sticky(self) -> bool {
        self == Self::StickyBalloon
    }
}

/// 通知分组描述符（`<notificationGroup>` 等价）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationGroupDescriptor {
    pub id: NotificationGroupId,
    pub display_name: String,
    pub display_type: NotificationDisplayType,
    pub bundle: Option<String>,
    pub key: Option<String>,
    /// 分组级默认动作（通知中心/设置页可展示）。
    pub actions: Vec<NotificationAction>,
    /// 排序权重（升序展示）。
    pub weight: i32,
    pub muted_by_default: bool,
}

impl NotificationGroupDescriptor {
    pub fn new(id: impl Into<NotificationGroupId>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            display_type: NotificationDisplayType::Balloon,
            bundle: None,
            key: None,
            actions: Vec::new(),
            weight: 0,
            muted_by_default: false,
        }
    }

    pub fn with_display_type(mut self, display_type: NotificationDisplayType) -> Self {
        self.display_type = display_type;
        self
    }

    pub fn with_bundle(mut self, bundle: impl Into<String>) -> Self {
        self.bundle = Some(bundle.into());
        self
    }

    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn with_action(mut self, action: NotificationAction) -> Self {
        self.actions.push(action);
        self
    }

    pub fn with_actions(mut self, actions: impl IntoIterator<Item = NotificationAction>) -> Self {
        self.actions.extend(actions);
        self
    }

    pub fn with_weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }

    pub fn muted_by_default(mut self) -> Self {
        self.muted_by_default = true;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.as_str().trim().is_empty() {
            return Err("NotificationGroupDescriptor id 不能为空".to_string());
        }
        if self.display_name.trim().is_empty() {
            return Err(format!(
                "NotificationGroupDescriptor {} 的 displayName 不能为空",
                self.id
            ));
        }
        for action in &self.actions {
            if action.id.trim().is_empty() || action.label.trim().is_empty() {
                return Err(format!(
                    "NotificationGroupDescriptor {} 的动作 id/label 不能为空",
                    self.id
                ));
            }
        }
        Ok(())
    }

    pub fn to_group(&self) -> NotificationGroup {
        NotificationGroup::new(self.id.clone(), self.display_name.clone())
    }
}

/// 通知分组扩展点（`keyide.notificationGroup`）。
pub const NOTIFICATION_GROUP_DESCRIPTOR_EP: ExtensionPoint<NotificationGroupDescriptor> =
    ExtensionPoint::new("keyide.notificationGroup", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application
        .extensions()
        .declare(&NOTIFICATION_GROUP_DESCRIPTOR_EP)
}

pub fn contribute_group_descriptor(
    host: &mut PluginHost<'_>,
    descriptor: NotificationGroupDescriptor,
) {
    let order = descriptor.weight;
    host.register_extension(&NOTIFICATION_GROUP_DESCRIPTOR_EP, order, descriptor);
}

/// 平台内置分组的默认描述符（与 `crate::notifications::builtin_groups` 对应）。
pub fn builtin_group_descriptors() -> Vec<NotificationGroupDescriptor> {
    crate::notifications::builtin_groups()
        .into_iter()
        .map(|group| {
            let weight = builtin_weight(group.id.as_str());
            NotificationGroupDescriptor::new(group.id, group.display_name)
                .with_display_type(NotificationDisplayType::Balloon)
                .with_weight(weight)
        })
        .collect()
}

fn builtin_weight(id: &str) -> i32 {
    match id {
        crate::notifications::GENERAL_GROUP => 0,
        crate::notifications::WORKSPACE_GROUP => 10,
        crate::notifications::LANGUAGE_GROUP => 20,
        crate::notifications::RUN_GROUP => 30,
        crate::notifications::DEBUG_GROUP => 40,
        crate::notifications::TEST_GROUP => 50,
        crate::notifications::BUILD_GROUP => 60,
        crate::notifications::VCS_GROUP => 70,
        crate::notifications::INDEX_GROUP => 80,
        crate::notifications::PLUGIN_GROUP => 90,
        _ => 100,
    }
}

/// 通知分组管理器（中性注册表）：内置描述符 + 新旧 EP 贡献，可写入 `NotificationService`。
#[derive(Clone, Debug, Default)]
pub struct NotificationGroupManager {
    descriptors: BTreeMap<NotificationGroupId, NotificationGroupDescriptor>,
}

impl NotificationGroupManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// 仅内置描述符。
    pub fn builtin() -> Self {
        let mut manager = Self::new();
        for descriptor in builtin_group_descriptors() {
            let _ = manager.register(descriptor);
        }
        manager
    }

    /// 从应用扩展点构建：新 `keyide.notificationGroup` + 旧 `keyide.notification.group`。
    pub fn from_application(application: &Application) -> (Self, Vec<String>) {
        let mut manager = Self::builtin();
        let mut failures = Vec::new();
        for entry in application
            .extensions()
            .items(&NOTIFICATION_GROUP_DESCRIPTOR_EP)
        {
            if let Err(error) = manager.register((*entry.value).clone()) {
                failures.push(format!(
                    "插件 {} 通知分组描述符 {} 注册失败: {error}",
                    entry.plugin.0, entry.value.id
                ));
            }
        }
        for entry in application.extensions().items(&NOTIFICATION_GROUP_EP) {
            if let Err(error) = manager.register_legacy((*entry.value).clone()) {
                failures.push(format!(
                    "插件 {} 通知分组 {} 注册失败: {error}",
                    entry.plugin.0, entry.value.id
                ));
            }
        }
        (manager, failures)
    }

    /// 注册描述符；已存在 id 且描述符完全相同时幂等成功，不同描述符覆盖（EP 可细化内置组）。
    pub fn register(&mut self, descriptor: NotificationGroupDescriptor) -> Result<bool, String> {
        descriptor.validate()?;
        let changed = self
            .descriptors
            .get(&descriptor.id)
            .is_none_or(|existing| existing != &descriptor);
        self.descriptors.insert(descriptor.id.clone(), descriptor);
        Ok(changed)
    }

    /// 旧 `NotificationGroup` 注册：若已有同 id 描述符则保留，否则建立默认 Balloon 描述符。
    pub fn register_legacy(&mut self, group: NotificationGroup) -> Result<bool, String> {
        if group.id.as_str().trim().is_empty() || group.display_name.trim().is_empty() {
            return Err("通知分组 id/显示名不能为空".to_string());
        }
        if self.descriptors.contains_key(&group.id) {
            return Ok(false);
        }
        let descriptor =
            NotificationGroupDescriptor::new(group.id.clone(), group.display_name.clone());
        self.register(descriptor)?;
        Ok(true)
    }

    pub fn descriptor(&self, id: &NotificationGroupId) -> Option<&NotificationGroupDescriptor> {
        self.descriptors.get(id)
    }

    pub fn descriptor_by_id(&self, id: &str) -> Option<&NotificationGroupDescriptor> {
        self.descriptors.get(&NotificationGroupId::new(id))
    }

    /// 按权重升序、id 次序排列的描述符。
    pub fn descriptors(&self) -> Vec<&NotificationGroupDescriptor> {
        let mut entries: Vec<_> = self.descriptors.values().collect();
        entries.sort_by(|a, b| {
            a.weight
                .cmp(&b.weight)
                .then_with(|| a.id.as_str().cmp(b.id.as_str()))
        });
        entries
    }

    pub fn len(&self) -> usize {
        self.descriptors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
    }

    /// 将描述符写入 `NotificationService`（分组与元数据），返回失败信息。
    pub fn apply_to_service(
        &self,
        service: &crate::notifications::NotificationService,
    ) -> Vec<String> {
        let mut failures = Vec::new();
        for descriptor in self.descriptors.values() {
            if let Err(error) = service.register_group_descriptor(descriptor.clone()) {
                failures.push(format!(
                    "通知分组描述符 {} 写入服务失败: {error}",
                    descriptor.id
                ));
            }
        }
        failures
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notifications::{GENERAL_GROUP, LANGUAGE_GROUP, NotificationService};
    use crate::plugin::{Plugin, PluginDescriptor};

    struct NotificationGroupPlugin;

    impl Plugin for NotificationGroupPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("notification-group-plugin", "Notification Group", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_group_descriptor(
                host,
                NotificationGroupDescriptor::new("plugin.alert", "插件告警")
                    .with_display_type(NotificationDisplayType::StickyBalloon)
                    .with_bundle("messages.PluginBundle")
                    .with_key("group.plugin.alert")
                    .with_action(NotificationAction::new("ack", "确认"))
                    .with_weight(5)
                    .muted_by_default(),
            );
            contribute_group_descriptor(
                host,
                NotificationGroupDescriptor::new("plugin.log", "插件日志")
                    .with_display_type(NotificationDisplayType::LogOnly)
                    .with_weight(50),
            );
            crate::notifications::contribute_group(
                host,
                NotificationGroup::new("legacy.group", "旧分组"),
            );
            // 旧 EP 与新 EP 同 id：保留新描述符，不覆盖元数据。
            crate::notifications::contribute_group(
                host,
                NotificationGroup::new("plugin.alert", "旧告警"),
            );
        }
    }

    #[test]
    fn group_descriptors_merge_new_and_legacy_eps_into_service() {
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-platform-ui-notifications-{}",
            std::process::id()
        )));
        declare_extensions(&app).expect("声明通知组描述符 EP");
        crate::notifications::declare_extensions(&app).expect("声明旧通知 EP");
        assert!(declare_extensions(&app).is_err());
        let report = app.load_plugins(&[&NotificationGroupPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let (manager, failures) = NotificationGroupManager::from_application(&app);
        assert!(failures.is_empty(), "{failures:?}");
        assert!(manager.len() >= 12);
        let alert = manager.descriptor_by_id("plugin.alert").expect("新描述符");
        assert_eq!(alert.display_name, "插件告警");
        assert_eq!(alert.display_type, NotificationDisplayType::StickyBalloon);
        assert_eq!(alert.bundle.as_deref(), Some("messages.PluginBundle"));
        assert_eq!(alert.key.as_deref(), Some("group.plugin.alert"));
        assert_eq!(alert.actions.len(), 1);
        assert!(alert.muted_by_default);
        assert!(alert.display_type.allows_balloon());
        assert!(alert.display_type.is_sticky());
        let log = manager.descriptor_by_id("plugin.log").expect("日志组");
        assert_eq!(log.display_type, NotificationDisplayType::LogOnly);
        assert!(!log.display_type.allows_balloon());
        let legacy = manager.descriptor_by_id("legacy.group").expect("旧组");
        assert_eq!(legacy.display_name, "旧分组");
        assert_eq!(legacy.display_type, NotificationDisplayType::Balloon);
        let ids: Vec<_> = manager
            .descriptors()
            .iter()
            .map(|descriptor| descriptor.id.as_str().to_string())
            .collect();
        assert!(ids.contains(&GENERAL_GROUP.to_string()));
        assert!(ids.contains(&LANGUAGE_GROUP.to_string()));
        assert_eq!(ids.first().map(String::as_str), Some(GENERAL_GROUP));

        let service = NotificationService::new();
        assert!(manager.apply_to_service(&service).is_empty());
        assert_eq!(
            service
                .group_descriptor(&NotificationGroupId::new("plugin.alert"))
                .map(|descriptor| descriptor.display_type),
            Some(NotificationDisplayType::StickyBalloon)
        );
        assert!(
            service
                .group_descriptor(&NotificationGroupId::new("legacy.group"))
                .is_some()
        );
        assert!(
            service
                .group(&NotificationGroupId::new("legacy.group"))
                .is_some()
        );
        assert!(
            NotificationGroupDescriptor::new("", "x")
                .validate()
                .is_err()
        );
        assert!(
            NotificationGroupDescriptor::new("x", " ")
                .validate()
                .is_err()
        );
        assert!(
            NotificationGroupDescriptor::new("x", "X")
                .with_action(NotificationAction::new("", "确认"))
                .validate()
                .is_err()
        );
    }
}
