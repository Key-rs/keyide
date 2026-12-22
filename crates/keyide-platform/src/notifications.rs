//! 通知服务（INF-P0.5c）：分组/严重级别/动作/去重/历史/静音与可订阅事件流。
//!
//! `NotificationService` 是 Application 级服务，纯内存状态，不依赖 GPUI 或平台 UI；
//! 产品通知中心和测试可直接读取快照或订阅事件流，测试中可替换为另一实例。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use futures::StreamExt as _;
use futures::channel::mpsc;
use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::ui::notifications::{
    NOTIFICATION_GROUP_DESCRIPTOR_EP, NotificationGroupDescriptor, builtin_group_descriptors,
};

/// 平台内置通知分组 id（分组显示名由 [`builtin_groups`] 提供）。
pub const GENERAL_GROUP: &str = "general";
pub const WORKSPACE_GROUP: &str = "workspace";
pub const LANGUAGE_GROUP: &str = "language";
pub const RUN_GROUP: &str = "run";
pub const DEBUG_GROUP: &str = "debug";
pub const TEST_GROUP: &str = "test";
pub const BUILD_GROUP: &str = "build";
pub const VCS_GROUP: &str = "vcs";
pub const INDEX_GROUP: &str = "index";
pub const PLUGIN_GROUP: &str = "plugin";

const DEFAULT_HISTORY_LIMIT: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NotificationGroupId(String);

impl NotificationGroupId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NotificationGroupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for NotificationGroupId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for NotificationGroupId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationGroup {
    pub id: NotificationGroupId,
    pub display_name: String,
}

impl NotificationGroup {
    pub fn new(id: impl Into<NotificationGroupId>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
        }
    }
}

/// 平台默认分组；产品与插件可额外注册自己的分组。
pub fn builtin_groups() -> Vec<NotificationGroup> {
    vec![
        NotificationGroup::new(GENERAL_GROUP, "通用"),
        NotificationGroup::new(WORKSPACE_GROUP, "工作区"),
        NotificationGroup::new(LANGUAGE_GROUP, "语言服务"),
        NotificationGroup::new(RUN_GROUP, "运行"),
        NotificationGroup::new(DEBUG_GROUP, "调试"),
        NotificationGroup::new(TEST_GROUP, "测试"),
        NotificationGroup::new(BUILD_GROUP, "构建"),
        NotificationGroup::new(VCS_GROUP, "版本控制"),
        NotificationGroup::new(INDEX_GROUP, "索引"),
        NotificationGroup::new(PLUGIN_GROUP, "插件"),
    ]
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum NotificationSeverity {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl NotificationSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
}

impl NotificationAction {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NotificationId(u64);

impl NotificationId {
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// 发布通知的请求；`dedupe_key` 相同的活动通知会被原地更新而不是重复入列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationRequest {
    pub group: NotificationGroupId,
    pub severity: NotificationSeverity,
    pub title: String,
    pub content: String,
    pub actions: Vec<NotificationAction>,
    pub dedupe_key: Option<String>,
}

impl NotificationRequest {
    pub fn new(
        group: impl Into<NotificationGroupId>,
        title: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            group: group.into(),
            severity: NotificationSeverity::Info,
            title: title.into(),
            content: content.into(),
            actions: Vec::new(),
            dedupe_key: None,
        }
    }

    pub fn with_severity(mut self, severity: NotificationSeverity) -> Self {
        self.severity = severity;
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

    pub fn with_dedupe_key(mut self, key: impl Into<String>) -> Self {
        let key = key.into();
        self.dedupe_key = if key.is_empty() { None } else { Some(key) };
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    pub id: NotificationId,
    pub group: NotificationGroupId,
    pub severity: NotificationSeverity,
    pub title: String,
    pub content: String,
    pub actions: Vec<NotificationAction>,
    pub dedupe_key: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub revision: u64,
    pub occurrences: u32,
}

impl Notification {
    pub fn action(&self, action_id: &str) -> Option<&NotificationAction> {
        self.actions.iter().find(|action| action.id == action_id)
    }
}

/// 历史记录：关闭的活动通知保留在历史中，`dismissed` 标记是否已关闭。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationRecord {
    pub notification: Notification,
    pub dismissed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationActionInvocation {
    pub notification_id: NotificationId,
    pub action_id: String,
    pub label: String,
}

impl NotificationActionInvocation {
    pub fn matches(&self, action_id: &str) -> bool {
        self.action_id == action_id
    }
}

/// 插件通知动作处理器：可限定分组与动作 id；由 [`NOTIFICATION_ACTION_EP`] 贡献。
#[derive(Clone)]
pub struct NotificationActionHandler {
    pub group: Option<NotificationGroupId>,
    pub action_id: String,
    pub handler: Arc<dyn Fn(&NotificationActionInvocation) + Send + Sync>,
}

impl NotificationActionHandler {
    pub fn new(
        action_id: impl Into<String>,
        handler: impl Fn(&NotificationActionInvocation) + Send + Sync + 'static,
    ) -> Self {
        Self {
            group: None,
            action_id: action_id.into(),
            handler: Arc::new(handler),
        }
    }

    pub fn for_group(mut self, group: impl Into<NotificationGroupId>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn matches(&self, group: &NotificationGroupId, action_id: &str) -> bool {
        self.action_id == action_id && self.group.as_ref().is_none_or(|expected| expected == group)
    }

    pub fn run(&self, invocation: &NotificationActionInvocation) {
        (self.handler)(invocation);
    }
}

/// 插件贡献通知分组（应用级）。
pub const NOTIFICATION_GROUP_EP: ExtensionPoint<NotificationGroup> =
    ExtensionPoint::new("keyide.notification.group", ExtensionArea::Application);

/// 插件贡献通知动作处理器（应用级）。
pub const NOTIFICATION_ACTION_EP: ExtensionPoint<NotificationActionHandler> =
    ExtensionPoint::new("keyide.notification.action", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&NOTIFICATION_GROUP_EP)?;
    application.extensions().declare(&NOTIFICATION_ACTION_EP)
}

pub fn contribute_group(host: &mut PluginHost<'_>, group: NotificationGroup) {
    host.register_extension(&NOTIFICATION_GROUP_EP, 0, group);
}

pub fn contribute_action(host: &mut PluginHost<'_>, handler: NotificationActionHandler) {
    host.register_extension(&NOTIFICATION_ACTION_EP, 0, handler);
}

/// 把插件贡献的分组与动作处理器应用到应用级 `NotificationService`。
pub fn apply_contributions(application: &Application) -> Vec<String> {
    let service = application.notifications();
    let mut failures = Vec::new();
    for entry in application
        .extensions()
        .items(&NOTIFICATION_GROUP_DESCRIPTOR_EP)
    {
        if let Err(error) = service.register_group_descriptor((*entry.value).clone()) {
            failures.push(format!(
                "插件 {} 通知分组描述符 {} 注册失败: {error}",
                entry.plugin.0, entry.value.id
            ));
        }
    }
    for entry in application.extensions().items(&NOTIFICATION_GROUP_EP) {
        let id = entry.value.id.clone();
        match service.register_group((*entry.value).clone()) {
            Ok(()) => {}
            Err(NotificationError::GroupAlreadyExists(_))
                if service.group_descriptor(&id).is_some() => {}
            Err(error) => failures.push(format!(
                "插件 {} 通知分组 {} 注册失败: {error}",
                entry.plugin.0, entry.value.id
            )),
        }
    }
    for entry in application.extensions().items(&NOTIFICATION_ACTION_EP) {
        if let Err(error) = service.register_action_handler((*entry.value).clone()) {
            failures.push(format!(
                "插件 {} 通知动作处理器 {} 注册失败: {error}",
                entry.plugin.0, entry.value.action_id
            ));
        }
    }
    failures
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationEvent {
    Published(Notification),
    Updated(Notification),
    Dismissed(Notification),
    DismissedAll,
    HistoryCleared,
    ActionInvoked {
        notification: Notification,
        action: NotificationAction,
    },
    GroupMuteChanged {
        group: NotificationGroupId,
        muted: bool,
    },
}

pub struct NotificationEventStream {
    receiver: mpsc::UnboundedReceiver<NotificationEvent>,
}

impl NotificationEventStream {
    pub async fn next(&mut self) -> Option<NotificationEvent> {
        self.receiver.next().await
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationError {
    Invalid(String),
    UnknownGroup(NotificationGroupId),
    GroupAlreadyExists(NotificationGroupId),
    UnknownNotification(NotificationId),
    NotificationDismissed(NotificationId),
    UnknownAction(String),
}

impl fmt::Display for NotificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "通知参数无效: {message}"),
            Self::UnknownGroup(group) => write!(f, "未知通知分组 `{group}`"),
            Self::GroupAlreadyExists(group) => write!(f, "通知分组 `{group}` 已注册"),
            Self::UnknownNotification(id) => write!(f, "未知通知 #{}", id.value()),
            Self::NotificationDismissed(id) => write!(f, "通知 #{} 已关闭", id.value()),
            Self::UnknownAction(action) => write!(f, "未知通知动作 `{action}`"),
        }
    }
}

impl std::error::Error for NotificationError {}

struct NotificationState {
    groups: Vec<NotificationGroup>,
    descriptors: BTreeMap<NotificationGroupId, NotificationGroupDescriptor>,
    history: VecDeque<NotificationRecord>,
    history_limit: usize,
    muted: BTreeSet<NotificationGroupId>,
    next_id: u64,
    action_handlers: Vec<NotificationActionHandler>,
    subscribers: Vec<mpsc::UnboundedSender<NotificationEvent>>,
}

impl NotificationState {
    fn new(history_limit: usize) -> Self {
        let descriptors = builtin_group_descriptors()
            .into_iter()
            .map(|descriptor| (descriptor.id.clone(), descriptor))
            .collect();
        Self {
            groups: builtin_groups(),
            descriptors,
            history: VecDeque::new(),
            history_limit: history_limit.max(1),
            muted: BTreeSet::new(),
            next_id: 0,
            action_handlers: Vec::new(),
            subscribers: Vec::new(),
        }
    }

    fn emit(&mut self, event: NotificationEvent) {
        self.subscribers
            .retain(|subscriber| subscriber.unbounded_send(event.clone()).is_ok());
    }

    fn trim_history(&mut self) {
        while self.history.len() > self.history_limit {
            self.history.pop_back();
        }
    }
}

/// Application 级通知服务；克隆共享同一状态。
#[derive(Clone)]
pub struct NotificationService {
    state: Arc<Mutex<NotificationState>>,
}

impl fmt::Debug for NotificationService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NotificationService")
            .field("active", &self.active().len())
            .field("history", &self.history().len())
            .finish()
    }
}

impl Default for NotificationService {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationService {
    pub fn new() -> Self {
        Self::with_history_limit(DEFAULT_HISTORY_LIMIT)
    }

    pub fn with_history_limit(history_limit: usize) -> Self {
        Self {
            state: Arc::new(Mutex::new(NotificationState::new(history_limit))),
        }
    }

    fn lock(&self) -> MutexGuard<'_, NotificationState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    pub fn set_history_limit(&self, history_limit: usize) {
        let mut state = self.lock();
        state.history_limit = history_limit.max(1);
        state.trim_history();
    }

    pub fn history_limit(&self) -> usize {
        self.lock().history_limit
    }

    pub fn register_group(&self, group: NotificationGroup) -> Result<(), NotificationError> {
        if group.id.as_str().trim().is_empty() {
            return Err(NotificationError::Invalid("通知分组 id 不能为空".into()));
        }
        if group.display_name.trim().is_empty() {
            return Err(NotificationError::Invalid("通知分组显示名不能为空".into()));
        }
        let mut state = self.lock();
        if state.groups.iter().any(|entry| entry.id == group.id) {
            return Err(NotificationError::GroupAlreadyExists(group.id));
        }
        if !state.descriptors.contains_key(&group.id) {
            state.descriptors.insert(
                group.id.clone(),
                NotificationGroupDescriptor::new(group.id.clone(), group.display_name.clone()),
            );
        }
        state.groups.push(group);
        Ok(())
    }

    /// 注册/更新通知分组描述符：同步分组列表与显示类型/动作/权重元数据。
    pub fn register_group_descriptor(
        &self,
        descriptor: NotificationGroupDescriptor,
    ) -> Result<bool, NotificationError> {
        descriptor.validate().map_err(NotificationError::Invalid)?;
        let mut state = self.lock();
        let is_new = !state.groups.iter().any(|group| group.id == descriptor.id);
        if is_new {
            state.groups.push(descriptor.to_group());
        } else if let Some(group) = state
            .groups
            .iter_mut()
            .find(|group| group.id == descriptor.id)
        {
            group.display_name = descriptor.display_name.clone();
        }
        if is_new && descriptor.muted_by_default {
            state.muted.insert(descriptor.id.clone());
        }
        let changed = state.descriptors.get(&descriptor.id) != Some(&descriptor);
        state.descriptors.insert(descriptor.id.clone(), descriptor);
        Ok(changed)
    }

    pub fn group_descriptor(
        &self,
        id: &NotificationGroupId,
    ) -> Option<NotificationGroupDescriptor> {
        self.lock().descriptors.get(id).cloned()
    }

    pub fn group_descriptors(&self) -> Vec<NotificationGroupDescriptor> {
        let mut descriptors: Vec<_> = self.lock().descriptors.values().cloned().collect();
        descriptors.sort_by(|a, b| {
            a.weight
                .cmp(&b.weight)
                .then_with(|| a.id.as_str().cmp(b.id.as_str()))
        });
        descriptors
    }

    /// 注册通知动作处理器；同组同动作 id 的重复处理器会被拒绝。
    pub fn register_action_handler(
        &self,
        handler: NotificationActionHandler,
    ) -> Result<(), NotificationError> {
        if handler.action_id.trim().is_empty() {
            return Err(NotificationError::Invalid("通知动作 id 不能为空".into()));
        }
        let mut state = self.lock();
        if state.action_handlers.iter().any(|existing| {
            existing.action_id == handler.action_id && existing.group == handler.group
        }) {
            return Err(NotificationError::Invalid(format!(
                "通知动作处理器重复: {}",
                handler.action_id
            )));
        }
        state.action_handlers.push(handler);
        Ok(())
    }

    pub fn groups(&self) -> Vec<NotificationGroup> {
        self.lock().groups.clone()
    }

    pub fn group(&self, id: &NotificationGroupId) -> Option<NotificationGroup> {
        self.lock()
            .groups
            .iter()
            .find(|group| &group.id == id)
            .cloned()
    }

    /// 订阅服务事件；发布/更新/关闭/静音/动作调用都会产生事件。
    pub fn event_stream(&self) -> NotificationEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.lock().subscribers.push(sender);
        NotificationEventStream { receiver }
    }

    /// 发布通知；分组静音时返回 `Ok(None)` 且不进入历史。
    pub fn publish(
        &self,
        request: NotificationRequest,
    ) -> Result<Option<Notification>, NotificationError> {
        let now = now_ms();
        let mut state = self.lock();
        if !state.groups.iter().any(|group| group.id == request.group) {
            return Err(NotificationError::UnknownGroup(request.group));
        }
        if state.muted.contains(&request.group) {
            return Ok(None);
        }

        let dedupe_key = request.dedupe_key.as_deref().filter(|key| !key.is_empty());
        if let Some(key) = dedupe_key
            && let Some(record) = state.history.iter_mut().find(|record| {
                !record.dismissed
                    && record.notification.group == request.group
                    && record.notification.dedupe_key.as_deref() == Some(key)
            })
        {
            let notification = &mut record.notification;
            notification.severity = request.severity;
            notification.title = request.title;
            notification.content = request.content;
            notification.actions = request.actions;
            notification.updated_at_ms = now;
            notification.revision = notification.revision.saturating_add(1);
            notification.occurrences = notification.occurrences.saturating_add(1);
            let notification = notification.clone();
            state.emit(NotificationEvent::Updated(notification.clone()));
            return Ok(Some(notification));
        }

        state.next_id = state.next_id.saturating_add(1);
        let notification = Notification {
            id: NotificationId(state.next_id),
            group: request.group,
            severity: request.severity,
            title: request.title,
            content: request.content,
            actions: request.actions,
            dedupe_key: dedupe_key.map(str::to_owned),
            created_at_ms: now,
            updated_at_ms: now,
            revision: 1,
            occurrences: 1,
        };
        state.history.push_front(NotificationRecord {
            notification: notification.clone(),
            dismissed: false,
        });
        state.trim_history();
        state.emit(NotificationEvent::Published(notification.clone()));
        Ok(Some(notification))
    }

    /// 历史记录（最新在前），包含已关闭通知。
    pub fn history(&self) -> Vec<NotificationRecord> {
        self.lock().history.iter().cloned().collect()
    }

    /// 当前活动（未关闭）通知（最新在前）。
    pub fn active(&self) -> Vec<Notification> {
        self.lock()
            .history
            .iter()
            .filter(|record| !record.dismissed)
            .map(|record| record.notification.clone())
            .collect()
    }

    pub fn active_count(&self) -> usize {
        self.lock()
            .history
            .iter()
            .filter(|record| !record.dismissed)
            .count()
    }

    pub fn dismiss(&self, id: NotificationId) -> bool {
        let mut state = self.lock();
        let Some(record) = state
            .history
            .iter_mut()
            .find(|record| record.notification.id == id && !record.dismissed)
        else {
            return false;
        };
        record.dismissed = true;
        let notification = record.notification.clone();
        state.emit(NotificationEvent::Dismissed(notification));
        true
    }

    pub fn dismiss_all(&self) -> usize {
        let mut state = self.lock();
        let mut dismissed = Vec::new();
        for record in &mut state.history {
            if !record.dismissed {
                record.dismissed = true;
                dismissed.push(record.notification.clone());
            }
        }
        let count = dismissed.len();
        if count > 0 {
            state.emit(NotificationEvent::DismissedAll);
        }
        count
    }

    pub fn clear_history(&self) -> usize {
        let mut state = self.lock();
        let removed = state.history.len();
        if removed > 0 {
            state.history.clear();
            state.emit(NotificationEvent::HistoryCleared);
        }
        removed
    }

    pub fn invoke_action(
        &self,
        id: NotificationId,
        action_id: &str,
    ) -> Result<NotificationActionInvocation, NotificationError> {
        let (invocation, handlers) = {
            let mut state = self.lock();
            let record = state
                .history
                .iter_mut()
                .find(|record| record.notification.id == id)
                .ok_or(NotificationError::UnknownNotification(id))?;
            if record.dismissed {
                return Err(NotificationError::NotificationDismissed(id));
            }
            let action = record
                .notification
                .actions
                .iter()
                .find(|action| action.id == action_id)
                .cloned()
                .ok_or_else(|| NotificationError::UnknownAction(action_id.to_owned()))?;
            record.dismissed = true;
            let notification = record.notification.clone();
            let group = notification.group.clone();
            let invocation = NotificationActionInvocation {
                notification_id: id,
                action_id: action.id.clone(),
                label: action.label.clone(),
            };
            let handlers: Vec<_> = state
                .action_handlers
                .iter()
                .filter(|handler| handler.matches(&group, action_id))
                .cloned()
                .collect();
            state.emit(NotificationEvent::ActionInvoked {
                notification,
                action,
            });
            (invocation, handlers)
        };
        for handler in handlers {
            handler.run(&invocation);
        }
        Ok(invocation)
    }

    pub fn set_group_muted(
        &self,
        group: &NotificationGroupId,
        muted: bool,
    ) -> Result<bool, NotificationError> {
        let mut state = self.lock();
        if !state.groups.iter().any(|entry| &entry.id == group) {
            return Err(NotificationError::UnknownGroup(group.clone()));
        }
        let changed = if muted {
            state.muted.insert(group.clone())
        } else {
            state.muted.remove(group)
        };
        if changed {
            state.emit(NotificationEvent::GroupMuteChanged {
                group: group.clone(),
                muted,
            });
        }
        Ok(changed)
    }

    pub fn mute_group(&self, group: &NotificationGroupId) -> Result<bool, NotificationError> {
        self.set_group_muted(group, true)
    }

    pub fn unmute_group(&self, group: &NotificationGroupId) -> Result<bool, NotificationError> {
        self.set_group_muted(group, false)
    }

    pub fn is_muted(&self, group: &NotificationGroupId) -> bool {
        self.lock().muted.contains(group)
    }

    pub fn muted_groups(&self) -> Vec<NotificationGroupId> {
        self.lock().muted.iter().cloned().collect()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(NotificationService::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(group: &str, content: &str) -> NotificationRequest {
        NotificationRequest::new(group, "提示", content)
            .with_severity(NotificationSeverity::Warning)
    }

    #[test]
    fn groups_publish_and_history_keep_newest_first() {
        let service = NotificationService::new();
        assert!(
            service
                .groups()
                .iter()
                .any(|g| g.id.as_str() == GENERAL_GROUP)
        );
        let mut custom = NotificationGroup::new("custom", "自定义");
        custom.display_name = "自定义组".into();
        service.register_group(custom).expect("注册分组");
        assert!(matches!(
            service.register_group(NotificationGroup::new("custom", "重复")),
            Err(NotificationError::GroupAlreadyExists(_))
        ));

        let first = service
            .publish(request(GENERAL_GROUP, "第一条"))
            .expect("发布")
            .expect("未静音");
        let second = service
            .publish(
                NotificationRequest::new("custom", "自定义", "第二条")
                    .with_severity(NotificationSeverity::Error)
                    .with_action(NotificationAction::new("open", "打开")),
            )
            .expect("发布自定义分组")
            .expect("未静音");
        assert_ne!(first.id, second.id);
        assert_eq!(service.active().len(), 2);
        assert_eq!(service.history()[0].notification.id, second.id);
        assert_eq!(service.history()[1].notification.id, first.id);
        assert_eq!(second.actions[0].label, "打开");
        assert_eq!(second.severity, NotificationSeverity::Error);

        assert!(matches!(
            service.publish(request("missing", "x")),
            Err(NotificationError::UnknownGroup(_))
        ));
    }

    #[test]
    fn dedupe_updates_active_notification_and_tracks_occurrences() {
        let service = NotificationService::new();
        let first = service
            .publish(request(LANGUAGE_GROUP, "首次失败").with_dedupe_key("language.rust"))
            .expect("发布")
            .expect("未静音");
        let second = service
            .publish(
                NotificationRequest::new(LANGUAGE_GROUP, "提示", "再次失败")
                    .with_severity(NotificationSeverity::Error)
                    .with_dedupe_key("language.rust"),
            )
            .expect("发布")
            .expect("未静音");
        assert_eq!(first.id, second.id);
        assert_eq!(second.occurrences, 2);
        assert_eq!(second.revision, 2);
        assert_eq!(second.content, "再次失败");
        assert_eq!(second.severity, NotificationSeverity::Error);
        assert_eq!(service.history().len(), 1);
        assert_eq!(service.active().len(), 1);
    }

    #[test]
    fn dismiss_keeps_history_and_clear_removes_it() {
        let service = NotificationService::with_history_limit(2);
        let first = service
            .publish(request(GENERAL_GROUP, "一"))
            .unwrap()
            .unwrap();
        let second = service
            .publish(request(GENERAL_GROUP, "二"))
            .unwrap()
            .unwrap();
        let third = service
            .publish(request(GENERAL_GROUP, "三"))
            .unwrap()
            .unwrap();
        assert_eq!(service.history().len(), 2);
        assert!(
            !service
                .history()
                .iter()
                .any(|r| r.notification.id == first.id)
        );

        assert!(service.dismiss(second.id));
        assert!(!service.dismiss(second.id));
        assert_eq!(service.active().len(), 1);
        assert_eq!(service.active()[0].id, third.id);
        assert!(
            service
                .history()
                .iter()
                .any(|r| r.notification.id == second.id && r.dismissed)
        );
        assert_eq!(service.dismiss_all(), 1);
        assert!(service.active().is_empty());
        assert_eq!(service.clear_history(), 2);
        assert!(service.history().is_empty());

        // 已关闭通知出现相同去重键时创建新通知。
        let again = service
            .publish(request(GENERAL_GROUP, "二").with_dedupe_key("k"))
            .unwrap()
            .unwrap();
        let _ = service.dismiss(again.id);
        let next = service
            .publish(request(GENERAL_GROUP, "二").with_dedupe_key("k"))
            .unwrap()
            .unwrap();
        assert_ne!(again.id, next.id);
    }

    #[test]
    fn muting_group_suppresses_publish_and_unmute_restores() {
        let service = NotificationService::new();
        let group = NotificationGroupId::new(RUN_GROUP);
        assert!(service.mute_group(&group).expect("静音"));
        assert!(service.is_muted(&group));
        assert_eq!(service.publish(request(RUN_GROUP, "静默")), Ok(None));
        assert!(service.history().is_empty());
        assert!(service.unmute_group(&group).expect("取消静音"));
        assert!(!service.is_muted(&group));
        assert!(
            service
                .publish(request(RUN_GROUP, "恢复"))
                .unwrap()
                .is_some()
        );
        assert_eq!(service.history().len(), 1);
        assert!(matches!(
            service.mute_group(&NotificationGroupId::new("missing")),
            Err(NotificationError::UnknownGroup(_))
        ));
    }

    #[test]
    fn action_invocation_emits_event_and_dismisses_notification() {
        let service = NotificationService::new();
        let notification = service
            .publish(
                request(BUILD_GROUP, "配置失败")
                    .with_action(NotificationAction::new("retry", "重试")),
            )
            .unwrap()
            .unwrap();
        let mut events = service.event_stream();
        let invocation = service
            .invoke_action(notification.id, "retry")
            .expect("触发动作");
        assert_eq!(invocation.label, "重试");
        assert!(service.active().is_empty());
        assert!(matches!(
            service.invoke_action(notification.id, "retry"),
            Err(NotificationError::NotificationDismissed(_))
        ));
        let event = futures::executor::block_on(events.next()).expect("动作事件");
        assert!(
            matches!(event, NotificationEvent::ActionInvoked { action, .. } if action.id == "retry")
        );
        assert!(matches!(
            service.invoke_action(NotificationId(999), "x"),
            Err(NotificationError::UnknownNotification(_))
        ));
    }

    #[test]
    fn event_stream_emits_publish_mute_dismiss_and_history_events() {
        let service = NotificationService::new();
        let mut events = service.event_stream();
        let notice = service
            .publish(request(GENERAL_GROUP, "事件"))
            .unwrap()
            .unwrap();
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(NotificationEvent::Published(published)) if published.id == notice.id
        ));
        let group = NotificationGroupId::new(GENERAL_GROUP);
        assert!(service.mute_group(&group).unwrap());
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(NotificationEvent::GroupMuteChanged { muted: true, .. })
        ));
        assert!(service.unmute_group(&group).unwrap());
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(NotificationEvent::GroupMuteChanged { muted: false, .. })
        ));
        assert!(service.dismiss(notice.id));
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(NotificationEvent::Dismissed(dismissed)) if dismissed.id == notice.id
        ));
        assert_eq!(service.clear_history(), 1);
        assert!(matches!(
            futures::executor::block_on(events.next()),
            Some(NotificationEvent::HistoryCleared)
        ));
    }

    #[test]
    fn plugin_groups_and_action_handlers_are_applied_and_group_filtered() {
        use crate::plugin::{Plugin, PluginDescriptor};
        use std::path::PathBuf;
        use std::sync::{Arc, Mutex};

        struct NotifyPlugin {
            seen: Arc<Mutex<Vec<String>>>,
        }

        impl Plugin for NotifyPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("notify-plugin", "Notify Plugin", "1.0")
            }

            fn contribute(&self, host: &mut PluginHost<'_>) {
                contribute_group(host, NotificationGroup::new("plugin.notify", "插件通知"));
                let seen = Arc::clone(&self.seen);
                contribute_action(
                    host,
                    NotificationActionHandler::new("retry", move |invocation| {
                        seen.lock()
                            .expect("锁")
                            .push(format!("{}:{}", invocation.action_id, invocation.label));
                    })
                    .for_group("plugin.notify"),
                );
            }
        }

        let app = Application::new(PathBuf::from("target/test-tmp/platform-notifications"));
        declare_extensions(&app).expect("声明通知扩展点");
        assert!(declare_extensions(&app).is_err());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let report = app.load_plugins(&[&NotifyPlugin {
            seen: Arc::clone(&seen),
        }]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let failures = apply_contributions(&app);
        assert!(failures.is_empty(), "{failures:?}");
        assert!(
            app.notifications()
                .groups()
                .iter()
                .any(|group| group.id.as_str() == "plugin.notify")
        );

        let service = app.notifications();
        let notice = service
            .publish(
                NotificationRequest::new("plugin.notify", "失败", "可重试")
                    .with_action(NotificationAction::new("retry", "重试")),
            )
            .expect("发布")
            .expect("未静音");
        service.invoke_action(notice.id, "retry").expect("调用动作");
        assert_eq!(&*seen.lock().expect("锁"), &["retry:重试"]);

        let general = service
            .publish(
                NotificationRequest::new(GENERAL_GROUP, "普通", "不匹配分组")
                    .with_action(NotificationAction::new("retry", "重试")),
            )
            .expect("发布")
            .expect("未静音");
        service
            .invoke_action(general.id, "retry")
            .expect("调用动作");
        assert_eq!(seen.lock().expect("锁").len(), 1, "分组过滤器应阻止误触发");
        assert!(matches!(
            service.register_action_handler(
                NotificationActionHandler::new("retry", |_| {}).for_group("plugin.notify")
            ),
            Err(NotificationError::Invalid(_))
        ));
    }
}
