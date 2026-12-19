//! 插件生命周期作用域：持有该插件的清理回调与资源（订阅/任务/进程/设置 schema 等）。
//!
//! `PluginScope` 可在插件贡献/服务/订阅创建后登记清理；`dispose` 按 LIFO 执行并幂等。
//! 内置插件作用域由 Application/Project 保存，运行时插件资源由 ContributionPipeline 记录
//! 与扩展宿主生命周期共同持有。

use std::cell::RefCell;
use std::rc::Rc;

use crate::disposer::Disposer;
use crate::plugin::PluginId;

#[derive(Clone)]
pub struct PluginScope {
    plugin: PluginId,
    disposer: Rc<Disposer>,
    registration_count: Rc<RefCell<usize>>,
}

impl PluginScope {
    pub fn new(plugin: PluginId) -> Self {
        Self {
            plugin,
            disposer: Disposer::new(),
            registration_count: Rc::new(RefCell::new(0)),
        }
    }

    pub fn plugin_id(&self) -> PluginId {
        self.plugin
    }

    pub fn is_disposed(&self) -> bool {
        self.disposer.is_disposed()
    }

    /// 登记一个清理回调（scope 已释放时立即执行）；返回当前累计登记数。
    pub fn register_cleanup(&self, cleanup: impl FnOnce() + 'static) -> usize {
        *self.registration_count.borrow_mut() += 1;
        self.disposer.register(cleanup);
        *self.registration_count.borrow()
    }

    /// 持有任意资源直到 scope 释放（按登记逆序 drop；适合订阅/任务/进程句柄）。
    pub fn hold<T: 'static>(&self, resource: T) {
        self.register_cleanup(move || drop(resource));
    }

    /// 已登记的清理回调数量（诊断/测试）。
    pub fn registration_count(&self) -> usize {
        *self.registration_count.borrow()
    }

    /// 按 LIFO 执行全部清理（幂等）。
    pub fn dispose(&self) {
        self.disposer.dispose();
    }
}

impl std::fmt::Debug for PluginScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginScope")
            .field("plugin", &self.plugin)
            .field("disposed", &self.is_disposed())
            .field("registrations", &self.registration_count())
            .finish()
    }
}
