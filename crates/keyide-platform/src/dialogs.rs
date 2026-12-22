//! 通用模态对话框契约（INF-P1.5c）：平台只保存中性的对话框请求/响应状态，
//! 不依赖 GPUI；产品 UI 层消费事件流并渲染系统原生风格对话框。
//!
//! 插件可通过 [`DIALOG_EP`] 贡献可复用的确认/提示模板，也可在命令处理器中经
//! [`crate::Application::dialogs`] 打开对话框。确认回调只在用户响应后执行，
//! 历史记录保留最近若干次结果，测试可直接驱动响应而无需真实窗口。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;

use futures::StreamExt as _;
use futures::channel::mpsc;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionEntry, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

const DEFAULT_HISTORY_LIMIT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DialogId(u64);

impl DialogId {
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// 对话框标题前的提示图标（中性语义，由 UI 层映射到具体图标资产）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogIcon {
    #[default]
    None,
    Info,
    Warning,
    Error,
}

/// 用户对对话框的响应。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DialogResponse {
    Confirmed,
    Cancelled,
    Dismissed,
}

/// 一次对话框请求：提示或确认（确认时带取消按钮），包含可选的破坏性主按钮样式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogRequest {
    pub title: String,
    pub description: String,
    pub confirm_label: Option<String>,
    pub cancel_label: Option<String>,
    pub destructive: bool,
    pub icon: DialogIcon,
}

impl DialogRequest {
    pub fn alert(title: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            confirm_label: None,
            cancel_label: None,
            destructive: false,
            icon: DialogIcon::None,
        }
    }

    pub fn confirm(
        title: impl Into<String>,
        description: impl Into<String>,
        confirm_label: impl Into<String>,
        cancel_label: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            confirm_label: Some(confirm_label.into()),
            cancel_label: Some(cancel_label.into()),
            destructive: false,
            icon: DialogIcon::None,
        }
    }

    pub fn with_confirm_label(mut self, label: impl Into<String>) -> Self {
        self.confirm_label = Some(label.into());
        self
    }

    pub fn with_cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = Some(label.into());
        self
    }

    /// 声明为破坏性操作（产品 UI 使用危险按钮样式）。
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn with_icon(mut self, icon: DialogIcon) -> Self {
        self.icon = icon;
        self
    }

    /// 是否显示取消按钮；`alert` 默认只有确认按钮。
    pub fn shows_cancel(&self) -> bool {
        self.cancel_label.is_some()
    }
}

/// 插件贡献的可复用对话框模板（应用级扩展点）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogContribution {
    pub id: String,
    pub title: String,
    pub description: String,
    pub confirm_label: Option<String>,
    pub cancel_label: Option<String>,
    pub destructive: bool,
    pub icon: DialogIcon,
}

impl DialogContribution {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: description.into(),
            confirm_label: None,
            cancel_label: None,
            destructive: false,
            icon: DialogIcon::None,
        }
    }

    pub fn confirm(
        id: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
        confirm_label: impl Into<String>,
        cancel_label: impl Into<String>,
    ) -> Self {
        let mut contribution = Self::new(id, title, description);
        contribution.confirm_label = Some(confirm_label.into());
        contribution.cancel_label = Some(cancel_label.into());
        contribution
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn with_icon(mut self, icon: DialogIcon) -> Self {
        self.icon = icon;
        self
    }

    /// 转成一次可打开的对话框请求。
    pub fn request(&self) -> DialogRequest {
        DialogRequest {
            title: self.title.clone(),
            description: self.description.clone(),
            confirm_label: self.confirm_label.clone(),
            cancel_label: self.cancel_label.clone(),
            destructive: self.destructive,
            icon: self.icon,
        }
    }
}

pub const DIALOG_EP: ExtensionPoint<DialogContribution> =
    ExtensionPoint::new("keyide.dialog", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&DIALOG_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, contribution: DialogContribution) {
    host.register_extension(&DIALOG_EP, 0, contribution);
}

/// 已打开的对话框实例（UI 层按 id 渲染与响应）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogInstance {
    pub id: DialogId,
    pub request: DialogRequest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogOutcome {
    pub id: DialogId,
    pub request: DialogRequest,
    pub response: DialogResponse,
}

impl DialogOutcome {
    pub fn is_confirmed(&self) -> bool {
        self.response == DialogResponse::Confirmed
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogEvent {
    Opened(DialogInstance),
    Resolved(DialogOutcome),
}

pub struct DialogEventStream {
    receiver: mpsc::UnboundedReceiver<DialogEvent>,
}

impl DialogEventStream {
    pub async fn next(&mut self) -> Option<DialogEvent> {
        self.receiver.next().await
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogError {
    Invalid(String),
    UnknownDialog(DialogId),
    AlreadyResolved(DialogId),
}

impl fmt::Display for DialogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "对话框参数无效: {message}"),
            Self::UnknownDialog(id) => write!(f, "未知对话框 #{}", id.value()),
            Self::AlreadyResolved(id) => write!(f, "对话框 #{} 已关闭", id.value()),
        }
    }
}

impl std::error::Error for DialogError {}

type DialogCallback = Rc<dyn Fn(&DialogOutcome)>;

struct ActiveDialog {
    instance: DialogInstance,
    callback: Option<DialogCallback>,
}

struct DialogState {
    next_id: u64,
    active: Vec<ActiveDialog>,
    history: VecDeque<DialogOutcome>,
    history_limit: usize,
    subscribers: Vec<mpsc::UnboundedSender<DialogEvent>>,
}

impl DialogState {
    fn new(history_limit: usize) -> Self {
        Self {
            next_id: 0,
            active: Vec::new(),
            history: VecDeque::new(),
            history_limit: history_limit.max(1),
            subscribers: Vec::new(),
        }
    }

    fn emit(&mut self, event: DialogEvent) {
        self.subscribers
            .retain(|subscriber| subscriber.unbounded_send(event.clone()).is_ok());
    }

    fn trim_history(&mut self) {
        while self.history.len() > self.history_limit {
            self.history.pop_back();
        }
    }
}

/// 应用级对话框服务：打开/响应队列、回调与历史。
#[derive(Clone)]
pub struct DialogService {
    state: Rc<RefCell<DialogState>>,
}

impl Default for DialogService {
    fn default() -> Self {
        Self::new()
    }
}

impl DialogService {
    pub fn new() -> Self {
        Self::with_history_limit(DEFAULT_HISTORY_LIMIT)
    }

    pub fn with_history_limit(history_limit: usize) -> Self {
        Self {
            state: Rc::new(RefCell::new(DialogState::new(history_limit))),
        }
    }

    pub fn event_stream(&self) -> DialogEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.state.borrow_mut().subscribers.push(sender);
        DialogEventStream { receiver }
    }

    pub fn open(&self, request: DialogRequest) -> Result<DialogId, DialogError> {
        self.open_with_callback_inner(request, None)
    }

    /// 打开对话框并在响应后调用回调；回调在状态更新并广播事件前执行。
    pub fn open_with_callback(
        &self,
        request: DialogRequest,
        callback: impl Fn(&DialogOutcome) + 'static,
    ) -> Result<DialogId, DialogError> {
        self.open_with_callback_inner(request, Some(Rc::new(callback)))
    }

    fn open_with_callback_inner(
        &self,
        request: DialogRequest,
        callback: Option<DialogCallback>,
    ) -> Result<DialogId, DialogError> {
        validate_request(&request)?;
        let mut state = self.state.borrow_mut();
        state.next_id = state.next_id.saturating_add(1);
        let id = DialogId(state.next_id);
        let instance = DialogInstance { id, request };
        state.active.push(ActiveDialog {
            instance: instance.clone(),
            callback,
        });
        state.emit(DialogEvent::Opened(instance));
        Ok(id)
    }

    /// 用模板贡献打开对话框。
    pub fn open_contribution(
        &self,
        contribution: &DialogContribution,
    ) -> Result<DialogId, DialogError> {
        self.open(contribution.request())
    }

    pub fn respond(
        &self,
        id: DialogId,
        response: DialogResponse,
    ) -> Result<DialogOutcome, DialogError> {
        let (outcome, callback) = {
            let mut state = self.state.borrow_mut();
            let Some(index) = state
                .active
                .iter()
                .position(|entry| entry.instance.id == id)
            else {
                if state.history.iter().any(|outcome| outcome.id == id) {
                    return Err(DialogError::AlreadyResolved(id));
                }
                return Err(DialogError::UnknownDialog(id));
            };
            let entry = state.active.remove(index);
            let outcome = DialogOutcome {
                id,
                request: entry.instance.request,
                response,
            };
            state.history.push_front(outcome.clone());
            state.trim_history();
            (outcome, entry.callback)
        };
        if let Some(callback) = callback {
            callback(&outcome);
        }
        let mut state = self.state.borrow_mut();
        state.emit(DialogEvent::Resolved(outcome.clone()));
        Ok(outcome)
    }

    /// 当前等待用户响应的对话框，按打开顺序排队。
    pub fn active(&self) -> Vec<DialogInstance> {
        self.state
            .borrow()
            .active
            .iter()
            .map(|entry| entry.instance.clone())
            .collect()
    }

    pub fn next_active(&self) -> Option<DialogInstance> {
        self.state
            .borrow()
            .active
            .first()
            .map(|entry| entry.instance.clone())
    }

    /// 最近响应历史（最新在前）。
    pub fn history(&self) -> Vec<DialogOutcome> {
        self.state.borrow().history.iter().cloned().collect()
    }

    pub fn last_outcome(&self) -> Option<DialogOutcome> {
        self.state.borrow().history.front().cloned()
    }

    pub fn is_active(&self, id: DialogId) -> bool {
        self.state
            .borrow()
            .active
            .iter()
            .any(|entry| entry.instance.id == id)
    }
}

/// 读取应用级对话框模板贡献（按扩展点顺序）。
pub fn contributions(application: &Application) -> Vec<ExtensionEntry<DialogContribution>> {
    application.extensions().items(&DIALOG_EP)
}

fn validate_request(request: &DialogRequest) -> Result<(), DialogError> {
    if request.title.trim().is_empty() {
        return Err(DialogError::Invalid("标题不能为空".to_string()));
    }
    if request
        .confirm_label
        .as_deref()
        .is_some_and(|label| label.trim().is_empty())
    {
        return Err(DialogError::Invalid("确认按钮文案不能为空".to_string()));
    }
    if request
        .cancel_label
        .as_deref()
        .is_some_and(|label| label.trim().is_empty())
    {
        return Err(DialogError::Invalid("取消按钮文案不能为空".to_string()));
    }
    Ok(())
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(DialogService::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::cell::Cell;
    use std::path::PathBuf;

    #[test]
    fn service_queues_resolves_and_invokes_callback_once() {
        let service = DialogService::new();
        let calls = Rc::new(Cell::new(0));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let calls_for_cb = Rc::clone(&calls);
        let seen_for_cb = Rc::clone(&seen);
        let id = service
            .open_with_callback(
                DialogRequest::confirm("回滚更改", "确定回滚？", "回滚", "取消").destructive(),
                move |outcome| {
                    calls_for_cb.set(calls_for_cb.get() + 1);
                    seen_for_cb.borrow_mut().push(outcome.response);
                },
            )
            .expect("打开确认框");
        assert_eq!(service.active().len(), 1);
        assert_eq!(
            service.active()[0].request.confirm_label.as_deref(),
            Some("回滚")
        );
        assert!(service.active()[0].request.shows_cancel());
        assert_eq!(calls.get(), 0, "尚未响应时不触发回调");

        let outcome = service
            .respond(id, DialogResponse::Confirmed)
            .expect("确认响应");
        assert!(outcome.is_confirmed());
        assert_eq!(calls.get(), 1);
        assert_eq!(&*seen.borrow(), &[DialogResponse::Confirmed]);
        assert!(service.active().is_empty());
        assert_eq!(service.history().len(), 1);
        assert_eq!(
            service.respond(id, DialogResponse::Cancelled),
            Err(DialogError::AlreadyResolved(id))
        );
        assert_eq!(calls.get(), 1, "重复响应不重复执行回调");
    }

    #[test]
    fn events_report_open_and_resolve_and_invalid_requests_are_rejected() {
        let service = DialogService::new();
        let mut events = service.event_stream();
        let invalid = DialogRequest::alert("", "缺少标题");
        assert!(matches!(
            service.open(invalid),
            Err(DialogError::Invalid(_))
        ));
        let id = service
            .open(DialogRequest::alert("提示", "操作完成"))
            .expect("打开提示框");
        let opened = futures::executor::block_on(events.next()).expect("打开事件");
        assert_eq!(
            opened,
            DialogEvent::Opened(DialogInstance {
                id,
                request: DialogRequest::alert("提示", "操作完成")
            })
        );
        service
            .respond(id, DialogResponse::Dismissed)
            .expect("关闭");
        let resolved = futures::executor::block_on(events.next()).expect("关闭事件");
        assert_eq!(
            resolved,
            DialogEvent::Resolved(DialogOutcome {
                id,
                request: DialogRequest::alert("提示", "操作完成"),
                response: DialogResponse::Dismissed,
            })
        );
        assert_eq!(
            service.respond(DialogId(99), DialogResponse::Confirmed),
            Err(DialogError::UnknownDialog(DialogId(99)))
        );
    }

    struct DialogPlugin;

    impl Plugin for DialogPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("dialog-plugin", "Dialog Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute(
                host,
                DialogContribution::confirm(
                    "plugin.cleanup",
                    "清理缓存",
                    "是否删除插件生成的缓存？",
                    "清理",
                    "取消",
                )
                .destructive(),
            );
        }
    }

    #[test]
    fn plugin_dialog_contribution_round_trips_and_opens_through_service() {
        let app = Application::new(PathBuf::from("target/test-tmp/platform-dialogs"));
        declare_extensions(&app).expect("声明对话框扩展点");
        assert!(declare_extensions(&app).is_err());
        let report = app.load_plugins(&[&DialogPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let entries = contributions(&app);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].plugin.0, "dialog-plugin");
        let contribution = &*entries[0].value;
        assert!(contribution.destructive);
        let request = contribution.request();
        assert!(request.shows_cancel());
        let id = app
            .dialogs()
            .open_contribution(contribution)
            .expect("打开模板");
        assert_eq!(app.dialogs().active()[0].id, id);
        let outcome = app
            .dialogs()
            .respond(id, DialogResponse::Cancelled)
            .expect("取消");
        assert_eq!(outcome.response, DialogResponse::Cancelled);
    }
}
