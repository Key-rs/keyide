//! 通知分组注册表（UIF-6）：把新旧通知分组 EP 投影到平台 `NotificationService`。

use keyide_platform::application::Application;
use keyide_platform::notifications::NotificationGroupId;
use keyide_platform::ui::notifications::{
    NotificationDisplayType, NotificationGroupDescriptor, NotificationGroupManager,
};

/// `keyide-ui` 侧通知分组注册表（对应 IntelliJ `NotificationGroupManager` 的 UI 侧视图）。
#[derive(Clone, Debug, Default)]
pub struct NotificationGroupRegistry {
    manager: NotificationGroupManager,
}

impl NotificationGroupRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从应用扩展点构建（内置组 + `keyide.notificationGroup` + 旧 `keyide.notification.group`）。
    pub fn from_application(application: &Application) -> (Self, Vec<String>) {
        let (manager, failures) = NotificationGroupManager::from_application(application);
        (Self { manager }, failures)
    }

    /// 把描述符写入应用通知服务（分组与显示类型/动作/权重元数据）。
    pub fn apply_to_service(&self, application: &Application) -> Vec<String> {
        self.manager
            .apply_to_service(application.notifications().as_ref())
    }

    pub fn descriptor(&self, id: &NotificationGroupId) -> Option<&NotificationGroupDescriptor> {
        self.manager.descriptor(id)
    }

    pub fn descriptor_by_id(&self, id: &str) -> Option<&NotificationGroupDescriptor> {
        self.manager.descriptor_by_id(id)
    }

    pub fn descriptors(&self) -> Vec<&NotificationGroupDescriptor> {
        self.manager.descriptors()
    }

    pub fn len(&self) -> usize {
        self.manager.len()
    }

    pub fn is_empty(&self) -> bool {
        self.manager.is_empty()
    }

    pub fn display_type(&self, id: &NotificationGroupId) -> NotificationDisplayType {
        self.manager
            .descriptor(id)
            .map_or(NotificationDisplayType::Balloon, |descriptor| {
                descriptor.display_type
            })
    }

    pub fn allows_balloon(&self, id: &NotificationGroupId) -> bool {
        self.display_type(id).allows_balloon()
    }
}

/// 构建并应用应用扩展点中的通知分组（供产品装配/测试一步调用）。
pub fn apply_application_groups(application: &Application) -> Vec<String> {
    let (registry, mut failures) = NotificationGroupRegistry::from_application(application);
    failures.extend(registry.apply_to_service(application));
    failures
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::ui::notifications::{
        NotificationDisplayType, NotificationGroupDescriptor, contribute_group_descriptor,
        declare_extensions,
    };

    struct GroupPlugin;

    impl Plugin for GroupPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("ui-group-plugin", "UI Group Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_group_descriptor(
                host,
                NotificationGroupDescriptor::new("ui.log", "日志")
                    .with_display_type(NotificationDisplayType::LogOnly),
            );
            contribute_group_descriptor(
                host,
                NotificationGroupDescriptor::new("ui.sticky", "粘性")
                    .with_display_type(NotificationDisplayType::StickyBalloon),
            );
        }
    }

    #[test]
    fn registry_ingests_eps_and_applies_descriptors_to_service() {
        let application = Application::new(std::env::temp_dir().join(format!(
            "keyide-ui-notification-groups-{}",
            std::process::id()
        )));
        declare_extensions(&application).expect("声明通知组 EP");
        let report = application.load_plugins(&[&GroupPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let (registry, failures) = NotificationGroupRegistry::from_application(&application);
        assert!(failures.is_empty(), "{failures:?}");
        let log_id = NotificationGroupId::new("ui.log");
        let sticky_id = NotificationGroupId::new("ui.sticky");
        assert_eq!(
            registry.display_type(&log_id),
            NotificationDisplayType::LogOnly
        );
        assert!(!registry.allows_balloon(&log_id));
        assert!(registry.allows_balloon(&sticky_id));
        assert!(registry.descriptor_by_id("ui.sticky").is_some());
        assert!(!registry.is_empty());

        assert!(registry.apply_to_service(&application).is_empty());
        assert_eq!(
            application
                .notifications()
                .group_descriptor(&log_id)
                .map(|descriptor| descriptor.display_type),
            Some(NotificationDisplayType::LogOnly)
        );
        assert!(
            application
                .notifications()
                .groups()
                .iter()
                .any(|group| group.id == sticky_id)
        );
        assert!(apply_application_groups(&application).is_empty());
    }
}
