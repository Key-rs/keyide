//! UI 数据上下文（UIF-1）：`DataKey` / `DataSink` / `DataSnapshot` / `DataProvider` /
//! `UiDataProvider` / `UiDataRule`。
//!
//! 语义对齐 IntelliJ `actionSystem`：
//! - `DataKey<T>` 是类型安全 key；`DataSink` 按 key id 存储类型擦除值，读取时按 `T` 校验；
//! - `UiDataProvider::ui_data_snapshot` 在 UI 线程逐层填 sink（后填覆盖先填，焦点链由具体实现排序）；
//! - `DataSnapshot` 是只读快照；`UiDataRule` 基于快照补充缺失数据，**不能覆盖已有数据**，
//!   规则之间不递归依赖（`keyide-ui::data::DataManager` 强制执行该约束）；
//! - `put_null` 写入显式空值，阻断向父上下文回退。

use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::rc::Rc;

use crate::application::{Application, Project};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::readiness::ReadinessKind;

/// 类型安全数据 key。`id` 全局唯一；同一个 `id` 不应绑定到不同类型。
pub struct DataKey<T: 'static> {
    id: &'static str,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> DataKey<T> {
    pub const fn new(id: &'static str) -> Self {
        Self {
            id,
            _marker: PhantomData,
        }
    }

    pub const fn id(&self) -> &'static str {
        self.id
    }
}

impl<T: 'static> Clone for DataKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for DataKey<T> {}

impl<T: 'static> PartialEq for DataKey<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T: 'static> Eq for DataKey<T> {}

impl<T: 'static> std::hash::Hash for DataKey<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl<T: 'static> fmt::Debug for DataKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("DataKey").field(&self.id).finish()
    }
}

/// 窗口的 UI 无关引用（gpui-kit 窗口类型不得进入平台公共 API）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WindowInfo {
    pub id: u64,
}

impl WindowInfo {
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// 活动编辑器的 UI 无关引用。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveEditorInfo {
    pub id: u64,
    pub path: Option<PathBuf>,
}

impl ActiveEditorInfo {
    pub fn new(id: u64) -> Self {
        Self { id, path: None }
    }

    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }
}

/// 工程就绪快照（从 `ReadinessTracker` 提取的中性数据）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadinessInfo {
    pub ready: bool,
    pub kind: ReadinessKind,
    pub active_tasks: usize,
    pub revision: u64,
}

impl ReadinessInfo {
    pub fn from_state(state: crate::readiness::ReadinessState) -> Self {
        Self {
            ready: state.kind == ReadinessKind::Ready,
            kind: state.kind,
            active_tasks: state.active_tasks,
            revision: state.revision,
        }
    }

    pub fn allows(&self, required: ReadinessKind) -> bool {
        match required {
            ReadinessKind::Ready => self.active_tasks == 0,
            kind => self.kind != kind,
        }
    }
}

/// 常用 key：与 IntelliJ `PlatformCoreDataKeys`/`CommonDataKeys` 对应。
pub mod keys {
    use super::{ActiveEditorInfo, Application, DataKey, Project, ReadinessInfo, WindowInfo};
    use std::path::PathBuf;

    pub const APPLICATION: DataKey<Application> = DataKey::new("application");
    pub const PROJECT: DataKey<Project> = DataKey::new("project");
    pub const WINDOW: DataKey<WindowInfo> = DataKey::new("window");
    pub const ACTIVE_EDITOR: DataKey<ActiveEditorInfo> = DataKey::new("editor.active");
    pub const SELECTION: DataKey<String> = DataKey::new("selection.text");
    pub const SELECTED_PATH: DataKey<PathBuf> = DataKey::new("editor.selectedPath");
    pub const TOOL_WINDOW: DataKey<String> = DataKey::new("toolwindow.id");
    pub const READINESS: DataKey<ReadinessInfo> = DataKey::new("project.readiness");
    pub const ACTION_PLACE: DataKey<String> = DataKey::new("action.place");
}

pub use keys::{
    ACTION_PLACE, ACTIVE_EDITOR, APPLICATION, PROJECT, READINESS, SELECTED_PATH, SELECTION,
    TOOL_WINDOW, WINDOW,
};

#[derive(Clone)]
enum StoredValue {
    Present(Rc<dyn Any>),
    Null,
    Lazy(Rc<dyn Fn() -> Option<Rc<dyn Any>>>),
}

#[derive(Clone)]
enum SnapshotValue {
    Present(Rc<dyn Any>),
    Null,
}

/// 数据写入端：`UiDataProvider` 通过它填充 UI 快照；规则通过它补充缺失数据。
#[derive(Default)]
pub struct DataSink {
    values: BTreeMap<String, StoredValue>,
}

impl DataSink {
    pub fn new() -> Self {
        Self::default()
    }

    /// 写入/覆盖数据（组件 provider 语义）。
    pub fn put<T: 'static>(&mut self, key: DataKey<T>, value: T) {
        self.values
            .insert(key.id().to_string(), StoredValue::Present(Rc::new(value)));
    }

    /// 仅当 key 尚未出现时写入（规则语义）。
    pub fn put_if_absent<T: 'static>(&mut self, key: DataKey<T>, value: T) -> bool {
        if self.values.contains_key(key.id()) {
            return false;
        }
        self.put(key, value);
        true
    }

    /// 写入显式空值：阻断向父上下文回退。
    pub fn put_null<T: 'static>(&mut self, key: DataKey<T>) {
        self.values.insert(key.id().to_string(), StoredValue::Null);
    }

    /// 仅当 key 尚未出现时写入显式空值。
    pub fn put_if_absent_null<T: 'static>(&mut self, key: DataKey<T>) -> bool {
        if self.values.contains_key(key.id()) {
            return false;
        }
        self.put_null(key);
        true
    }

    /// 写入惰性值；在生成快照时求值一次（返回 `None` 视为不提供）。
    pub fn put_lazy<T: 'static>(
        &mut self,
        key: DataKey<T>,
        provider: impl Fn() -> Option<T> + 'static,
    ) {
        let lazy: Rc<dyn Fn() -> Option<Rc<dyn Any>>> =
            Rc::new(move || provider().map(|value| Rc::new(value) as Rc<dyn Any>));
        self.values
            .insert(key.id().to_string(), StoredValue::Lazy(lazy));
    }

    pub fn contains_key(&self, key_id: &str) -> bool {
        self.values.contains_key(key_id)
    }

    pub fn ui_data_snapshot(&mut self, provider: &dyn UiDataProvider) {
        provider.ui_data_snapshot(self);
    }

    pub fn data_snapshot(&mut self, provider: &dyn DataSnapshotProvider) {
        provider.data_snapshot(self);
    }

    /// 把另一份快照中的条目原样拷入（保留显式空值）。
    pub fn put_snapshot(&mut self, snapshot: &DataSnapshot) {
        for (key, value) in &snapshot.values {
            let stored = match value {
                SnapshotValue::Present(value) => StoredValue::Present(Rc::clone(value)),
                SnapshotValue::Null => StoredValue::Null,
            };
            self.values.insert(key.clone(), stored);
        }
    }

    pub fn snapshot(&self) -> DataSnapshot {
        let mut values = BTreeMap::new();
        for (key, stored) in &self.values {
            let snapshot_value = match stored {
                StoredValue::Present(value) => SnapshotValue::Present(Rc::clone(value)),
                StoredValue::Null => SnapshotValue::Null,
                StoredValue::Lazy(lazy) => match lazy() {
                    Some(value) => SnapshotValue::Present(value),
                    None => continue,
                },
            };
            values.insert(key.clone(), snapshot_value);
        }
        DataSnapshot { values }
    }

    pub fn into_snapshot(self) -> DataSnapshot {
        let mut values = BTreeMap::new();
        for (key, stored) in self.values {
            let snapshot_value = match stored {
                StoredValue::Present(value) => SnapshotValue::Present(value),
                StoredValue::Null => SnapshotValue::Null,
                StoredValue::Lazy(lazy) => match lazy() {
                    Some(value) => SnapshotValue::Present(value),
                    None => continue,
                },
            };
            values.insert(key, snapshot_value);
        }
        DataSnapshot { values }
    }
}

/// 只读 UI 数据快照；`UiDataRule` 与动作 `update` 只读它。
#[derive(Clone, Default)]
pub struct DataSnapshot {
    values: BTreeMap<String, SnapshotValue>,
}

impl DataSnapshot {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn contains_key(&self, key_id: &str) -> bool {
        self.values.contains_key(key_id)
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// 读取已擦除值；显式空值返回 `None`。
    pub fn get_data(&self, key_id: &str) -> Option<&(dyn Any + 'static)> {
        match self.values.get(key_id)? {
            SnapshotValue::Present(value) => Some(&**value),
            SnapshotValue::Null => None,
        }
    }

    /// 类型安全读取。
    pub fn get<T: 'static>(&self, key: DataKey<T>) -> Option<&T> {
        self.get_data(key.id())?.downcast_ref::<T>()
    }

    /// 只合入缺失 key（规则不能覆盖已有数据/先前规则）。
    pub fn merge_missing(&mut self, other: &DataSnapshot) -> usize {
        let mut added = 0;
        for (key, value) in &other.values {
            if !self.values.contains_key(key) {
                self.values.insert(key.clone(), value.clone());
                added += 1;
            }
        }
        added
    }
}

impl fmt::Debug for DataSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DataSnapshot")
            .field("keys", &self.values.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// 旧式按名读取数据契约（`DataContext` 的读取面）。
pub trait DataProvider {
    fn get_data(&self, data_id: &str) -> Option<&(dyn Any + 'static)>;
}

/// 上下文读取面：动作/组件只读；具体实现见 `keyide-ui::data`/`context`。
pub trait DataContext: DataProvider {}

impl<T: DataProvider + ?Sized> DataContext for T {}

/// 类型安全读取扩展（`DataKey<T>` → `T`）。
pub trait DataContextExt: DataProvider {
    fn data<T: 'static>(&self, key: DataKey<T>) -> Option<&T> {
        self.get_data(key.id())?.downcast_ref::<T>()
    }

    fn value<T: Clone + 'static>(&self, key: DataKey<T>) -> Option<T> {
        self.data(key).cloned()
    }
}

impl<C: DataProvider + ?Sized> DataContextExt for C {}

impl DataProvider for DataSnapshot {
    fn get_data(&self, data_id: &str) -> Option<&(dyn Any + 'static)> {
        DataSnapshot::get_data(self, data_id)
    }
}

/// UI 组件实现：向 sink 填充本层 UI 状态（UI 线程）。
pub trait UiDataProvider {
    fn ui_data_snapshot(&self, sink: &mut DataSink);
}

/// 非 UI 线程可用的快照提供者（后台定制上下文）。
pub trait DataSnapshotProvider {
    fn data_snapshot(&self, sink: &mut DataSink);
}

/// 基于 UI 快照补充缺失数据的规则（EP `keyide.uiDataRule`）。
pub trait UiDataRule {
    fn ui_data_snapshot(&self, sink: &mut DataSink, snapshot: &DataSnapshot);
}

pub type UiDataRuleRef = Rc<dyn UiDataRule>;

/// 数据规则扩展点（应用级）。
pub const UI_DATA_RULE_EP: ExtensionPoint<UiDataRuleRef> =
    ExtensionPoint::new("keyide.uiDataRule", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&UI_DATA_RULE_EP)
}

pub fn contribute_rule(host: &mut PluginHost<'_>, rule: UiDataRuleRef) {
    host.register_extension(&UI_DATA_RULE_EP, 0, rule);
}

/// 把任意 `TypeId` 映射到可读名称（诊断用）。
pub fn type_name_of<T: 'static>() -> &'static str {
    std::any::type_name::<T>()
}

/// 兼容：返回类型擦除值的类型 id。
pub fn value_type_id(value: &(dyn Any + 'static)) -> TypeId {
    value.type_id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::cell::Cell;

    #[test]
    fn typed_keys_round_trip_and_wrong_type_is_rejected() {
        let mut sink = DataSink::new();
        let path_key: DataKey<PathBuf> = DataKey::new("test.path");
        sink.put(path_key, PathBuf::from("src/main.rs"));
        let snapshot = sink.snapshot();
        assert_eq!(snapshot.get(path_key), Some(&PathBuf::from("src/main.rs")));
        let wrong_key: DataKey<String> = DataKey::new("test.path");
        assert!(snapshot.get(wrong_key).is_none());
        assert_eq!(DataContextExt::value(&snapshot, SELECTION), None);
    }

    #[test]
    fn sink_override_put_if_absent_and_explicit_null() {
        let mut sink = DataSink::new();
        let key: DataKey<u32> = DataKey::new("test.number");
        sink.put(key, 1);
        assert!(!sink.put_if_absent(key, 2));
        assert_eq!(sink.snapshot().get(key), Some(&1));
        sink.put(key, 3);
        assert_eq!(sink.snapshot().get(key), Some(&3));
        sink.put_null(key);
        let snapshot = sink.snapshot();
        assert!(snapshot.contains_key(key.id()));
        assert_eq!(snapshot.get(key), None);
    }

    #[test]
    fn lazy_value_is_evaluated_once_when_snapshot_is_built() {
        let calls = Rc::new(Cell::new(0));
        let calls_for_provider = Rc::clone(&calls);
        let key: DataKey<String> = DataKey::new("test.lazy");
        let mut sink = DataSink::new();
        sink.put_lazy(key, move || {
            calls_for_provider.set(calls_for_provider.get() + 1);
            Some("lazy".to_string())
        });
        assert_eq!(calls.get(), 0);
        let snapshot = sink.snapshot();
        assert_eq!(calls.get(), 1);
        assert_eq!(snapshot.get(key).map(String::as_str), Some("lazy"));
    }

    struct Provider(&'static str);
    impl UiDataProvider for Provider {
        fn ui_data_snapshot(&self, sink: &mut DataSink) {
            sink.put(SELECTION, self.0.to_string());
        }
    }

    struct AddRule {
        key: DataKey<String>,
        value: &'static str,
        calls: Rc<Cell<u32>>,
    }
    impl UiDataRule for AddRule {
        fn ui_data_snapshot(&self, sink: &mut DataSink, snapshot: &DataSnapshot) {
            self.calls.set(self.calls.get() + 1);
            assert!(snapshot.get(SELECTION).is_some());
            // 规则尝试覆盖已有数据：DataManager 必须忽略。
            sink.put(self.key, self.value.to_string());
            sink.put(SELECTION, "rule-must-not-win".to_string());
        }
    }

    #[test]
    fn data_rule_ep_declares_contributes_and_withdraws_by_owner() {
        let base = std::env::temp_dir().join(format!(
            "keyide-platform-ui-data-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let app = Application::new(base);
        declare_extensions(&app).expect("声明 uiDataRule EP");
        let calls = Rc::new(Cell::new(0));
        let rule: UiDataRuleRef = Rc::new(AddRule {
            key: DataKey::new("test.rule"),
            value: "from-rule",
            calls: Rc::clone(&calls),
        });
        struct RulePlugin(UiDataRuleRef);
        impl Plugin for RulePlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("ui-data-rule", "UI Data Rule", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                contribute_rule(host, Rc::clone(&self.0));
            }
        }
        let plugin = RulePlugin(rule);
        let report = app.load_plugins(&[&plugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(app.extensions().items(&UI_DATA_RULE_EP).len(), 1);
        let removed = app
            .extensions()
            .remove_plugin_from(&UI_DATA_RULE_EP, crate::plugin::PluginId("ui-data-rule"));
        assert_eq!(removed, 1);
        assert!(app.extensions().items(&UI_DATA_RULE_EP).is_empty());
        let _ = Provider("unused");
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn snapshot_merge_missing_never_overrides_existing_entries() {
        let mut base = DataSink::new();
        base.put(SELECTION, "base".to_string());
        let mut snapshot = base.snapshot();
        let mut extra = DataSink::new();
        extra.put(SELECTION, "rule".to_string());
        let rule_key: DataKey<u32> = DataKey::new("rule.only");
        extra.put(rule_key, 7);
        let added = snapshot.merge_missing(&extra.snapshot());
        assert_eq!(added, 1);
        assert_eq!(snapshot.get(SELECTION).map(String::as_str), Some("base"));
        assert_eq!(snapshot.get(rule_key), Some(&7));
    }
}
