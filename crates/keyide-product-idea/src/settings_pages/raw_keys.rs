//! 声明式 raw 设置键层（新页面公共框架）：`RawKeySet` 统一注册 schema、读取默认值、
//! 校验与生成稀疏 Apply 更新，替代每页手写 `register_raw`/`storage_key`/`build_updates` 样板。
//!
//! 只依赖平台 `SettingsService` 与 `serde_json::Value`，不涉及 gpui 类型；所有值仍按真实
//! key / 作用域（Application/Project）经平台事务校验与持久化，不伪造存储。

// 框架 API 供后续新页面使用；当前示范页只覆盖其中一部分。
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsError, SettingsService};

type Validator = Rc<dyn Fn(&Value) -> Result<(), String>>;

/// 单个 raw 设置键：真实 key、作用域、默认值与校验器。
#[derive(Clone)]
pub(super) struct RawKeySpec {
    pub field: String,
    pub key: String,
    pub scope: SettingScope,
    pub default: Value,
    validator: Validator,
}

impl RawKeySpec {
    pub(super) fn new(
        field: impl Into<String>,
        key: impl Into<String>,
        scope: SettingScope,
        default: Value,
        validator: impl Fn(&Value) -> Result<(), String> + 'static,
    ) -> Self {
        Self {
            field: field.into(),
            key: key.into(),
            scope,
            default,
            validator: Rc::new(validator),
        }
    }

    pub(super) fn validate(&self, value: &Value) -> Result<(), String> {
        (self.validator)(value)
    }

    /// 注册到设置服务；重复注册（重开/重建页面）视为幂等成功，其余错误向上返回。
    pub(super) fn register(&self, settings: &SettingsService, owner: &str) -> Result<(), String> {
        let validator = Rc::clone(&self.validator);
        match settings.register_raw(
            self.key.clone(),
            owner,
            self.scope,
            self.default.clone(),
            move |value| validator(value),
        ) {
            Ok(()) | Err(SettingsError::DuplicateKey { .. }) => Ok(()),
            Err(error) => Err(format!("注册设置 {} 失败: {error}", self.key)),
        }
    }

    /// 读取有效值；未注册/读取失败/存储值不满足当前 schema 时回退默认值。
    pub(super) fn load(&self, settings: Option<&SettingsService>) -> Value {
        settings
            .and_then(|service| service.get_raw(&self.key).ok())
            .filter(|value| self.validate(value).is_ok())
            .unwrap_or_else(|| self.default.clone())
    }
}

/// 一页的 raw 键集合：共享 key 前缀，字段 id 即后缀。
#[derive(Clone, Default)]
pub(super) struct RawKeySet {
    prefix: String,
    specs: Vec<RawKeySpec>,
}

impl RawKeySet {
    pub(super) fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
            specs: Vec::new(),
        }
    }

    pub(super) fn prefix(&self) -> &str {
        &self.prefix
    }

    pub(super) fn key_of(&self, field: &str) -> String {
        format!("{}.{}", self.prefix, field)
    }

    pub(super) fn push(
        mut self,
        field: &str,
        scope: SettingScope,
        default: Value,
        validator: impl Fn(&Value) -> Result<(), String> + 'static,
    ) -> Self {
        let key = self.key_of(field);
        self.specs
            .push(RawKeySpec::new(field, key, scope, default, validator));
        self
    }

    pub(super) fn bool(self, field: &str, scope: SettingScope, default: bool) -> Self {
        self.push(field, scope, Value::Bool(default), |value| {
            value
                .is_boolean()
                .then_some(())
                .ok_or_else(|| "需要布尔值".to_string())
        })
    }

    pub(super) fn string(self, field: &str, scope: SettingScope, default: &str) -> Self {
        self.push(field, scope, Value::String(default.to_string()), |value| {
            value
                .is_string()
                .then_some(())
                .ok_or_else(|| "需要字符串".to_string())
        })
    }

    pub(super) fn int(self, field: &str, scope: SettingScope, default: i64) -> Self {
        self.push(field, scope, Value::from(default), |value| {
            value
                .as_i64()
                .is_some()
                .then_some(())
                .ok_or_else(|| "需要整数".to_string())
        })
    }

    pub(super) fn choice(
        self,
        field: &str,
        scope: SettingScope,
        default: &str,
        allowed: &'static [&'static str],
    ) -> Self {
        self.push(
            field,
            scope,
            Value::String(default.to_string()),
            move |value| match value.as_str() {
                Some(text) if allowed.contains(&text) => Ok(()),
                Some(text) => Err(format!("无效的取值: {text}")),
                None => Err("需要字符串".to_string()),
            },
        )
    }

    /// 任意 JSON 值 + 自定义 schema 校验（对象/数组/嵌套字段等复杂键）。
    pub(super) fn value(
        self,
        field: &str,
        scope: SettingScope,
        default: Value,
        validator: impl Fn(&Value) -> Result<(), String> + 'static,
    ) -> Self {
        self.push(field, scope, default, validator)
    }

    pub(super) fn specs(&self) -> impl Iterator<Item = &RawKeySpec> {
        self.specs.iter()
    }

    pub(super) fn spec(&self, field: &str) -> Option<&RawKeySpec> {
        self.specs.iter().find(|spec| spec.field == field)
    }

    /// 按字段顺序向设置服务注册全部键（owner 统一 `idea.settings`）。
    pub(super) fn register(&self, settings: Option<&SettingsService>) -> Result<(), String> {
        let Some(settings) = settings else {
            return Ok(());
        };
        for spec in &self.specs {
            spec.register(settings, super::generic::STORAGE_PREFIX)?;
        }
        Ok(())
    }

    /// 读取全部键的当前有效值（含默认值），以字段 id 为键。
    pub(super) fn load_all(&self, settings: Option<&SettingsService>) -> BTreeMap<String, Value> {
        self.specs
            .iter()
            .map(|spec| (spec.field.clone(), spec.load(settings)))
            .collect()
    }

    /// 校验整页草稿值（按字段顺序，返回首个失败消息）。
    pub(super) fn validate_all(&self, values: &BTreeMap<String, Value>) -> Result<(), String> {
        for spec in &self.specs {
            if let Some(value) = values.get(&spec.field) {
                spec.validate(value)?;
            } else {
                return Err("设置项缺少值".to_string());
            }
        }
        Ok(())
    }

    /// 稀疏更新：只输出相对基线发生变化的键（保持声明顺序）。
    pub(super) fn build_updates(
        &self,
        current: &BTreeMap<String, Value>,
        baseline: &BTreeMap<String, Value>,
    ) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        for spec in &self.specs {
            let Some(value) = current.get(&spec.field) else {
                continue;
            };
            if baseline.get(&spec.field) == Some(value) {
                continue;
            }
            updates.push((spec.key.clone(), spec.scope, value.clone()));
        }
        updates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::serde_json::json;

    #[test]
    fn raw_key_set_defaults_validate_and_diff_only_changed_fields() {
        let keys = RawKeySet::new("idea.settings.framework-test")
            .bool("enabled", SettingScope::Project, true)
            .int("limit", SettingScope::Project, 5)
            .choice(
                "mode",
                SettingScope::Application,
                "auto",
                &["auto", "manual"],
            )
            .string("label", SettingScope::Project, "alpha");
        let defaults = keys.load_all(None);
        assert_eq!(defaults.get("enabled"), Some(&json!(true)));
        assert_eq!(defaults.get("limit"), Some(&json!(5)));
        assert_eq!(defaults.get("mode"), Some(&json!("auto")));

        let mut current = defaults.clone();
        current.insert("enabled".into(), json!(false));
        current.insert("limit".into(), json!(9));
        let updates = keys.build_updates(&current, &defaults);
        assert_eq!(
            updates,
            vec![
                (
                    "idea.settings.framework-test.enabled".to_string(),
                    SettingScope::Project,
                    json!(false),
                ),
                (
                    "idea.settings.framework-test.limit".to_string(),
                    SettingScope::Project,
                    json!(9),
                ),
            ]
        );
        assert!(keys.validate_all(&current).is_ok());

        let mut bad = current.clone();
        bad.insert("mode".into(), json!("bogus"));
        assert!(keys.validate_all(&bad).unwrap_err().contains("无效的取值"));
        bad.insert("enabled".into(), json!("yes"));
        assert_eq!(keys.validate_all(&bad).unwrap_err(), "需要布尔值");
        bad.insert("enabled".into(), json!(true));
        bad.insert("mode".into(), json!("auto"));
        bad.remove("label");
        assert_eq!(keys.validate_all(&bad).unwrap_err(), "设置项缺少值");
    }
}
