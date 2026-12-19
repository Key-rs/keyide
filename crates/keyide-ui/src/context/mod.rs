//! UI 上下文快照（UIF-1）：`UiContext` 封装不可变 `DataSnapshot` + revision。
//!
//! 焦点链组装由产品/组件提供 `UiDataProvider` 层，`DataManager` 按顺序合成快照并应用
//! `UiDataRule`；`UiContext` 提供类型安全读取与定制上下文能力。

use std::any::Any;
use std::rc::Rc;

use keyide_platform::ui::data::{DataKey, DataProvider, DataSink, DataSnapshot};

#[derive(Clone)]
pub struct UiContext {
    snapshot: Rc<DataSnapshot>,
    revision: u64,
}

impl Default for UiContext {
    fn default() -> Self {
        Self::empty()
    }
}

impl UiContext {
    pub fn new(snapshot: DataSnapshot, revision: u64) -> Self {
        Self {
            snapshot: Rc::new(snapshot),
            revision,
        }
    }

    pub fn from_snapshot(snapshot: DataSnapshot, revision: u64) -> Self {
        Self::new(snapshot, revision)
    }

    pub fn empty() -> Self {
        Self::new(DataSnapshot::empty(), 0)
    }

    pub fn snapshot(&self) -> &DataSnapshot {
        &self.snapshot
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn contains_key(&self, key_id: &str) -> bool {
        self.snapshot.contains_key(key_id)
    }

    pub fn data<T: 'static>(&self, key: DataKey<T>) -> Option<&T> {
        self.snapshot.get(key)
    }

    pub fn value<T: Clone + 'static>(&self, key: DataKey<T>) -> Option<T> {
        self.snapshot.get(key).cloned()
    }

    /// 在现有快照上定制一条数据（返回新 revision）。
    pub fn with<T: 'static>(&self, key: DataKey<T>, value: T) -> Self {
        self.customized(|sink| sink.put(key, value))
    }

    pub fn with_null<T: 'static>(&self, key: DataKey<T>) -> Self {
        self.customized(|sink| sink.put_null(key))
    }

    /// 基于当前快照做任意定制（覆盖/补充/显式空值）。
    pub fn customized(&self, customize: impl FnOnce(&mut DataSink)) -> Self {
        let mut sink = DataSink::new();
        sink.put_snapshot(&self.snapshot);
        customize(&mut sink);
        Self::new(sink.into_snapshot(), self.revision.saturating_add(1))
    }
}

impl DataProvider for UiContext {
    fn get_data(&self, data_id: &str) -> Option<&(dyn Any + 'static)> {
        self.snapshot.get_data(data_id)
    }
}

/// 焦点链上下文组装辅助：把多个 `UiDataProvider` 合成一个 `UiContext`。
#[derive(Clone)]
pub struct UiContextAssembler {
    revision: u64,
}

impl UiContextAssembler {
    pub fn new(revision: u64) -> Self {
        Self { revision }
    }

    pub fn assemble(
        &self,
        providers: &[Rc<dyn keyide_platform::ui::data::UiDataProvider>],
        rules: &[keyide_platform::ui::data::UiDataRuleRef],
    ) -> UiContext {
        let manager = crate::data::DataManager::with_rules(rules.iter().cloned());
        manager.build_context(providers, self.revision)
    }

    pub fn assemble_with_manager(
        &self,
        manager: &crate::data::DataManager,
        providers: &[Rc<dyn keyide_platform::ui::data::UiDataProvider>],
    ) -> UiContext {
        manager.build_context(providers, self.revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::ui::data::{SELECTION, UiDataProvider};

    struct Text(&'static str);
    impl UiDataProvider for Text {
        fn ui_data_snapshot(&self, sink: &mut DataSink) {
            sink.put(SELECTION, self.0.to_string());
        }
    }

    #[test]
    fn context_returns_typed_values_and_customized_copy_is_isolated() {
        let mut sink = DataSink::new();
        sink.put(SELECTION, "base".to_string());
        let context = UiContext::from_snapshot(sink.into_snapshot(), 3);
        assert_eq!(context.revision(), 3);
        assert_eq!(context.data(SELECTION).map(String::as_str), Some("base"));

        let customized = context.with(SELECTION, "child".to_string());
        assert_eq!(
            customized.data(SELECTION).map(String::as_str),
            Some("child")
        );
        assert_eq!(customized.revision(), 4);
        assert_eq!(context.data(SELECTION).map(String::as_str), Some("base"));
    }

    #[test]
    fn assembler_combines_provider_layers_in_order() {
        let providers: Vec<Rc<dyn UiDataProvider>> =
            vec![Rc::new(Text("root")), Rc::new(Text("focus"))];
        let context = UiContextAssembler::new(9).assemble(&providers, &[]);
        assert_eq!(context.revision(), 9);
        assert_eq!(context.data(SELECTION).map(String::as_str), Some("focus"));
    }
}
