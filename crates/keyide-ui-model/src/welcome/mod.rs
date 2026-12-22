//! 欢迎屏框架（UIF-6）：`WelcomeScreenProvider` / `WelcomeScreen` / `WelcomeScreenManager`。
//!
//! 对应 IntelliJ `WelcomeScreenProvider`（`keyide.welcomeScreen` EP）/ `WelcomeScreen`；
//! 产品欢迎屏内容、动作与 onboarding 步骤由产品包通过描述符贡献，本模块只负责
//! provider 选择、非模态宿主状态与引导步骤进度，不含产品名称/资产。

use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::ui::welcome::{
    OnboardingStepDescriptor, WelcomeActionDescriptor, WelcomeScreenProviderDescriptor,
    providers as ep_providers,
};

/// 欢迎屏上下文（产品描述与最近项目由产品侧提供）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelcomeContext {
    pub product_id: String,
    pub product_name: String,
    pub home_title: String,
    pub recent_projects: Vec<String>,
}

impl WelcomeContext {
    pub fn new(
        product_id: impl Into<String>,
        product_name: impl Into<String>,
        home_title: impl Into<String>,
    ) -> Self {
        Self {
            product_id: product_id.into(),
            product_name: product_name.into(),
            home_title: home_title.into(),
            recent_projects: Vec::new(),
        }
    }

    pub fn with_recent_projects(
        mut self,
        projects: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.recent_projects = projects.into_iter().map(Into::into).collect();
        self
    }
}

/// 引导步骤运行态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnboardingStepState {
    pub descriptor: OnboardingStepDescriptor,
    pub completed: bool,
}

/// 欢迎屏实例状态（对应 IntelliJ `WelcomeScreen`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WelcomeScreen {
    pub provider_id: String,
    pub display_name: String,
    pub title: String,
    pub factory_key: Option<String>,
    pub non_modal: bool,
    pub open: bool,
    pub actions: Vec<WelcomeActionDescriptor>,
    pub onboarding_steps: Vec<OnboardingStepState>,
    pub recent_projects: Vec<String>,
    pub selected_action: Option<String>,
}

impl WelcomeScreen {
    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_non_modal(&self) -> bool {
        self.non_modal
    }

    pub fn actions(&self) -> &[WelcomeActionDescriptor] {
        &self.actions
    }

    pub fn onboarding_steps(&self) -> &[OnboardingStepState] {
        &self.onboarding_steps
    }

    pub fn recent_projects(&self) -> &[String] {
        &self.recent_projects
    }

    pub fn select_action(&mut self, id: &str) -> bool {
        if self.actions.iter().any(|action| action.id == id) {
            self.selected_action = Some(id.to_string());
            true
        } else {
            false
        }
    }

    pub fn selected_action(&self) -> Option<&str> {
        self.selected_action.as_deref()
    }

    /// 标记引导步骤完成；未知 id 或重复完成返回 `false`。
    pub fn complete_step(&mut self, id: &str) -> bool {
        let Some(step) = self
            .onboarding_steps
            .iter_mut()
            .find(|step| step.descriptor.id == id)
        else {
            return false;
        };
        if step.completed {
            return false;
        }
        step.completed = true;
        true
    }

    pub fn uncomplete_step(&mut self, id: &str) -> bool {
        let Some(step) = self
            .onboarding_steps
            .iter_mut()
            .find(|step| step.descriptor.id == id)
        else {
            return false;
        };
        if !step.completed {
            return false;
        }
        step.completed = false;
        true
    }

    pub fn reset_onboarding(&mut self) {
        for step in &mut self.onboarding_steps {
            step.completed = false;
        }
    }

    pub fn total_steps(&self) -> usize {
        self.onboarding_steps.len()
    }

    pub fn completed_steps(&self) -> usize {
        self.onboarding_steps
            .iter()
            .filter(|step| step.completed)
            .count()
    }

    pub fn is_onboarding_complete(&self) -> bool {
        !self.onboarding_steps.is_empty() && self.completed_steps() == self.total_steps()
    }

    pub fn progress_percent(&self) -> u32 {
        if self.onboarding_steps.is_empty() {
            return 100;
        }
        let completed = self.completed_steps() as u32;
        let total = self.total_steps() as u32;
        completed.saturating_mul(100) / total
    }

    /// 下一个未完成步骤（按 weight 排序后的顺序）。
    pub fn next_incomplete_step(&self) -> Option<&OnboardingStepState> {
        self.onboarding_steps.iter().find(|step| !step.completed)
    }
}

/// 欢迎屏提供者（对应 IntelliJ `WelcomeScreenProvider`）。
pub trait WelcomeScreenProvider {
    fn id(&self) -> &str;
    fn display_name(&self) -> String;
    fn priority(&self) -> i32 {
        0
    }
    fn is_enabled(&self) -> bool {
        true
    }
    fn create_screen(&self, context: &WelcomeContext) -> WelcomeScreen;
}

/// 由 EP 描述符驱动的默认 provider。
#[derive(Clone, Debug)]
pub struct DescriptorWelcomeScreenProvider {
    descriptor: WelcomeScreenProviderDescriptor,
}

impl DescriptorWelcomeScreenProvider {
    pub fn new(descriptor: WelcomeScreenProviderDescriptor) -> Self {
        Self { descriptor }
    }

    pub fn descriptor(&self) -> &WelcomeScreenProviderDescriptor {
        &self.descriptor
    }
}

impl WelcomeScreenProvider for DescriptorWelcomeScreenProvider {
    fn id(&self) -> &str {
        &self.descriptor.id
    }

    fn display_name(&self) -> String {
        self.descriptor.display_name.clone()
    }

    fn priority(&self) -> i32 {
        self.descriptor.priority
    }

    fn is_enabled(&self) -> bool {
        self.descriptor.enabled
    }

    fn create_screen(&self, context: &WelcomeContext) -> WelcomeScreen {
        let onboarding_steps = self
            .descriptor
            .sorted_onboarding_steps()
            .into_iter()
            .map(|descriptor| OnboardingStepState {
                descriptor,
                completed: false,
            })
            .collect();
        let mut recent_projects = context.recent_projects.clone();
        recent_projects.truncate(self.descriptor.recent_projects_limit);
        WelcomeScreen {
            provider_id: self.descriptor.id.clone(),
            display_name: self.descriptor.display_name.clone(),
            title: if context.home_title.is_empty() {
                self.descriptor.display_name.clone()
            } else {
                context.home_title.clone()
            },
            factory_key: self.descriptor.factory_key.clone(),
            non_modal: self.descriptor.non_modal,
            open: true,
            actions: self.descriptor.sorted_actions(),
            onboarding_steps,
            recent_projects,
            selected_action: None,
        }
    }
}

/// 欢迎屏管理器：provider 注册/选择、单实例非模态宿主状态。
#[derive(Default)]
pub struct WelcomeScreenManager {
    providers: Vec<Rc<dyn WelcomeScreenProvider>>,
    current: Option<WelcomeScreen>,
}

impl WelcomeScreenManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从应用扩展点注册 provider（`keyide.welcomeScreen`）；返回失败信息。
    pub fn from_application(application: &Application) -> (Self, Vec<String>) {
        let mut manager = Self::new();
        let mut failures = Vec::new();
        for descriptor in ep_providers(application) {
            if let Err(error) = manager.register_descriptor(descriptor) {
                failures.push(error);
            }
        }
        (manager, failures)
    }

    pub fn register_descriptor(
        &mut self,
        descriptor: WelcomeScreenProviderDescriptor,
    ) -> Result<bool, String> {
        descriptor.validate()?;
        Ok(self.register_provider(Rc::new(DescriptorWelcomeScreenProvider::new(descriptor))))
    }

    pub fn register_provider(&mut self, provider: Rc<dyn WelcomeScreenProvider>) -> bool {
        let id = provider.id().to_string();
        if id.trim().is_empty() || self.providers.iter().any(|existing| existing.id() == id) {
            return false;
        }
        self.providers.push(provider);
        true
    }

    pub fn unregister_provider(&mut self, id: &str) -> bool {
        let before = self.providers.len();
        self.providers.retain(|provider| provider.id() != id);
        if self
            .current
            .as_ref()
            .is_some_and(|screen| screen.provider_id == id)
        {
            self.current = None;
        }
        self.providers.len() != before
    }

    pub fn provider_ids(&self) -> Vec<String> {
        self.providers
            .iter()
            .map(|provider| provider.id().to_string())
            .collect()
    }

    pub fn provider(&self, id: &str) -> Option<Rc<dyn WelcomeScreenProvider>> {
        self.providers
            .iter()
            .find(|provider| provider.id() == id)
            .cloned()
    }

    /// 选择最高优先级的启用 provider（优先级降序，同优先级按 id 升序）。
    pub fn select_provider(&self) -> Option<Rc<dyn WelcomeScreenProvider>> {
        self.providers
            .iter()
            .filter(|provider| provider.is_enabled())
            .max_by(|a, b| {
                a.priority()
                    .cmp(&b.priority())
                    .then_with(|| b.id().cmp(a.id()))
            })
            .cloned()
    }

    /// 打开欢迎屏：选择 provider 并创建非模态/模态屏幕实例。
    pub fn open(&mut self, context: &WelcomeContext) -> Option<&mut WelcomeScreen> {
        let provider = self.select_provider()?;
        if self
            .current
            .as_ref()
            .is_some_and(|screen| screen.provider_id == provider.id() && screen.open)
        {
            return self.current.as_mut();
        }
        let mut screen = provider.create_screen(context);
        screen.open();
        self.current = Some(screen);
        self.current.as_mut()
    }

    /// 显式按 provider id 打开（测试/产品切换欢迎屏提供者）。
    pub fn open_provider(
        &mut self,
        provider_id: &str,
        context: &WelcomeContext,
    ) -> Option<&mut WelcomeScreen> {
        let provider = self.provider(provider_id)?;
        if !provider.is_enabled() {
            return None;
        }
        let mut screen = provider.create_screen(context);
        screen.open();
        self.current = Some(screen);
        self.current.as_mut()
    }

    pub fn current(&self) -> Option<&WelcomeScreen> {
        self.current.as_ref()
    }

    pub fn current_mut(&mut self) -> Option<&mut WelcomeScreen> {
        self.current.as_mut()
    }

    pub fn close(&mut self) {
        if let Some(screen) = self.current.as_mut() {
            screen.close();
        }
    }

    pub fn is_open(&self) -> bool {
        self.current.as_ref().is_some_and(WelcomeScreen::is_open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::ui::welcome::{
        OnboardingStepDescriptor, WelcomeActionDescriptor, WelcomeScreenProviderDescriptor,
        contribute_provider, declare_extensions,
    };
    use std::cell::Cell;

    struct WelcomePlugin;

    impl Plugin for WelcomePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("ui-welcome-plugin", "UI Welcome Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_provider(
                host,
                WelcomeScreenProviderDescriptor::new("product.default", "默认欢迎屏")
                    .with_priority(50)
                    .with_factory_key("product.welcome")
                    .with_recent_projects_limit(2)
                    .with_actions([
                        WelcomeActionDescriptor::new("open", "打开")
                            .primary()
                            .with_command("Welcome.Open")
                            .with_weight(1),
                        WelcomeActionDescriptor::new("new", "新建").with_weight(2),
                    ])
                    .with_onboarding_steps([
                        OnboardingStepDescriptor::new("step.2", "第二步").with_weight(2),
                        OnboardingStepDescriptor::new("step.1", "第一步")
                            .with_description("说明")
                            .with_weight(1),
                    ]),
            );
            contribute_provider(
                host,
                WelcomeScreenProviderDescriptor::new("product.disabled", "停用")
                    .with_priority(999)
                    .disabled(),
            );
        }
    }

    fn app() -> Application {
        let application = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-welcome-{}", std::process::id())),
        );
        declare_extensions(&application).expect("声明欢迎屏 EP");
        let report = application.load_plugins(&[&WelcomePlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        application
    }

    #[test]
    fn manager_selects_priority_provider_and_builds_screen_from_ep() {
        let application = app();
        let (mut manager, failures) = WelcomeScreenManager::from_application(&application);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(manager.provider_ids().len(), 2);
        let selected = manager.select_provider().expect("启用 provider");
        assert_eq!(selected.id(), "product.default");
        let context =
            WelcomeContext::new("demo", "Demo", "Demo Home").with_recent_projects(["a", "b", "c"]);
        let screen = manager.open(&context).expect("打开欢迎屏");
        assert!(screen.is_open());
        assert!(screen.is_non_modal());
        assert_eq!(screen.provider_id, "product.default");
        assert_eq!(screen.title, "Demo Home");
        assert_eq!(screen.factory_key.as_deref(), Some("product.welcome"));
        assert_eq!(
            screen
                .actions()
                .iter()
                .map(|a| a.id.as_str())
                .collect::<Vec<_>>(),
            ["open", "new"]
        );
        assert_eq!(
            screen.recent_projects(),
            &["a".to_string(), "b".to_string()]
        );
        assert_eq!(screen.total_steps(), 2);
        assert_eq!(screen.onboarding_steps()[0].descriptor.id, "step.1");
        assert_eq!(screen.completed_steps(), 0);
        assert_eq!(screen.progress_percent(), 0);
        assert!(!screen.is_onboarding_complete());
        assert_eq!(
            screen
                .next_incomplete_step()
                .map(|step| step.descriptor.id.as_str()),
            Some("step.1")
        );
        assert!(manager.is_open());
        assert!(manager.open(&context).is_some(), "重复打开复用当前屏幕");
        assert_eq!(
            manager.current().map(|s| s.provider_id.as_str()),
            Some("product.default")
        );
    }

    #[test]
    fn onboarding_progress_actions_modal_override_and_unregister() {
        let mut manager = WelcomeScreenManager::new();
        assert!(
            manager
                .register_descriptor(
                    WelcomeScreenProviderDescriptor::new("modal.welcome", "模态欢迎")
                        .modal()
                        .with_action(WelcomeActionDescriptor::new("close", "关闭"))
                        .with_onboarding_steps([
                            OnboardingStepDescriptor::new("s1", "一"),
                            OnboardingStepDescriptor::new("s2", "二"),
                        ])
                )
                .expect("注册")
        );
        assert!(
            !manager
                .register_descriptor(WelcomeScreenProviderDescriptor::new(
                    "modal.welcome",
                    "重复"
                ))
                .expect("重复注册返回 false")
        );
        assert!(
            manager
                .register_descriptor(WelcomeScreenProviderDescriptor::new("", "无效"))
                .is_err()
        );
        let context = WelcomeContext::new("p", "P", "P Home");
        let screen = manager.open(&context).expect("打开");
        assert!(!screen.is_non_modal());
        assert!(screen.select_action("close"));
        assert!(!screen.select_action("missing"));
        assert_eq!(screen.selected_action(), Some("close"));
        assert!(screen.complete_step("s1"));
        assert!(!screen.complete_step("s1"));
        assert!(!screen.complete_step("missing"));
        assert_eq!(screen.completed_steps(), 1);
        assert_eq!(screen.progress_percent(), 50);
        assert_eq!(
            screen
                .next_incomplete_step()
                .map(|s| s.descriptor.id.as_str()),
            Some("s2")
        );
        assert!(screen.complete_step("s2"));
        assert!(screen.is_onboarding_complete());
        assert_eq!(screen.progress_percent(), 100);
        assert!(screen.uncomplete_step("s1"));
        assert!(!screen.is_onboarding_complete());
        screen.reset_onboarding();
        assert_eq!(screen.completed_steps(), 0);
        manager.close();
        assert!(!manager.is_open());
        assert!(!manager.open_provider("missing", &context).is_some());
        assert!(manager.unregister_provider("modal.welcome"));
        assert!(manager.current().is_none());
        assert!(!manager.unregister_provider("modal.welcome"));
    }

    struct CountingProvider {
        id: String,
        priority: i32,
        created: Rc<Cell<u32>>,
    }

    impl WelcomeScreenProvider for CountingProvider {
        fn id(&self) -> &str {
            &self.id
        }
        fn display_name(&self) -> String {
            self.id.clone()
        }
        fn priority(&self) -> i32 {
            self.priority
        }
        fn create_screen(&self, context: &WelcomeContext) -> WelcomeScreen {
            self.created.set(self.created.get() + 1);
            WelcomeScreen {
                provider_id: self.id.clone(),
                display_name: self.id.clone(),
                title: context.home_title.clone(),
                factory_key: None,
                non_modal: true,
                open: false,
                actions: Vec::new(),
                onboarding_steps: Vec::new(),
                recent_projects: Vec::new(),
                selected_action: None,
            }
        }
    }

    #[test]
    fn custom_provider_open_reuses_current_screen_until_closed() {
        let created = Rc::new(Cell::new(0));
        let mut manager = WelcomeScreenManager::new();
        assert!(manager.register_provider(Rc::new(CountingProvider {
            id: "custom".to_string(),
            priority: 1,
            created: Rc::clone(&created),
        })));
        assert!(!manager.register_provider(Rc::new(CountingProvider {
            id: "custom".to_string(),
            priority: 2,
            created: Rc::clone(&created),
        })));
        let context = WelcomeContext::new("p", "P", "Title");
        assert!(manager.open(&context).is_some());
        assert_eq!(created.get(), 1);
        assert!(manager.open(&context).is_some());
        assert_eq!(created.get(), 1, "已打开时复用实例");
        manager.close();
        assert!(manager.open(&context).is_some());
        assert_eq!(created.get(), 2, "关闭后重新创建");
    }
}
