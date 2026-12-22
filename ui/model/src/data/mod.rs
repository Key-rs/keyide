//! UI 数据上下文实现（UIF-1）：`SimpleDataContext` / `CustomizedDataContext` / `DataManager`。
//!
//! 平台契约在 `keyide_platform::ui::data`；本模块提供可复用实现与规则应用（规则不能覆盖已有数据）。

use std::any::Any;
use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::ui::data::{
    DataContext, DataKey, DataProvider, DataSink, DataSnapshot, UI_DATA_RULE_EP, UiDataProvider,
    UiDataRuleRef,
};

use crate::context::UiContext;

/// 简单数据上下文：持有一份不可变快照。
#[derive(Clone, Default)]
pub struct SimpleDataContext {
    snapshot: DataSnapshot,
}

impl SimpleDataContext {
    pub fn new(snapshot: DataSnapshot) -> Self {
        Self { snapshot }
    }

    pub fn from_sink(sink: DataSink) -> Self {
        Self {
            snapshot: sink.into_snapshot(),
        }
    }

    pub fn from_provider(provider: &dyn UiDataProvider) -> Self {
        let mut sink = DataSink::new();
        provider.ui_data_snapshot(&mut sink);
        Self::from_sink(sink)
    }

    pub fn from_providers(providers: &[Rc<dyn UiDataProvider>]) -> Self {
        let mut sink = DataSink::new();
        for provider in providers {
            provider.ui_data_snapshot(&mut sink);
        }
        Self::from_sink(sink)
    }

    pub fn snapshot(&self) -> &DataSnapshot {
        &self.snapshot
    }
}

impl DataProvider for SimpleDataContext {
    fn get_data(&self, data_id: &str) -> Option<&(dyn Any + 'static)> {
        self.snapshot.get_data(data_id)
    }
}

/// 定制数据上下文：在父上下文之上覆盖/补充数据（含显式空值阻断回退）。
pub struct CustomizedDataContext {
    parent: Rc<dyn DataContext>,
    custom: DataSnapshot,
}

impl CustomizedDataContext {
    pub fn new(parent: Rc<dyn DataContext>) -> Self {
        Self {
            parent,
            custom: DataSnapshot::empty(),
        }
    }

    pub fn from_snapshot(parent: Rc<dyn DataContext>, custom: DataSnapshot) -> Self {
        Self { parent, custom }
    }

    pub fn customized(parent: Rc<dyn DataContext>, customize: impl FnOnce(&mut DataSink)) -> Self {
        let mut sink = DataSink::new();
        customize(&mut sink);
        Self::from_snapshot(parent, sink.into_snapshot())
    }

    pub fn with<T: 'static>(self, key: DataKey<T>, value: T) -> Self {
        let mut sink = DataSink::new();
        sink.put_snapshot(&self.custom);
        sink.put(key, value);
        Self::from_snapshot(self.parent, sink.into_snapshot())
    }

    pub fn with_null<T: 'static>(self, key: DataKey<T>) -> Self {
        let mut sink = DataSink::new();
        sink.put_snapshot(&self.custom);
        sink.put_null(key);
        Self::from_snapshot(self.parent, sink.into_snapshot())
    }

    pub fn custom_snapshot(&self) -> &DataSnapshot {
        &self.custom
    }
}

impl DataProvider for CustomizedDataContext {
    fn get_data(&self, data_id: &str) -> Option<&(dyn Any + 'static)> {
        if self.custom.contains_key(data_id) {
            // 显式空值也在这里截断，不再回退父上下文。
            return self.custom.get_data(data_id);
        }
        self.parent.get_data(data_id)
    }
}

/// 数据管理器：按 provider 顺序构建 UI 快照，再应用 `UiDataRule`。
///
/// - provider 按传入顺序调用，后调用者覆盖先调用者（焦点链：根 → … → 焦点组件放最后）；
/// - 规则基于基础快照计算，只能补充缺失 key，不能覆盖基础数据或先前规则（非递归）；
/// - 规则来源可以是显式注册，或 `Application` 上的 `keyide.uiDataRule` EP。
#[derive(Clone, Default)]
pub struct DataManager {
    rules: Vec<UiDataRuleRef>,
}

impl DataManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_rules(rules: impl IntoIterator<Item = UiDataRuleRef>) -> Self {
        Self {
            rules: rules.into_iter().collect(),
        }
    }

    pub fn from_application(application: &Application) -> Self {
        let rules = application
            .extensions()
            .items(&UI_DATA_RULE_EP)
            .into_iter()
            .map(|entry| (*entry.value).clone())
            .collect();
        Self { rules }
    }

    pub fn add_rule(&mut self, rule: UiDataRuleRef) -> &mut Self {
        self.rules.push(rule);
        self
    }

    pub fn rules(&self) -> &[UiDataRuleRef] {
        &self.rules
    }

    /// 构建只读快照：provider 覆盖写入；规则只补缺失 key。
    pub fn build_snapshot(&self, providers: &[Rc<dyn UiDataProvider>]) -> DataSnapshot {
        let mut sink = DataSink::new();
        for provider in providers {
            provider.ui_data_snapshot(&mut sink);
        }
        let base = sink.into_snapshot();
        if self.rules.is_empty() {
            return base;
        }
        let mut result = base.clone();
        for rule in &self.rules {
            let mut rule_sink = DataSink::new();
            rule.ui_data_snapshot(&mut rule_sink, &base);
            let rule_snapshot = rule_sink.into_snapshot();
            result.merge_missing(&rule_snapshot);
        }
        result
    }

    pub fn build_context(&self, providers: &[Rc<dyn UiDataProvider>], revision: u64) -> UiContext {
        UiContext::from_snapshot(self.build_snapshot(providers), revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::ui::data::{SELECTION, UiDataRule};
    use std::cell::Cell;

    struct SelectionProvider(&'static str);

    impl UiDataProvider for SelectionProvider {
        fn ui_data_snapshot(&self, sink: &mut DataSink) {
            sink.put(SELECTION, self.0.to_string());
        }
    }

    struct AddingRule {
        key: DataKey<String>,
        value: &'static str,
        calls: Rc<Cell<u32>>,
    }

    impl UiDataRule for AddingRule {
        fn ui_data_snapshot(&self, sink: &mut DataSink, snapshot: &DataSnapshot) {
            self.calls.set(self.calls.get() + 1);
            assert!(snapshot.get(SELECTION).is_some());
            sink.put(self.key, self.value.to_string());
            sink.put(SELECTION, "must-not-override".to_string());
        }
    }

    #[test]
    fn later_providers_override_earlier_ones() {
        let providers: Vec<Rc<dyn UiDataProvider>> = vec![
            Rc::new(SelectionProvider("root")),
            Rc::new(SelectionProvider("focused")),
        ];
        let context = DataManager::new().build_context(&providers, 7);
        assert_eq!(context.revision(), 7);
        assert_eq!(context.data(SELECTION).map(String::as_str), Some("focused"));
    }

    #[test]
    fn rules_add_missing_data_and_never_override_base_or_each_other() {
        let key: DataKey<String> = DataKey::new("rule.value");
        let calls = Rc::new(Cell::new(0));
        let rules: Vec<UiDataRuleRef> = vec![
            Rc::new(AddingRule {
                key,
                value: "first",
                calls: Rc::clone(&calls),
            }),
            Rc::new(AddingRule {
                key,
                value: "second",
                calls: Rc::clone(&calls),
            }),
        ];
        let manager = DataManager::with_rules(rules);
        let providers: Vec<Rc<dyn UiDataProvider>> = vec![Rc::new(SelectionProvider("base"))];
        let snapshot = manager.build_snapshot(&providers);
        assert_eq!(calls.get(), 2);
        assert_eq!(snapshot.get(SELECTION).map(String::as_str), Some("base"));
        assert_eq!(snapshot.get(key).map(String::as_str), Some("first"));
    }

    #[test]
    fn customized_context_overrides_and_explicit_null_blocks_parent() {
        let mut sink = DataSink::new();
        sink.put(SELECTION, "parent".to_string());
        let parent: Rc<dyn DataContext> = Rc::new(SimpleDataContext::from_sink(sink));
        let customized = CustomizedDataContext::new(parent).with(SELECTION, "child".to_string());
        assert_eq!(
            customized
                .get_data(SELECTION.id())
                .and_then(|value| value.downcast_ref::<String>())
                .map(String::as_str),
            Some("child")
        );
        let blocked =
            CustomizedDataContext::new(Rc::new(SimpleDataContext::default())).with_null(SELECTION);
        assert!(blocked.get_data(SELECTION.id()).is_none());

        let mut parent_sink = DataSink::new();
        parent_sink.put(SELECTION, "parent".to_string());
        let parent: Rc<dyn DataContext> = Rc::new(SimpleDataContext::from_sink(parent_sink));
        let blocked = CustomizedDataContext::new(parent).with_null(SELECTION);
        assert!(
            blocked.get_data(SELECTION.id()).is_none(),
            "显式空值应阻断父上下文"
        );
    }

    #[test]
    fn application_rule_ep_is_loaded_into_data_manager() {
        let app = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-data-manager-{}", std::process::id())),
        );
        keyide_platform::ui::data::declare_extensions(&app).expect("声明 uiDataRule EP");
        let manager = DataManager::from_application(&app);
        assert!(manager.rules().is_empty());
    }
}
