//! 欢迎屏框架契约（UIF-6）：`WelcomeScreenProviderDescriptor`、欢迎动作/引导步骤 DTO
//! 与 `keyide.welcomeScreen` 扩展点。
//!
//! 对应 IntelliJ `WelcomeScreenProvider`（`com.intellij.welcomeScreen`）；平台不含
//! gpui-kit/gpui 类型，产品欢迎屏内容/引导步骤由产品包通过 EP 贡献。

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 欢迎屏动作（新建/打开/导入等，命令由产品动作系统派发）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WelcomeActionDescriptor {
    pub id: String,
    pub label: String,
    pub command: Option<String>,
    pub primary: bool,
    pub weight: i32,
}

impl WelcomeActionDescriptor {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            command: None,
            primary: false,
            weight: 0,
        }
    }

    pub fn with_command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }

    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn with_weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.label.trim().is_empty() {
            return Err("WelcomeActionDescriptor id/label 不能为空".to_string());
        }
        Ok(())
    }
}

/// 欢迎屏/首次运行引导步骤。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnboardingStepDescriptor {
    pub id: String,
    pub title: String,
    pub description: String,
    pub command: Option<String>,
    pub weight: i32,
}

impl OnboardingStepDescriptor {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: String::new(),
            command: None,
            weight: 0,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }

    pub fn with_weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.title.trim().is_empty() {
            return Err("OnboardingStepDescriptor id/title 不能为空".to_string());
        }
        Ok(())
    }
}

/// 欢迎屏提供者描述符（`keyide.welcomeScreen` EP 贡献 DTO）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WelcomeScreenProviderDescriptor {
    pub id: String,
    pub display_name: String,
    /// 数值越大优先级越高；多个 provider 时选择最高优先级。
    pub priority: i32,
    pub factory_key: Option<String>,
    pub enabled: bool,
    pub non_modal: bool,
    pub recent_projects_limit: usize,
    pub actions: Vec<WelcomeActionDescriptor>,
    pub onboarding_steps: Vec<OnboardingStepDescriptor>,
}

impl WelcomeScreenProviderDescriptor {
    pub fn new(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            priority: 0,
            factory_key: None,
            enabled: true,
            non_modal: true,
            recent_projects_limit: 10,
            actions: Vec::new(),
            onboarding_steps: Vec::new(),
        }
    }

    pub fn with_priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_factory_key(mut self, key: impl Into<String>) -> Self {
        self.factory_key = Some(key.into());
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn modal(mut self) -> Self {
        self.non_modal = false;
        self
    }

    pub fn with_recent_projects_limit(mut self, limit: usize) -> Self {
        self.recent_projects_limit = limit;
        self
    }

    pub fn with_action(mut self, action: WelcomeActionDescriptor) -> Self {
        self.actions.push(action);
        self
    }

    pub fn with_actions(
        mut self,
        actions: impl IntoIterator<Item = WelcomeActionDescriptor>,
    ) -> Self {
        self.actions.extend(actions);
        self
    }

    pub fn with_onboarding_step(mut self, step: OnboardingStepDescriptor) -> Self {
        self.onboarding_steps.push(step);
        self
    }

    pub fn with_onboarding_steps(
        mut self,
        steps: impl IntoIterator<Item = OnboardingStepDescriptor>,
    ) -> Self {
        self.onboarding_steps.extend(steps);
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("WelcomeScreenProviderDescriptor id 不能为空".to_string());
        }
        if self.display_name.trim().is_empty() {
            return Err(format!(
                "WelcomeScreenProviderDescriptor {} 的 displayName 不能为空",
                self.id
            ));
        }
        for action in &self.actions {
            action.validate()?;
        }
        for step in &self.onboarding_steps {
            step.validate()?;
        }
        Ok(())
    }

    /// 排序后的动作（weight 升序，保持稳定）。
    pub fn sorted_actions(&self) -> Vec<WelcomeActionDescriptor> {
        let mut actions = self.actions.clone();
        actions.sort_by_key(|action| action.weight);
        actions
    }

    /// 排序后的引导步骤（weight 升序）。
    pub fn sorted_onboarding_steps(&self) -> Vec<OnboardingStepDescriptor> {
        let mut steps = self.onboarding_steps.clone();
        steps.sort_by_key(|step| step.weight);
        steps
    }
}

/// 欢迎屏提供者扩展点（`keyide.welcomeScreen`）。
pub const WELCOME_SCREEN_PROVIDER_EP: ExtensionPoint<WelcomeScreenProviderDescriptor> =
    ExtensionPoint::new("keyide.welcomeScreen", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application
        .extensions()
        .declare(&WELCOME_SCREEN_PROVIDER_EP)
}

pub fn contribute_provider(host: &mut PluginHost<'_>, descriptor: WelcomeScreenProviderDescriptor) {
    let order = descriptor.priority;
    host.register_extension(&WELCOME_SCREEN_PROVIDER_EP, order, descriptor);
}

/// 当前应用的欢迎屏 provider（优先级降序、id 次序）。
pub fn providers(application: &Application) -> Vec<WelcomeScreenProviderDescriptor> {
    let mut entries: Vec<_> = application
        .extensions()
        .items(&WELCOME_SCREEN_PROVIDER_EP)
        .into_iter()
        .map(|entry| (*entry.value).clone())
        .collect();
    entries.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    struct WelcomePlugin;

    impl Plugin for WelcomePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("welcome-plugin", "Welcome Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_provider(
                host,
                WelcomeScreenProviderDescriptor::new("welcome.low", "低优先级")
                    .with_priority(10)
                    .with_action(WelcomeActionDescriptor::new("open", "打开").primary())
                    .with_onboarding_step(OnboardingStepDescriptor::new("step1", "第一步")),
            );
            contribute_provider(
                host,
                WelcomeScreenProviderDescriptor::new("welcome.high", "高优先级")
                    .with_priority(100)
                    .with_factory_key("product.welcome")
                    .modal()
                    .with_recent_projects_limit(3)
                    .with_actions([
                        WelcomeActionDescriptor::new("second", "第二").with_weight(2),
                        WelcomeActionDescriptor::new("first", "第一")
                            .with_command("Welcome.New")
                            .with_weight(1),
                    ])
                    .with_onboarding_steps([
                        OnboardingStepDescriptor::new("step.b", "步骤 B")
                            .with_weight(2)
                            .with_command("Onboarding.B"),
                        OnboardingStepDescriptor::new("step.a", "步骤 A")
                            .with_description("说明")
                            .with_weight(1),
                    ]),
            );
            contribute_provider(
                host,
                WelcomeScreenProviderDescriptor::new("welcome.disabled", "停用")
                    .with_priority(999)
                    .disabled(),
            );
        }
    }

    #[test]
    fn welcome_provider_eps_flow_through_extension_point_and_validate() {
        let app = Application::new(
            std::env::temp_dir().join(format!("keyide-platform-ui-welcome-{}", std::process::id())),
        );
        declare_extensions(&app).expect("声明欢迎屏 EP");
        assert!(declare_extensions(&app).is_err());
        let report = app.load_plugins(&[&WelcomePlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let all = providers(&app);
        assert_eq!(
            all.iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["welcome.disabled", "welcome.high", "welcome.low"]
        );
        let high = &all[1];
        assert_eq!(high.display_name, "高优先级");
        assert_eq!(high.factory_key.as_deref(), Some("product.welcome"));
        assert!(!high.non_modal);
        assert_eq!(high.recent_projects_limit, 3);
        assert_eq!(
            high.sorted_actions()
                .iter()
                .map(|action| action.id.as_str())
                .collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(high.actions[1].command.as_deref(), Some("Welcome.New"));
        assert_eq!(
            high.sorted_onboarding_steps()
                .iter()
                .map(|step| step.id.as_str())
                .collect::<Vec<_>>(),
            ["step.a", "step.b"]
        );
        assert!(high.validate().is_ok());
        assert!(!all[0].enabled);
        assert!(
            WelcomeScreenProviderDescriptor::new("", "x")
                .validate()
                .is_err()
        );
        assert!(
            WelcomeScreenProviderDescriptor::new("x", " ")
                .validate()
                .is_err()
        );
        assert!(
            WelcomeScreenProviderDescriptor::new("x", "X")
                .with_action(WelcomeActionDescriptor::new("", "动作"))
                .validate()
                .is_err()
        );
        assert!(
            WelcomeScreenProviderDescriptor::new("x", "X")
                .with_onboarding_step(OnboardingStepDescriptor::new("step", " "))
                .validate()
                .is_err()
        );
    }
}
