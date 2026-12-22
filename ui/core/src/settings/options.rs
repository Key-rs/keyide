//! 选项级设置模型（G-2）：每个设置页的选项描述、默认值、作用域、持久化 key、
//! 校验、启用/可见联动、脏标记、错误集合与 Apply/Reset/Cancel 生命周期。
//!
//! 复用 `keyide_platform::settings::SettingsService` 的 raw schema、校验与事务能力；
//! 不另造存储。

use std::collections::BTreeMap;

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsError, SettingsService};
use keyide_platform::ui::settings::{
    SettingsOptionControl, SettingsOptionDescriptor, SettingsOptionValue,
};

/// 单个选项的运行时状态。
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsOptionState {
    pub descriptor: SettingsOptionDescriptor,
    pub value: SettingsOptionValue,
    pub saved: SettingsOptionValue,
    pub error: Option<String>,
}

impl SettingsOptionState {
    pub fn new(descriptor: SettingsOptionDescriptor) -> Self {
        let default = descriptor.default.clone();
        Self {
            descriptor,
            value: default.clone(),
            saved: default,
            error: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.value != self.saved
    }
}

/// 选项级搜索命中。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionSearchHit {
    pub page_id: String,
    pub option_id: String,
    pub label: String,
    pub description: String,
}

/// 选项级持久化后端（`SettingsService` 的薄封装，便于无服务测试）。
pub trait OptionPersistence {
    fn read(&self, key: &str, scope: SettingScope) -> Result<Option<SettingsOptionValue>, String>;
    fn write(
        &mut self,
        key: &str,
        scope: SettingScope,
        value: &SettingsOptionValue,
    ) -> Result<(), String>;
}

/// 选项级编辑器模型（对应一个 Configurable 的选项集合）。
pub struct SettingsOptionsModel {
    page_id: String,
    owner: String,
    options: Vec<SettingsOptionState>,
}

impl SettingsOptionsModel {
    pub fn new(
        page_id: impl Into<String>,
        descriptors: impl IntoIterator<Item = SettingsOptionDescriptor>,
    ) -> Self {
        let page_id = page_id.into();
        Self {
            owner: page_id.clone(),
            page_id,
            options: descriptors
                .into_iter()
                .map(SettingsOptionState::new)
                .collect(),
        }
    }

    pub fn page_id(&self) -> &str {
        &self.page_id
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn options(&self) -> &[SettingsOptionState] {
        &self.options
    }

    pub fn option(&self, id: &str) -> Option<&SettingsOptionState> {
        self.options.iter().find(|state| state.descriptor.id == id)
    }

    fn option_index(&self, id: &str) -> Option<usize> {
        self.options
            .iter()
            .position(|state| state.descriptor.id == id)
    }

    /// 持久化 key（显式 `persist_key` 或 `<page_id>.<option_id>`）。
    pub fn storage_key(&self, id: &str) -> Option<String> {
        self.option(id)
            .map(|state| state.descriptor.storage_key(&self.page_id))
    }

    /// 把全部选项注册为 raw 设置 schema（已注册视为幂等）。
    pub fn register_schema(&self, service: &SettingsService) -> Result<(), String> {
        for state in &self.options {
            let key = state.descriptor.storage_key(&self.page_id);
            let control = state.descriptor.control.clone();
            let default = state.descriptor.default.to_json();
            let result = service.register_raw(
                key.clone(),
                self.owner.clone(),
                state.descriptor.scope,
                default,
                move |raw: &Value| {
                    let value = SettingsOptionValue::from_json(raw)
                        .ok_or_else(|| "选项值类型不受支持".to_string())?;
                    control.accepts(&value)
                },
            );
            match result {
                Ok(()) => {}
                Err(SettingsError::DuplicateKey { .. }) => {}
                Err(error) => return Err(format!("注册选项 {key} 失败: {error}")),
            }
        }
        Ok(())
    }

    /// 从服务读取全部选项当前有效值；缺失/非法值退回默认值。
    pub fn load_from(&mut self, service: &SettingsService) {
        for state in &mut self.options {
            let key = state.descriptor.storage_key(&self.page_id);
            let loaded = match service.get_raw(&key) {
                Ok(raw) => SettingsOptionValue::from_json(&raw)
                    .filter(|value| state.descriptor.validate_value(value).is_ok())
                    .unwrap_or_else(|| state.descriptor.default.clone()),
                Err(_) => state.descriptor.default.clone(),
            };
            state.saved = loaded.clone();
            state.value = loaded;
            state.error = None;
        }
    }

    /// 从任意 `OptionPersistence` 读取（测试/替代后端）。
    pub fn load_from_persistence(&mut self, persistence: &dyn OptionPersistence) {
        for state in &mut self.options {
            let key = state.descriptor.storage_key(&self.page_id);
            let loaded = persistence
                .read(&key, state.descriptor.scope)
                .ok()
                .flatten()
                .filter(|value| state.descriptor.validate_value(value).is_ok())
                .unwrap_or_else(|| state.descriptor.default.clone());
            state.saved = loaded.clone();
            state.value = loaded;
            state.error = None;
        }
    }

    /// 按联动（`linked_to`）与静态 `enabled`/`visible` 计算选项是否可编辑。
    pub fn is_enabled(&self, id: &str) -> bool {
        let mut visiting = Vec::new();
        self.is_enabled_inner(id, &mut visiting)
    }

    fn is_enabled_inner(&self, id: &str, visiting: &mut Vec<String>) -> bool {
        let Some(state) = self.option(id) else {
            return false;
        };
        if !state.descriptor.enabled {
            return false;
        }
        let Some(source_id) = state.descriptor.linked_to.as_deref() else {
            return true;
        };
        if visiting.iter().any(|item| item == id) {
            return true;
        }
        visiting.push(id.to_string());
        if !self.is_enabled_inner(source_id, visiting) {
            return false;
        }
        match self.option(source_id).map(|source| &source.value) {
            Some(SettingsOptionValue::Bool(flag)) => *flag,
            Some(SettingsOptionValue::Text(text)) => !text.trim().is_empty(),
            Some(SettingsOptionValue::Int(number)) => *number != 0,
            None => false,
        }
    }

    pub fn is_visible(&self, id: &str) -> bool {
        self.option(id)
            .is_some_and(|state| state.descriptor.visible)
    }

    pub fn value(&self, id: &str) -> Option<&SettingsOptionValue> {
        self.option(id).map(|state| &state.value)
    }

    pub fn value_text(&self, id: &str) -> Option<String> {
        self.value(id).map(SettingsOptionValue::display_text)
    }

    /// 设置选项值：禁用/未知/校验失败返回 `Err` 并记录错误；成功返回是否相对已保存值发生变化。
    pub fn set_value(&mut self, id: &str, value: SettingsOptionValue) -> Result<bool, String> {
        let Some(index) = self.option_index(id) else {
            return Err(format!("未知设置选项 {id}"));
        };
        if !self.is_enabled(id) {
            let message = format!("选项 {id} 当前已禁用");
            self.options[index].error = Some(message.clone());
            return Err(message);
        }
        if let Err(message) = self.options[index].descriptor.validate_value(&value) {
            self.options[index].error = Some(message.clone());
            return Err(message);
        }
        self.options[index].value = value;
        self.options[index].error = None;
        Ok(self.options[index].is_dirty())
    }

    /// 清空某选项错误（用户编辑时）。
    pub fn clear_error(&mut self, id: &str) {
        if let Some(index) = self.option_index(id) {
            self.options[index].error = None;
        }
    }

    pub fn is_modified(&self) -> bool {
        self.options.iter().any(SettingsOptionState::is_dirty)
    }

    pub fn dirty_ids(&self) -> Vec<String> {
        self.options
            .iter()
            .filter(|state| state.is_dirty())
            .map(|state| state.descriptor.id.clone())
            .collect()
    }

    pub fn errors(&self) -> BTreeMap<String, String> {
        self.options
            .iter()
            .filter_map(|state| {
                state
                    .error
                    .as_ref()
                    .map(|error| (state.descriptor.id.clone(), error.clone()))
            })
            .collect()
    }

    pub fn error_for(&self, id: &str) -> Option<&str> {
        self.option(id).and_then(|state| state.error.as_deref())
    }

    /// 校验全部启用选项（含禁用选项的类型检查但不阻塞）；返回首个错误（选项 id, 文案）。
    pub fn validate(&mut self) -> Result<(), (String, String)> {
        let mut first_error: Option<(String, String)> = None;
        for index in 0..self.options.len() {
            let id = self.options[index].descriptor.id.clone();
            if !self.is_enabled(&id) {
                self.options[index].error = None;
                continue;
            }
            let validation = self.options[index]
                .descriptor
                .validate_value(&self.options[index].value);
            match validation {
                Ok(()) => {
                    self.options[index].error = None;
                }
                Err(message) => {
                    self.options[index].error = Some(message.clone());
                    if first_error.is_none() {
                        first_error = Some((id, message));
                    }
                }
            }
        }
        match first_error {
            Some((id, message)) => Err((id, message)),
            None => Ok(()),
        }
    }

    /// 把当前值记为已保存（宿主完成外部写盘后调用，不触碰持久化）。
    pub fn mark_saved(&mut self) {
        for state in &mut self.options {
            state.saved = state.value.clone();
            state.error = None;
        }
    }

    /// 应用全部脏选项：校验 → 事务写盘（`SettingsService`）→ 标记已保存。
    pub fn apply(&mut self, service: &SettingsService) -> Result<Vec<String>, (String, String)> {
        self.validate()?;
        let dirty: Vec<(usize, String, SettingScope, SettingsOptionValue)> = self
            .options
            .iter()
            .enumerate()
            .filter(|(_, state)| state.is_dirty())
            .map(|(index, state)| {
                (
                    index,
                    state.descriptor.storage_key(&self.page_id),
                    state.descriptor.scope,
                    state.value.clone(),
                )
            })
            .collect();
        if dirty.is_empty() {
            return Ok(Vec::new());
        }
        let transaction_result = service.transaction(|tx| {
            for (_, key, scope, value) in &dirty {
                tx.set_raw(key, *scope, value.to_json())?;
            }
            Ok(())
        });
        if let Err(error) = transaction_result {
            let (index, key, _, _) = &dirty[0];
            let message = format!("保存 {key} 失败: {error}");
            self.options[*index].error = Some(message.clone());
            return Err((self.options[*index].descriptor.id.clone(), message));
        }
        let mut applied = Vec::new();
        for (index, _, _, value) in dirty {
            self.options[index].saved = value;
            applied.push(self.options[index].descriptor.id.clone());
        }
        Ok(applied)
    }

    /// 以自定义后端应用（测试/替代存储；同样先校验，失败不改 saved）。
    pub fn apply_to_persistence(
        &mut self,
        persistence: &mut dyn OptionPersistence,
    ) -> Result<Vec<String>, (String, String)> {
        self.validate()?;
        let mut applied = Vec::new();
        for state in &mut self.options {
            if !state.is_dirty() {
                continue;
            }
            let key = state.descriptor.storage_key(&self.page_id);
            if let Err(error) = persistence.write(&key, state.descriptor.scope, &state.value) {
                let id = state.descriptor.id.clone();
                state.error = Some(error.clone());
                return Err((id, error));
            }
            state.saved = state.value.clone();
            applied.push(state.descriptor.id.clone());
        }
        Ok(applied)
    }

    /// 恢复已保存的值（Reset/Cancel/离开页面放弃草稿）：丢弃未保存修改与错误。
    pub fn restore_saved(&mut self) {
        for state in &mut self.options {
            state.value = state.saved.clone();
            state.error = None;
        }
    }

    /// `restore_saved` 的别名（Reset 按钮）。
    pub fn reset(&mut self) {
        self.restore_saved();
    }

    /// 从持久化重新加载并覆盖已保存值（外部修改事件/重新打开页面）。
    pub fn reload(&mut self, service: &SettingsService) {
        self.load_from(service);
    }

    /// 选项级搜索：逗号/空格分词全部命中（id、标签、描述、帮助、关键词、当前值）。
    pub fn search(&self, query: &str) -> Vec<OptionSearchHit> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|token| token.to_lowercase())
            .collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        self.options
            .iter()
            .filter_map(|state| {
                let haystack = format!(
                    "{} {} {}",
                    state.descriptor.search_text(),
                    state.value.display_text(),
                    state.error.clone().unwrap_or_default()
                )
                .to_lowercase();
                if tokens.iter().all(|token| haystack.contains(token)) {
                    Some(OptionSearchHit {
                        page_id: self.page_id.clone(),
                        option_id: state.descriptor.id.clone(),
                        label: state.descriptor.label.clone(),
                        description: state.descriptor.description.clone(),
                    })
                } else {
                    None
                }
            })
            .collect()
    }
}

/// 选项控件类型校验辅助（供宿主渲染层按控件类型选择组件）。
pub fn option_control_kind(control: &SettingsOptionControl) -> &'static str {
    control.kind_label()
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::settings::SettingsStore;
    use std::cell::RefCell;

    fn sample_descriptors() -> Vec<SettingsOptionDescriptor> {
        vec![
            SettingsOptionDescriptor::new(
                "enabled",
                "启用代理",
                SettingsOptionControl::CheckBox,
                SettingsOptionValue::Bool(false),
            )
            .with_persist_key("test.options.enabled"),
            SettingsOptionDescriptor::new(
                "host",
                "代理主机",
                SettingsOptionControl::Text,
                SettingsOptionValue::Text(String::new()),
            )
            .with_persist_key("test.options.host")
            .with_description("HTTP 代理主机名")
            .with_keywords(["proxy", "host"])
            .linked_to("enabled"),
            SettingsOptionDescriptor::new(
                "port",
                "端口",
                SettingsOptionControl::Integer { min: 1, max: 65535 },
                SettingsOptionValue::Int(8080),
            )
            .with_persist_key("test.options.port")
            .with_scope(SettingScope::Project)
            .linked_to("enabled"),
            SettingsOptionDescriptor::new(
                "mode",
                "模式",
                SettingsOptionControl::RadioGroup(vec!["自动".to_string(), "手动".to_string()]),
                SettingsOptionValue::Text("自动".to_string()),
            )
            .with_persist_key("test.options.mode")
            .with_help("决定检测方式"),
        ]
    }

    fn temp_service(name: &str) -> (SettingsService, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("keyide-ui-options-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let service = SettingsService::new();
        service.attach_store(
            SettingScope::Application,
            SettingsStore::new(dir.join("app")),
        );
        service.attach_store(SettingScope::Project, SettingsStore::new(dir.join("proj")));
        (service, dir)
    }

    #[test]
    fn option_model_linkage_validation_dirty_apply_reset_and_reload() {
        let (service, dir) = temp_service("lifecycle");
        let descriptors = sample_descriptors();
        assert!(descriptors.iter().all(|d| d.validate_definition().is_ok()));
        let mut model = SettingsOptionsModel::new("proxy.page", descriptors);
        model.register_schema(&service).expect("注册 schema");
        // 重复注册幂等
        model.register_schema(&service).expect("重复注册");
        model.load_from(&service);
        assert!(!model.is_modified());
        assert!(model.is_enabled("enabled"));
        assert!(!model.is_enabled("host"), "联动源 false 时目标禁用");
        assert_eq!(model.value_text("port").as_deref(), Some("8080"));

        // 禁用选项拒绝修改并记录错误
        assert!(
            model
                .set_value("host", SettingsOptionValue::Text("proxy.local".into()))
                .is_err()
        );
        assert!(model.error_for("host").is_some());
        model.restore_saved();
        assert!(model.error_for("host").is_none());

        // 启用代理后主机/端口可编辑并校验类型/选项
        assert_eq!(
            model.set_value("enabled", SettingsOptionValue::Bool(true)),
            Ok(true)
        );
        assert!(model.is_enabled("host"));
        assert_eq!(
            model.set_value("host", SettingsOptionValue::Text("proxy.local".into())),
            Ok(true)
        );
        assert!(
            model
                .set_value("port", SettingsOptionValue::Int(0))
                .is_err()
        );
        assert!(model.error_for("port").is_some());
        assert_eq!(
            model.set_value("port", SettingsOptionValue::Int(3128)),
            Ok(true)
        );
        assert_eq!(model.errors().len(), 0);
        assert!(
            model
                .set_value("mode", SettingsOptionValue::Text("不存在".into()))
                .is_err()
        );
        assert!(model.is_modified());
        assert_eq!(model.dirty_ids(), vec!["enabled", "host", "port"]);
        let mut expected_errors = BTreeMap::new();
        expected_errors.insert("mode".to_string(), "无效选项 \"不存在\"".to_string());
        assert_eq!(model.errors(), expected_errors);

        // Apply 事务写盘并清脏
        let applied = model.apply(&service).expect("apply");
        assert_eq!(applied, vec!["enabled", "host", "port"]);
        assert!(!model.is_modified());
        assert_eq!(
            service.get_raw("test.options.enabled").unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            service.get_raw("test.options.host").unwrap(),
            Value::String("proxy.local".into())
        );
        assert_eq!(
            service.get_raw("test.options.port").unwrap(),
            Value::from(3128)
        );

        // 修改后 Reset 恢复已保存值；Cancel 语义同此
        model
            .set_value("port", SettingsOptionValue::Int(9999))
            .unwrap();
        assert!(model.is_modified());
        model.reset();
        assert_eq!(model.value_text("port").as_deref(), Some("3128"));
        assert!(!model.is_modified());

        // 重新加载读回持久化值（Project 作用域独立存储）
        model
            .set_value("port", SettingsOptionValue::Int(1080))
            .unwrap();
        model.apply(&service).unwrap();
        let mut reopened = SettingsOptionsModel::new("proxy.page", sample_descriptors());
        reopened.register_schema(&service).unwrap();
        reopened.load_from(&service);
        assert_eq!(reopened.value_text("port").as_deref(), Some("1080"));
        assert_eq!(reopened.value_text("enabled").as_deref(), Some("true"));
        assert_eq!(reopened.value_text("mode").as_deref(), Some("自动"));

        // 选项级搜索命中（关键词/当前值/帮助）
        let hits = model.search("proxy host");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].option_id, "host");
        assert_eq!(hits[0].page_id, "proxy.page");
        assert_eq!(model.search("检测方式")[0].option_id, "mode");
        assert!(model.search("   ").is_empty());
        assert!(model.search("nothing-matches").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn option_model_custom_persistence_failure_keeps_dirty_and_saved() {
        struct FailingStore {
            writes: RefCell<Vec<String>>,
            fail_key: &'static str,
        }
        impl OptionPersistence for FailingStore {
            fn read(
                &self,
                _: &str,
                _: SettingScope,
            ) -> Result<Option<SettingsOptionValue>, String> {
                Ok(None)
            }
            fn write(
                &mut self,
                key: &str,
                _: SettingScope,
                _: &SettingsOptionValue,
            ) -> Result<(), String> {
                if key == self.fail_key {
                    return Err("只读存储".to_string());
                }
                self.writes.borrow_mut().push(key.to_string());
                Ok(())
            }
        }
        let mut model = SettingsOptionsModel::new("p", sample_descriptors());
        model
            .set_value("enabled", SettingsOptionValue::Bool(true))
            .unwrap();
        model
            .set_value("host", SettingsOptionValue::Text("h".into()))
            .unwrap();
        let mut store = FailingStore {
            writes: RefCell::new(Vec::new()),
            fail_key: "test.options.host",
        };
        let error = model.apply_to_persistence(&mut store).unwrap_err();
        assert_eq!(error.0, "host");
        assert!(model.is_modified());
        // 失败选项保持脏态与已保存默认值；先前已成功写入的选项保存态更新
        let host = model.option("host").unwrap();
        assert_eq!(host.saved, SettingsOptionValue::Text(String::new()));
        assert!(host.is_dirty());
        assert_eq!(
            model.option("enabled").unwrap().saved,
            SettingsOptionValue::Bool(true)
        );
        // 修复后重试成功（只重试仍未保存的 host）
        store.fail_key = "unused";
        let applied = model.apply_to_persistence(&mut store).unwrap();
        assert_eq!(applied, vec!["host"]);
        assert_eq!(store.writes.borrow().len(), 2);
        assert!(!model.is_modified());
    }
}
