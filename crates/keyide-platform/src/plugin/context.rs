//! 插件上下文（PLG-1，由 PluginHost 演进）：插件只通过窄方法声明/贡献扩展点、
//! 注册服务/设置与清理回调，不再拿裸 `Application`。`PluginHost` 作为兼容别名保留。

use std::rc::Rc;

use crate::application::{Application, Project};
use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::plugin::scope::PluginScope;
use crate::plugin::{PluginFailure, PluginId};
use crate::settings::{SettingKey, SettingScope, SettingsError, SettingsService};

/// 插件装载时拿到的上下文（旧名 `PluginHost` 为兼容别名）。
///
/// 应用作用域写 `Application` 的扩展注册表与服务容器；工程作用域写所属 `Project`
/// 的扩展注册表与服务容器，并拒绝在工程装载中声明/贡献应用级扩展点。
pub struct PluginContext<'a> {
    application: &'a Application,
    project: Option<&'a Project>,
    plugin: PluginId,
    scope: PluginScope,
    failures: Vec<PluginFailure>,
}

/// 兼容旧插件代码的别名；新代码使用 [`PluginContext`]。
pub type PluginHost<'a> = PluginContext<'a>;

impl<'a> PluginContext<'a> {
    pub(crate) fn new_application(application: &'a Application, plugin: PluginId) -> Self {
        let context = Self {
            application,
            project: None,
            plugin,
            scope: PluginScope::new(plugin),
            failures: Vec::new(),
        };
        let extensions = Rc::downgrade(application.extensions_handle());
        context.scope.register_cleanup(move || {
            if let Some(extensions) = extensions.upgrade() {
                extensions.remove_plugin(plugin);
            }
        });
        context
    }

    pub(crate) fn new_project(project: &'a Project, plugin: PluginId) -> Self {
        let context = Self {
            application: project.application(),
            project: Some(project),
            plugin,
            scope: PluginScope::new(plugin),
            failures: Vec::new(),
        };
        let extensions = Rc::downgrade(project.extensions_handle());
        context.scope.register_cleanup(move || {
            if let Some(extensions) = extensions.upgrade() {
                extensions.remove_plugin(plugin);
            }
        });
        context
    }

    pub fn plugin_id(&self) -> PluginId {
        self.plugin
    }

    pub fn scope(&self) -> &PluginScope {
        &self.scope
    }

    /// 当前插件上下文所属作用域（工程装载 vs 应用装载）。
    pub fn is_project_scope(&self) -> bool {
        self.project.is_some()
    }

    /// 窄设置服务访问（兼容需要读取/注册设置的原插件；注册键优先用 [`Self::register_setting`]
    /// 以自动登记 owner 清理）。
    pub fn settings_service(&self) -> &SettingsService {
        match self.project {
            Some(project) => project.settings_service(),
            None => self.application.settings_service(),
        }
    }

    /// 注册一个 plugin owner 的 typed 设置 key，并在插件 scope 释放时注销 schema。
    pub fn register_setting<T>(&self, key: &SettingKey<T>) -> Result<(), SettingsError>
    where
        T: Clone + serde::Serialize + serde::de::DeserializeOwned + 'static,
    {
        let service = self.settings_service().clone();
        service.register(key)?;
        let key_name = key.key().to_string();
        self.scope.register_cleanup(move || {
            service.unregister(&key_name);
        });
        Ok(())
    }

    /// 登记插件清理回调（scope 释放/插件卸载时执行）。
    pub fn register_cleanup(&self, cleanup: impl FnOnce() + 'static) {
        self.scope.register_cleanup(cleanup);
    }

    /// 声明一个扩展点。工程装载只能声明 Project-area 扩展点。
    /// 失败（重复声明等）记入本插件失败清单，不打断装载。
    pub fn declare_extension_point<T: 'static>(&mut self, point: &ExtensionPoint<T>) {
        if let Some(project) = self.project {
            if point.area() != ExtensionArea::Project {
                self.fail(format!(
                    "工程作用域不能声明应用级扩展点: {} ({})",
                    point.id(),
                    point.area()
                ));
                return;
            }
            if let Err(err) = project.extensions().declare(point) {
                self.fail(err.to_string());
            }
        } else if let Err(err) = self.application.extensions().declare(point) {
            self.fail(err.to_string());
        }
    }

    /// 注册一条扩展贡献；失败（未声明、类型不符、作用域不符等）记入失败清单。
    pub fn register_extension<T: 'static>(
        &mut self,
        point: &ExtensionPoint<T>,
        order: i32,
        value: T,
    ) {
        if let Some(project) = self.project {
            if point.area() != ExtensionArea::Project {
                self.fail(format!(
                    "工程作用域不能贡献应用级扩展点: {} ({})",
                    point.id(),
                    point.area()
                ));
                return;
            }
            if let Err(err) = project
                .extensions()
                .register(point, self.plugin, order, value)
            {
                self.fail(err.to_string());
            }
        } else if let Err(err) =
            self.application
                .extensions()
                .register(point, self.plugin, order, value)
        {
            self.fail(err.to_string());
        }
    }

    /// 注册一个服务，返回其共享句柄；作用域跟随本次装载目标（Application / Project）。
    /// scope 释放时若容器中仍是本实例则移除（不误删后来覆盖者）。
    pub fn register_service<T: 'static>(&self, service: T) -> Rc<T> {
        let registered = match self.project {
            Some(project) => project.services().register(service),
            None => self.application.services().register(service),
        };
        let services = match self.project {
            Some(project) => Rc::downgrade(project.services_handle()),
            None => Rc::downgrade(self.application.services_handle()),
        };
        let expected = Rc::clone(&registered);
        self.scope.register_cleanup(move || {
            if let Some(container) = services.upgrade() {
                container.remove_if_ptr(&expected);
            }
        });
        registered
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.failures.push(PluginFailure {
            plugin: self.plugin,
            message: message.into(),
        });
    }

    pub fn failures(&self) -> &[PluginFailure] {
        &self.failures
    }

    pub(crate) fn into_failures(self) -> Vec<PluginFailure> {
        self.failures
    }
}

/// 设置作用域辅助：工程插件默认注册工程级设置（便于插件作者复用）。
pub fn plugin_setting_scope(context: &PluginContext<'_>) -> SettingScope {
    if context.is_project_scope() {
        SettingScope::Project
    } else {
        SettingScope::Application
    }
}
