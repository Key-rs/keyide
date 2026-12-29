//! Settings v2 核心：typed schema、作用域合并、版本迁移、校验、变更事件、事务与导入导出。

use std::any::{Any, type_name};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{SettingScope, SettingsError, SettingsStore, validate_key};
use keyide_base::bus::{MessageBus, Subscription, Topic};

pub const SETTINGS_CHANGED: Topic<SettingsChanged> = Topic::new("keyide.settings.changed");

pub type SettingsSubscription = Subscription;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsChanged {
    pub key: String,
    pub scope: SettingScope,
    pub old_value: Option<Value>,
    pub new_value: Option<Value>,
}

pub type MigrationFn = fn(Value) -> Result<Value, String>;

/// 一次版本迁移：把同一 key 的 JSON 值从 `from_version` 升到 `to_version`。
#[derive(Clone, Copy)]
pub struct SettingMigration {
    pub from_version: u32,
    pub to_version: u32,
    apply: MigrationFn,
}

impl SettingMigration {
    pub fn new(from_version: u32, to_version: u32, apply: MigrationFn) -> Self {
        Self {
            from_version,
            to_version,
            apply,
        }
    }
}

pub type SettingValidator<T> = Rc<dyn Fn(&T) -> Result<(), String>>;

#[derive(Clone)]
pub struct SettingKey<T> {
    key: String,
    owner: String,
    scope: SettingScope,
    default: T,
    version: u32,
    migrations: Vec<SettingMigration>,
    validator: Option<SettingValidator<T>>,
}

impl<T> SettingKey<T> {
    pub fn new(
        key: impl Into<String>,
        owner: impl Into<String>,
        scope: SettingScope,
        default: T,
    ) -> Self {
        Self {
            key: key.into(),
            owner: owner.into(),
            scope,
            default,
            version: 1,
            migrations: Vec::new(),
            validator: None,
        }
    }

    pub fn with_version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    pub fn with_migration(mut self, migration: SettingMigration) -> Self {
        self.migrations.push(migration);
        self
    }

    pub fn with_validator(
        mut self,
        validator: impl Fn(&T) -> Result<(), String> + 'static,
    ) -> Self {
        self.validator = Some(Rc::new(validator));
        self
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn scope(&self) -> SettingScope {
        self.scope
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn default_value(&self) -> &T {
        &self.default
    }

    fn validate_value(&self, value: &T) -> Result<(), SettingsError> {
        if let Some(validator) = &self.validator {
            validator(value).map_err(|message| SettingsError::Validation {
                key: self.key.clone(),
                message,
            })?;
        }
        Ok(())
    }

    fn decode(&self, raw: Value, path: PathBuf) -> Result<T, SettingsError>
    where
        T: DeserializeOwned,
    {
        let (mut version, mut value) = split_envelope(raw);
        if version > self.version {
            return Err(SettingsError::FutureVersion {
                key: self.key.clone(),
                found: version,
                supported: self.version,
            });
        }
        // v2 引入前的裸 JSON 文件视作 v0；初始 v1 定义无迁移链时按 v1 读取。
        if version == 0
            && self.version == 1
            && !self
                .migrations
                .iter()
                .any(|migration| migration.from_version == 0)
        {
            version = 1;
        }
        while version < self.version {
            let Some(migration) = self
                .migrations
                .iter()
                .find(|migration| migration.from_version == version)
                .copied()
            else {
                return Err(SettingsError::MigrationMissing {
                    key: self.key.clone(),
                    from_version: version,
                    to_version: self.version,
                });
            };
            let from_version = version;
            if migration.to_version <= from_version || migration.to_version > self.version {
                return Err(SettingsError::MigrationFailed {
                    key: self.key.clone(),
                    from_version,
                    message: format!("非法迁移目标 v{}", migration.to_version),
                });
            }
            value = (migration.apply)(value).map_err(|message| SettingsError::MigrationFailed {
                key: self.key.clone(),
                from_version,
                message,
            })?;
            version = migration.to_version;
        }
        let parsed: T = serde_json::from_value(value).map_err(|err| SettingsError::Json {
            path,
            message: err.to_string(),
        })?;
        self.validate_value(&parsed)?;
        Ok(parsed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingMetadata {
    pub key: String,
    pub owner: String,
    pub scope: SettingScope,
    pub version: u32,
    pub type_name: &'static str,
}

#[derive(Clone)]
struct RegisteredSetting {
    metadata: SettingMetadata,
    definition: Rc<dyn Any>,
    validate_raw: Rc<dyn Fn(Value, PathBuf) -> Result<(), SettingsError>>,
    normalize_raw: Rc<dyn Fn(Value, PathBuf) -> Result<Value, SettingsError>>,
    default_value: Value,
}

#[derive(Clone)]
pub struct SettingsService {
    inner: Rc<SettingsServiceInner>,
}

struct SettingsServiceInner {
    registry: Rc<RefCell<BTreeMap<String, RegisteredSetting>>>,
    stores: RefCell<BTreeMap<SettingScope, SettingsStore>>,
    bus: MessageBus,
}

impl Default for SettingsService {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsService {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(SettingsServiceInner {
                registry: Rc::new(RefCell::new(BTreeMap::new())),
                stores: RefCell::new(BTreeMap::new()),
                bus: MessageBus::new(),
            }),
        }
    }

    pub fn message_bus(&self) -> &MessageBus {
        &self.inner.bus
    }

    /// 派生出共享 schema 注册表与变更总线的子服务，复制当前作用域存储并挂上新的层
    /// （例如工程服务 = 应用层 + 工程层）；子服务的读写/事件与原服务互通，但作用域存储隔离。
    pub fn child_with_store(&self, scope: SettingScope, store: SettingsStore) -> SettingsService {
        let mut stores = self.inner.stores.borrow().clone();
        stores.insert(scope, store);
        SettingsService {
            inner: Rc::new(SettingsServiceInner {
                registry: Rc::clone(&self.inner.registry),
                stores: RefCell::new(stores),
                bus: self.inner.bus.clone(),
            }),
        }
    }

    pub fn attach_store(&self, scope: SettingScope, store: SettingsStore) {
        self.inner.stores.borrow_mut().insert(scope, store);
    }

    pub fn is_registered(&self, key: &str) -> bool {
        self.inner.registry.borrow().contains_key(key)
    }

    pub fn register<T>(&self, key: &SettingKey<T>) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        validate_key(&key.key)?;
        let mut registry = self.inner.registry.borrow_mut();
        if registry.contains_key(&key.key) {
            return Err(SettingsError::DuplicateKey {
                key: key.key.clone(),
            });
        }
        let definition = Rc::new(key.clone());
        let default_value = serde_json::to_value(key.default_value()).unwrap_or(Value::Null);
        let erased: Rc<dyn Any> = definition.clone();
        let validator_definition = Rc::clone(&definition);
        let validate_raw: Rc<dyn Fn(Value, PathBuf) -> Result<(), SettingsError>> =
            Rc::new(move |raw, path| validator_definition.decode(raw, path).map(|_| ()));
        let normalize_definition = Rc::clone(&definition);
        let normalize_raw: Rc<dyn Fn(Value, PathBuf) -> Result<Value, SettingsError>> =
            Rc::new(move |raw, path| {
                let parsed = normalize_definition.decode(raw, path.clone())?;
                serde_json::to_value(parsed).map_err(|err| SettingsError::Json {
                    path,
                    message: format!("序列化失败: {err}"),
                })
            });
        let metadata = SettingMetadata {
            key: key.key.clone(),
            owner: key.owner.clone(),
            scope: key.scope,
            version: key.version,
            type_name: type_name::<T>(),
        };
        registry.insert(
            key.key.clone(),
            RegisteredSetting {
                metadata,
                definition: erased,
                validate_raw,
                normalize_raw,
                default_value,
            },
        );
        Ok(())
    }

    /// 注册仅按 JSON 原始值读写的运行时 schema（外部 Extension Host 设置的动态 key）。
    ///
    /// 仍受 `SettingsService` 的 key 校验、作用域存储、校验、变更事件、事务/导入导出一致约束；
    /// 不参与 typed `get`/`set`（那会返回 `TypeMismatch`），消费者统一走 raw API 或设置页表单。
    pub fn register_raw(
        &self,
        key: impl Into<String>,
        owner: impl Into<String>,
        scope: SettingScope,
        default_value: Value,
        validator: impl Fn(&Value) -> Result<(), String> + 'static,
    ) -> Result<(), SettingsError> {
        let key = key.into();
        validate_key(&key)?;
        let validator: SettingValidator<Value> = Rc::new(validator);
        validator(&default_value).map_err(|message| SettingsError::Validation {
            key: key.clone(),
            message,
        })?;
        let mut registry = self.inner.registry.borrow_mut();
        if registry.contains_key(&key) {
            return Err(SettingsError::DuplicateKey { key });
        }
        let validate_key_name = key.clone();
        let raw_validator = Rc::clone(&validator);
        let validate_raw: Rc<dyn Fn(Value, PathBuf) -> Result<(), SettingsError>> =
            Rc::new(move |raw, _path| {
                let (version, value) = split_envelope(raw);
                if version > 1 {
                    return Err(SettingsError::FutureVersion {
                        key: validate_key_name.clone(),
                        found: version,
                        supported: 1,
                    });
                }
                raw_validator(&value).map_err(|message| SettingsError::Validation {
                    key: validate_key_name.clone(),
                    message,
                })
            });
        let normalize_validator = Rc::clone(&validator);
        let normalize_key_name = key.clone();
        let normalize_raw: Rc<dyn Fn(Value, PathBuf) -> Result<Value, SettingsError>> =
            Rc::new(move |raw, _path| {
                let (version, value) = split_envelope(raw);
                if version > 1 {
                    return Err(SettingsError::FutureVersion {
                        key: normalize_key_name.clone(),
                        found: version,
                        supported: 1,
                    });
                }
                normalize_validator(&value).map_err(|message| SettingsError::Validation {
                    key: normalize_key_name.clone(),
                    message,
                })?;
                Ok(value)
            });
        let metadata = SettingMetadata {
            key: key.clone(),
            owner: owner.into(),
            scope,
            version: 1,
            type_name: type_name::<Value>(),
        };
        registry.insert(
            key,
            RegisteredSetting {
                metadata,
                definition: Rc::new(()),
                validate_raw,
                normalize_raw,
                default_value,
            },
        );
        Ok(())
    }

    /// 注销一个已注册 schema（运行时插件撤下动态设置/重启时使用）；不删除磁盘上已存值。
    pub fn unregister(&self, key: &str) -> bool {
        self.inner.registry.borrow_mut().remove(key).is_some()
    }

    /// 按 owner 撤回该插件注册的全部设置 schema key（磁盘值保留），返回被移除的 key 列表。
    pub fn unregister_owner(&self, owner: &str) -> Vec<String> {
        let mut registry = self.inner.registry.borrow_mut();
        let keys: Vec<String> = registry
            .iter()
            .filter(|(_, registered)| registered.metadata.owner == owner)
            .map(|(key, _)| key.clone())
            .collect();
        for key in &keys {
            registry.remove(key);
        }
        keys
    }

    pub fn registered_settings(&self) -> Vec<SettingMetadata> {
        self.inner
            .registry
            .borrow()
            .values()
            .map(|registered| registered.metadata.clone())
            .collect()
    }

    pub fn get<T>(&self, key: &SettingKey<T>) -> Result<T, SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.definition(key)?;
        self.get_definition(&definition, None)
    }

    /// 只读取指定作用域层（不做低层合并）；该层未写入时返回 `None`。
    /// 用于需要逐层合并字段的产品 schema（例如应用级默认 + 工程级覆盖）。
    pub fn get_in<T>(
        &self,
        key: &SettingKey<T>,
        scope: SettingScope,
    ) -> Result<Option<T>, SettingsError>
    where
        T: Clone + DeserializeOwned + 'static,
    {
        let definition = self.definition(key)?;
        let store = self
            .store(scope)
            .ok_or_else(|| SettingsError::ScopeUnavailable {
                key: definition.key.clone(),
                scope,
            })?;
        let Some(raw) = store.load_json::<Value>(&definition.key)? else {
            return Ok(None);
        };
        let path = store.path_for(&definition.key)?;
        definition.decode(raw, path).map(Some)
    }

    pub fn set<T>(&self, key: &SettingKey<T>, value: T) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.definition(key)?;
        let scope = definition.scope;
        self.set_in_definition(&definition, scope, value)
    }

    pub fn set_in<T>(
        &self,
        key: &SettingKey<T>,
        scope: SettingScope,
        value: T,
    ) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.definition(key)?;
        self.set_in_definition(&definition, scope, value)
    }

    pub fn reset<T>(&self, key: &SettingKey<T>) -> Result<bool, SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.definition(key)?;
        let scope = definition.scope;
        self.reset_in_definition(&definition, scope)
    }

    pub fn reset_in<T>(
        &self,
        key: &SettingKey<T>,
        scope: SettingScope,
    ) -> Result<bool, SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.definition(key)?;
        self.reset_in_definition(&definition, scope)
    }

    /// 读取按作用域合并后的有效值（JSON 形态，含默认值），供通用设置表单按 key 读写。
    pub fn get_raw(&self, key: &str) -> Result<Value, SettingsError> {
        self.get_raw_without_scope(key, None)
    }

    /// 读取指定作用域层已写入的 JSON 值（解码/迁移后），未写入返回 `None`。
    pub fn get_raw_in(
        &self,
        key: &str,
        scope: SettingScope,
    ) -> Result<Option<Value>, SettingsError> {
        let registered = self.raw_definition(key)?;
        let store = self
            .store(scope)
            .ok_or_else(|| SettingsError::ScopeUnavailable {
                key: key.to_owned(),
                scope,
            })?;
        let Some(raw) = store.load_json::<Value>(key)? else {
            return Ok(None);
        };
        let path = store.path_for(key)?;
        (registered.normalize_raw)(raw, path).map(Some)
    }

    /// 按已注册 schema 校验并写入指定作用域的 JSON 值（构造 `$version` 信封并广播变更）。
    pub fn set_raw(
        &self,
        key: &str,
        scope: SettingScope,
        value: Value,
    ) -> Result<(), SettingsError> {
        let registered = self.raw_definition(key)?;
        let store = self
            .store(scope)
            .ok_or_else(|| SettingsError::ScopeUnavailable {
                key: key.to_owned(),
                scope,
            })?;
        let path = store.path_for(key)?;
        let normalized = (registered.normalize_raw)(value, path)?;
        let old_value = self.get_raw(key).ok();
        let encoded = envelope(registered.metadata.version, normalized.clone());
        store.save_json(key, &encoded)?;
        self.publish(SettingsChanged {
            key: key.to_owned(),
            scope,
            old_value,
            new_value: Some(normalized),
        });
        Ok(())
    }

    /// 移除指定作用域层的写入并广播变更；返回该层原先是否存在。
    pub fn reset_raw(&self, key: &str, scope: SettingScope) -> Result<bool, SettingsError> {
        let _registered = self.raw_definition(key)?;
        let store = self
            .store(scope)
            .ok_or_else(|| SettingsError::ScopeUnavailable {
                key: key.to_owned(),
                scope,
            })?;
        let old_value = self.get_raw(key).ok();
        let removed = store.remove(key)?;
        if removed {
            let new_value = self.get_raw(key).ok();
            self.publish(SettingsChanged {
                key: key.to_owned(),
                scope,
                old_value,
                new_value,
            });
        }
        Ok(removed)
    }

    pub fn subscribe(&self, handler: impl Fn(&SettingsChanged) + 'static) -> SettingsSubscription {
        self.inner.bus.subscribe(&SETTINGS_CHANGED, handler)
    }

    pub fn transaction<R>(
        &self,
        run: impl FnOnce(&mut SettingsTransaction<'_>) -> Result<R, SettingsError>,
    ) -> Result<R, SettingsError> {
        let mut transaction = SettingsTransaction {
            service: self,
            staged: Vec::new(),
        };
        let result = run(&mut transaction)?;
        self.commit(transaction.staged)?;
        Ok(result)
    }

    pub fn export_scope(&self, scope: SettingScope) -> Result<SettingsExport, SettingsError> {
        let store = self.store(scope).ok_or(SettingsError::ScopeUnavailable {
            key: "<export>".to_owned(),
            scope,
        })?;
        let keys: Vec<String> = self.inner.registry.borrow().keys().cloned().collect();
        let mut export = SettingsExport::new(scope);
        for key in keys {
            if let Some(raw) = store.load_json::<Value>(&key)? {
                export.entries.insert(key, raw);
            }
        }
        Ok(export)
    }

    pub fn import_scope(
        &self,
        export: &SettingsExport,
        scope: SettingScope,
        mode: ImportMode,
    ) -> Result<usize, SettingsError> {
        let store = self.store(scope).ok_or(SettingsError::ScopeUnavailable {
            key: "<import>".to_owned(),
            scope,
        })?;
        let registered_keys: Vec<String>;
        {
            let registry = self.inner.registry.borrow();
            for (key, raw) in &export.entries {
                let registered = registry
                    .get(key)
                    .ok_or_else(|| SettingsError::UnknownKey { key: key.clone() })?;
                let path = store.path_for(key)?;
                (registered.validate_raw)(raw.clone(), path)?;
            }
            registered_keys = registry.keys().cloned().collect();
        }

        enum Operation {
            Set(String, Value),
            Reset(String),
        }
        let mut operations = Vec::new();
        if matches!(mode, ImportMode::Replace) {
            for key in registered_keys {
                if !export.entries.contains_key(&key) && store.load_json::<Value>(&key)?.is_some() {
                    operations.push(Operation::Reset(key));
                }
            }
        }
        for (key, raw) in &export.entries {
            let existing = store.load_json::<Value>(key)?;
            if existing.as_ref() != Some(raw) {
                operations.push(Operation::Set(key.clone(), raw.clone()));
            }
        }

        let changed = operations.len();
        self.transaction(|transaction| {
            for operation in operations {
                match operation {
                    Operation::Set(key, raw) => transaction.set_raw(&key, scope, raw)?,
                    Operation::Reset(key) => transaction.reset_raw(&key, scope)?,
                }
            }
            Ok(())
        })?;
        Ok(changed)
    }

    fn publish(&self, event: SettingsChanged) {
        self.inner.bus.publish(&SETTINGS_CHANGED, &event);
    }

    fn store(&self, scope: SettingScope) -> Option<SettingsStore> {
        self.inner.stores.borrow().get(&scope).cloned()
    }

    fn raw_definition(&self, key: &str) -> Result<RegisteredSetting, SettingsError> {
        self.inner
            .registry
            .borrow()
            .get(key)
            .cloned()
            .ok_or_else(|| SettingsError::UnknownKey {
                key: key.to_owned(),
            })
    }

    fn get_raw_without_scope(
        &self,
        key: &str,
        skip_scope: Option<SettingScope>,
    ) -> Result<Value, SettingsError> {
        let registered = self.raw_definition(key)?;
        let stores = self.inner.stores.borrow().clone();
        for (scope, store) in stores.iter().rev() {
            if Some(*scope) == skip_scope {
                continue;
            }
            if let Some(raw) = store.load_json::<Value>(key)? {
                let path = store.path_for(key)?;
                return (registered.normalize_raw)(raw, path);
            }
        }
        Ok(registered.default_value)
    }

    fn definition<T: 'static>(
        &self,
        key: &SettingKey<T>,
    ) -> Result<Rc<SettingKey<T>>, SettingsError> {
        let registry = self.inner.registry.borrow();
        let registered = registry
            .get(&key.key)
            .ok_or_else(|| SettingsError::UnknownKey {
                key: key.key.clone(),
            })?;
        if registered
            .definition
            .downcast_ref::<SettingKey<T>>()
            .is_none()
        {
            return Err(SettingsError::TypeMismatch {
                key: key.key.clone(),
            });
        }
        registered
            .definition
            .clone()
            .downcast::<SettingKey<T>>()
            .map_err(|_| SettingsError::TypeMismatch {
                key: key.key.clone(),
            })
    }

    fn get_definition<T>(
        &self,
        definition: &SettingKey<T>,
        skip_scope: Option<SettingScope>,
    ) -> Result<T, SettingsError>
    where
        T: Clone + DeserializeOwned,
    {
        let stores = self.inner.stores.borrow().clone();
        for (scope, store) in stores.iter().rev() {
            if Some(*scope) == skip_scope {
                continue;
            }
            if let Some(raw) = store.load_json::<Value>(&definition.key)? {
                let path = store.path_for(&definition.key)?;
                return definition.decode(raw, path);
            }
        }
        Ok(definition.default.clone())
    }

    fn set_in_definition<T>(
        &self,
        definition: &SettingKey<T>,
        scope: SettingScope,
        value: T,
    ) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let store = self
            .store(scope)
            .ok_or_else(|| SettingsError::ScopeUnavailable {
                key: definition.key.clone(),
                scope,
            })?;
        definition.validate_value(&value)?;
        let old_value = self
            .get_definition(definition, None)
            .ok()
            .and_then(|old| serde_json::to_value(old).ok());
        let new_value = serde_json::to_value(&value).map_err(|err| SettingsError::Json {
            path: PathBuf::from(&definition.key),
            message: format!("序列化失败: {err}"),
        })?;
        let encoded = envelope(definition.version, new_value.clone());
        store.save_json(&definition.key, &encoded)?;
        self.publish(SettingsChanged {
            key: definition.key.clone(),
            scope,
            old_value,
            new_value: Some(new_value),
        });
        Ok(())
    }

    fn reset_in_definition<T>(
        &self,
        definition: &SettingKey<T>,
        scope: SettingScope,
    ) -> Result<bool, SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let store = self
            .store(scope)
            .ok_or_else(|| SettingsError::ScopeUnavailable {
                key: definition.key.clone(),
                scope,
            })?;
        let old_value = self
            .get_definition(definition, None)
            .ok()
            .and_then(|old| serde_json::to_value(old).ok());
        let removed = store.remove(&definition.key)?;
        if removed {
            let new_value = self
                .get_definition(definition, None)
                .ok()
                .and_then(|new| serde_json::to_value(new).ok());
            self.publish(SettingsChanged {
                key: definition.key.clone(),
                scope,
                old_value,
                new_value,
            });
        }
        Ok(removed)
    }

    fn commit(&self, staged: Vec<StagedOperation>) -> Result<(), SettingsError> {
        if staged.is_empty() {
            return Ok(());
        }
        let mut previous = Vec::with_capacity(staged.len());
        for operation in &staged {
            let (key, scope) = operation.key_scope();
            let store = self
                .store(scope)
                .ok_or_else(|| SettingsError::ScopeUnavailable {
                    key: key.to_owned(),
                    scope,
                })?;
            let old_raw = store.load_json::<Value>(key)?;
            previous.push((store, key.to_owned(), scope, old_raw));
        }

        for (index, operation) in staged.iter().enumerate() {
            let store = &previous[index].0;
            let result = match operation {
                StagedOperation::Set { key, envelope, .. } => store.save_json(key, envelope),
                StagedOperation::Reset { key, .. } => store.remove(key).map(|_| ()),
            };
            if let Err(err) = result {
                let mut rollback_failures = Vec::new();
                for (store, key, _, old_raw) in previous[..index].iter().rev() {
                    let rollback = match old_raw {
                        Some(raw) => store.save_json(key, raw),
                        None => store.remove(key).map(|_| ()),
                    };
                    if let Err(rollback_error) = rollback {
                        rollback_failures.push(format!("{key}: {rollback_error}"));
                    }
                }
                if rollback_failures.is_empty() {
                    return Err(err);
                }
                return Err(SettingsError::RollbackFailed {
                    original: Box::new(err),
                    failures: rollback_failures,
                });
            }
        }

        for operation in staged {
            match operation {
                StagedOperation::Set {
                    key,
                    scope,
                    old_value,
                    new_value,
                    ..
                } => self.publish(SettingsChanged {
                    key,
                    scope,
                    old_value,
                    new_value: Some(new_value),
                }),
                StagedOperation::Reset {
                    key,
                    scope,
                    old_value,
                    new_value,
                } => self.publish(SettingsChanged {
                    key,
                    scope,
                    old_value,
                    new_value,
                }),
            }
        }
        Ok(())
    }
}

enum StagedOperation {
    Set {
        key: String,
        scope: SettingScope,
        envelope: Value,
        old_value: Option<Value>,
        new_value: Value,
    },
    Reset {
        key: String,
        scope: SettingScope,
        old_value: Option<Value>,
        new_value: Option<Value>,
    },
}

impl StagedOperation {
    fn key_scope(&self) -> (&str, SettingScope) {
        match self {
            Self::Set { key, scope, .. } | Self::Reset { key, scope, .. } => (key, *scope),
        }
    }
}

pub struct SettingsTransaction<'a> {
    service: &'a SettingsService,
    staged: Vec<StagedOperation>,
}

impl SettingsTransaction<'_> {
    pub fn set<T>(&mut self, key: &SettingKey<T>, value: T) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.service.definition(key)?;
        let scope = definition.scope;
        self.set_in_definition(&definition, scope, value)
    }

    pub fn set_in<T>(
        &mut self,
        key: &SettingKey<T>,
        scope: SettingScope,
        value: T,
    ) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.service.definition(key)?;
        self.set_in_definition(&definition, scope, value)
    }

    pub fn reset<T>(&mut self, key: &SettingKey<T>) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.service.definition(key)?;
        let scope = definition.scope;
        self.reset_in_definition(&definition, scope)
    }

    pub fn reset_in<T>(
        &mut self,
        key: &SettingKey<T>,
        scope: SettingScope,
    ) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        let definition = self.service.definition(key)?;
        self.reset_in_definition(&definition, scope)
    }

    /// 事务内按 key 写入 JSON 值（按已注册 schema 归一化/校验，提交前不落盘）。
    pub fn set_raw(
        &mut self,
        key: &str,
        scope: SettingScope,
        value: Value,
    ) -> Result<(), SettingsError> {
        let store = self
            .service
            .store(scope)
            .ok_or(SettingsError::ScopeUnavailable {
                key: key.to_owned(),
                scope,
            })?;
        let registered = self.service.raw_definition(key)?;
        let path = store.path_for(key)?;
        let normalized = (registered.normalize_raw)(value, path)?;
        let old_value = self.service.get_raw(key).ok();
        self.staged.push(StagedOperation::Set {
            key: key.to_owned(),
            scope,
            envelope: envelope(registered.metadata.version, normalized.clone()),
            old_value,
            new_value: normalized,
        });
        Ok(())
    }

    /// 事务内移除指定作用域层的写入（提交前不落盘）。
    pub fn reset_raw(&mut self, key: &str, scope: SettingScope) -> Result<(), SettingsError> {
        if self.service.store(scope).is_none() {
            return Err(SettingsError::ScopeUnavailable {
                key: key.to_owned(),
                scope,
            });
        }
        let _registered = self.service.raw_definition(key)?;
        let old_value = self.service.get_raw(key).ok();
        let new_value = self.service.get_raw_without_scope(key, Some(scope)).ok();
        self.staged.push(StagedOperation::Reset {
            key: key.to_owned(),
            scope,
            old_value,
            new_value,
        });
        Ok(())
    }

    fn set_in_definition<T>(
        &mut self,
        definition: &SettingKey<T>,
        scope: SettingScope,
        value: T,
    ) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        if self.service.store(scope).is_none() {
            return Err(SettingsError::ScopeUnavailable {
                key: definition.key.clone(),
                scope,
            });
        }
        definition.validate_value(&value)?;
        let old_value = self
            .service
            .get_definition(definition, None)
            .ok()
            .and_then(|old| serde_json::to_value(old).ok());
        let serialized = serde_json::to_value(&value).map_err(|err| SettingsError::Json {
            path: PathBuf::from(&definition.key),
            message: format!("序列化失败: {err}"),
        })?;
        self.staged.push(StagedOperation::Set {
            key: definition.key.clone(),
            scope,
            envelope: envelope(definition.version, serialized.clone()),
            old_value,
            new_value: serialized,
        });
        Ok(())
    }

    fn reset_in_definition<T>(
        &mut self,
        definition: &SettingKey<T>,
        scope: SettingScope,
    ) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        if self.service.store(scope).is_none() {
            return Err(SettingsError::ScopeUnavailable {
                key: definition.key.clone(),
                scope,
            });
        }
        let old_value = self
            .service
            .get_definition(definition, None)
            .ok()
            .and_then(|old| serde_json::to_value(old).ok());
        let new_value = self
            .service
            .get_definition(definition, Some(scope))
            .ok()
            .and_then(|new| serde_json::to_value(new).ok());
        self.staged.push(StagedOperation::Reset {
            key: definition.key.clone(),
            scope,
            old_value,
            new_value,
        });
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsExport {
    pub schema_version: u32,
    pub scope: SettingScope,
    pub entries: BTreeMap<String, Value>,
}

impl SettingsExport {
    pub fn new(scope: SettingScope) -> Self {
        Self {
            schema_version: 1,
            scope,
            entries: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    Merge,
    Replace,
}

#[derive(Serialize, Deserialize)]
struct SettingEnvelope {
    #[serde(rename = "$version")]
    version: u32,
    value: Value,
}

fn envelope(version: u32, value: Value) -> Value {
    serde_json::to_value(SettingEnvelope { version, value }).unwrap_or(Value::Null)
}

fn split_envelope(raw: Value) -> (u32, Value) {
    if let Value::Object(map) = &raw
        && map.len() == 2
        && let Some(version) = map.get("$version").and_then(Value::as_u64)
        && let Ok(version) = u32::try_from(version)
        && map.contains_key("value")
    {
        let Value::Object(mut map) = raw else {
            unreachable!("已确认是对象");
        };
        let value = map.remove("value").unwrap_or(Value::Null);
        return (version, value);
    }
    (0, raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "keyide-platform-settings-v2-{}-{name}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn service_with_application_store(dir: &TestDir) -> SettingsService {
        let service = SettingsService::new();
        service.attach_store(
            SettingScope::Application,
            SettingsStore::new(dir.path.join("app")),
        );
        service
    }

    fn service_with_scopes(dir: &TestDir) -> SettingsService {
        let service = service_with_application_store(dir);
        service.attach_store(
            SettingScope::Project,
            SettingsStore::new(dir.path.join("project")),
        );
        service.attach_store(
            SettingScope::Workspace,
            SettingsStore::new(dir.path.join("workspace")),
        );
        service
    }

    #[test]
    fn typed_setting_uses_default_and_merges_scopes_by_precedence() {
        let dir = TestDir::new("scopes");
        let service = service_with_scopes(&dir);
        let theme = SettingKey::new(
            "ui.theme",
            "core",
            SettingScope::Application,
            "dark".to_owned(),
        );
        service.register(&theme).expect("注册");

        assert_eq!(service.get(&theme).expect("默认值"), "dark");
        service.set(&theme, "light".to_owned()).expect("应用设置");
        assert_eq!(service.get(&theme).expect("应用层"), "light");
        service
            .set_in(&theme, SettingScope::Project, "solarized".to_owned())
            .expect("工程覆盖");
        assert_eq!(service.get(&theme).expect("工程覆盖"), "solarized");
        service
            .set_in(&theme, SettingScope::Workspace, "mono".to_owned())
            .expect("工作区覆盖");
        assert_eq!(service.get(&theme).expect("工作区覆盖"), "mono");

        assert!(
            service
                .reset_in(&theme, SettingScope::Workspace)
                .expect("重置")
        );
        assert_eq!(service.get(&theme).expect("回退工程"), "solarized");
        assert!(
            service
                .reset_in(&theme, SettingScope::Project)
                .expect("重置")
        );
        assert_eq!(service.get(&theme).expect("回退应用"), "light");
        assert!(service.reset(&theme).expect("重置"));
        assert_eq!(service.get(&theme).expect("回退默认"), "dark");
        assert!(!service.reset(&theme).expect("重复重置"));
    }

    #[test]
    fn validation_rejects_bad_values_before_writing() {
        let dir = TestDir::new("validation");
        let service = service_with_scopes(&dir);
        let width = SettingKey::new("ui.width", "core", SettingScope::Application, 1024i32)
            .with_validator(|value| {
                if *value >= 320 {
                    Ok(())
                } else {
                    Err("宽度不能小于 320".to_owned())
                }
            });
        service.register(&width).expect("注册");

        let error = service.set(&width, 100).expect_err("非法值");
        assert!(matches!(error, SettingsError::Validation { key, .. } if key == "ui.width"));
        assert_eq!(service.get(&width).expect("未写入"), 1024);
    }

    #[test]
    fn migrations_upgrade_versioned_payloads_and_reject_future_versions() {
        let dir = TestDir::new("migrations");
        let service = service_with_scopes(&dir);
        let migrated = SettingKey::new("data.number", "core", SettingScope::Application, 0i32)
            .with_version(3)
            .with_migration(SettingMigration::new(1, 2, |value| {
                Ok(Value::from(value.as_i64().unwrap_or(0) * 2))
            }))
            .with_migration(SettingMigration::new(2, 3, |value| {
                Ok(Value::from(value.as_i64().unwrap_or(0) + 1))
            }));
        service.register(&migrated).expect("注册");
        let store = SettingsStore::new(dir.path.join("app"));
        store
            .save_json(
                "data.number",
                &serde_json::json!({"$version": 1, "value": 5}),
            )
            .expect("写旧版");
        assert_eq!(service.get(&migrated).expect("迁移"), 11);

        store
            .save_json(
                "data.number",
                &serde_json::json!({"$version": 4, "value": 5}),
            )
            .expect("写未来版");
        assert!(matches!(
            service.get(&migrated),
            Err(SettingsError::FutureVersion {
                found: 4,
                supported: 3,
                ..
            })
        ));

        let legacy = SettingKey::new("data.legacy", "core", SettingScope::Application, 0i32);
        service.register(&legacy).expect("注册 legacy");
        store.save_json("data.legacy", &7i32).expect("写裸 JSON");
        assert_eq!(service.get(&legacy).expect("v1 接受裸 JSON"), 7);

        let missing = SettingKey::new("data.missing", "core", SettingScope::Application, 0i32)
            .with_version(3)
            .with_migration(SettingMigration::new(2, 3, Ok));
        service.register(&missing).expect("注册 missing");
        store
            .save_json(
                "data.missing",
                &serde_json::json!({"$version": 1, "value": 5}),
            )
            .expect("写旧版");
        assert!(matches!(
            service.get(&missing),
            Err(SettingsError::MigrationMissing {
                from_version: 1,
                to_version: 3,
                ..
            })
        ));
    }

    #[test]
    fn changes_publish_old_new_and_scope_and_unsubscribe_on_drop() {
        let dir = TestDir::new("changes");
        let service = service_with_scopes(&dir);
        let flag = SettingKey::new("ui.flag", "core", SettingScope::Application, false);
        service.register(&flag).expect("注册");
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let subscription = service.subscribe(move |event| log.borrow_mut().push(event.clone()));

        service.set(&flag, true).expect("写入");
        assert_eq!(events.borrow().len(), 1);
        assert_eq!(
            events.borrow()[0],
            SettingsChanged {
                key: "ui.flag".into(),
                scope: SettingScope::Application,
                old_value: Some(Value::Bool(false)),
                new_value: Some(Value::Bool(true)),
            }
        );
        service.reset(&flag).expect("重置");
        assert_eq!(events.borrow().len(), 2);
        assert_eq!(events.borrow()[1].new_value, Some(Value::Bool(false)));
        assert_eq!(events.borrow()[1].scope, SettingScope::Application);

        drop(subscription);
        service.set(&flag, true).expect("再次写入");
        assert_eq!(events.borrow().len(), 2);
    }

    #[test]
    fn transaction_applies_batch_and_leaves_no_changes_on_validation_failure() {
        let dir = TestDir::new("transaction");
        let service = service_with_scopes(&dir);
        let first = SettingKey::new("batch.first", "core", SettingScope::Application, 1i32);
        let second = SettingKey::new("batch.second", "core", SettingScope::Application, 2i32)
            .with_validator(|value| {
                if *value > 0 {
                    Ok(())
                } else {
                    Err("必须为正".to_owned())
                }
            });
        service.register(&first).expect("注册");
        service.register(&second).expect("注册");
        let events = Rc::new(RefCell::new(0usize));
        let counter = Rc::clone(&events);
        let _subscription = service.subscribe(move |_| *counter.borrow_mut() += 1);

        service
            .transaction(|transaction| {
                transaction.set(&first, 10)?;
                transaction.set(&second, 20)?;
                Ok(())
            })
            .expect("批量提交");
        assert_eq!(service.get(&first).expect("first"), 10);
        assert_eq!(service.get(&second).expect("second"), 20);
        assert_eq!(*events.borrow(), 2);

        let failure = service.transaction(|transaction| {
            transaction.set(&first, 11)?;
            transaction.set(&second, -1)?;
            Ok(())
        });
        assert!(matches!(failure, Err(SettingsError::Validation { .. })));
        assert_eq!(service.get(&first).expect("回滚"), 10);
        assert_eq!(service.get(&second).expect("未变"), 20);
        assert_eq!(*events.borrow(), 2);
    }

    #[test]
    fn export_import_round_trips_and_replace_removes_missing_keys() {
        let dir = TestDir::new("export");
        let service = service_with_application_store(&dir);
        let name = SettingKey::new(
            "user.name",
            "core",
            SettingScope::Application,
            "anon".to_owned(),
        );
        let size = SettingKey::new("user.font", "core", SettingScope::Application, 13u32);
        service.register(&name).expect("注册");
        service.register(&size).expect("注册");
        service.set(&name, "alice".to_owned()).expect("写 name");
        service.set(&size, 15).expect("写 size");

        let export = service
            .export_scope(SettingScope::Application)
            .expect("导出");
        assert_eq!(export.entries.len(), 2);

        let import_dir = TestDir::new("import");
        let target = SettingsService::new();
        target.attach_store(
            SettingScope::Application,
            SettingsStore::new(import_dir.path.join("app")),
        );
        target.register(&name).expect("注册");
        target.register(&size).expect("注册");
        let changed = target
            .import_scope(&export, SettingScope::Application, ImportMode::Merge)
            .expect("导入");
        assert_eq!(changed, 2);
        assert_eq!(target.get(&name).expect("name"), "alice");
        assert_eq!(target.get(&size).expect("size"), 15);

        target.set(&size, 19).expect("改 size");
        target.set(&name, "bob".to_owned()).expect("改 name");
        let mut reduced = export;
        reduced.entries.remove("user.font");
        let changed = target
            .import_scope(&reduced, SettingScope::Application, ImportMode::Replace)
            .expect("替换导入");
        assert_eq!(changed, 2, "删除缺少的 user.font 并写入变化的 user.name");
        assert_eq!(target.get(&size).expect("size 回退默认"), 13);
        assert_eq!(target.get(&name).expect("name"), "alice");

        let mut bad = SettingsExport::new(SettingScope::Application);
        bad.entries.insert("unknown".to_owned(), Value::from(1));
        assert!(matches!(
            target.import_scope(&bad, SettingScope::Application, ImportMode::Merge),
            Err(SettingsError::UnknownKey { .. })
        ));
        assert!(matches!(
            service.export_scope(SettingScope::Project),
            Err(SettingsError::ScopeUnavailable {
                scope: SettingScope::Project,
                ..
            })
        ));
    }

    #[test]
    fn child_service_shares_schema_and_events_but_isolates_project_overrides() {
        let dir = TestDir::new("child-service");
        let app_service = service_with_application_store(&dir);
        let key = SettingKey::new(
            "ui.theme",
            "core",
            SettingScope::Application,
            "dark".to_owned(),
        );
        app_service.register(&key).expect("注册");
        let first_store = SettingsStore::new(dir.path.join("project-a"));
        let second_store = SettingsStore::new(dir.path.join("project-b"));
        let first = app_service.child_with_store(SettingScope::Project, first_store);
        let second = app_service.child_with_store(SettingScope::Project, second_store);
        assert!(first.is_registered("ui.theme"));
        assert!(second.is_registered("ui.theme"));

        app_service.set(&key, "light".to_owned()).expect("应用层");
        first
            .set_in(&key, SettingScope::Project, "solarized".to_owned())
            .expect("工程 A 覆盖");
        assert_eq!(first.get(&key).expect("工程 A"), "solarized");
        assert_eq!(second.get(&key).expect("工程 B 回退应用层"), "light");
        assert_eq!(app_service.get(&key).expect("应用层不变"), "light");
        assert_eq!(
            first
                .get_in(&key, SettingScope::Application)
                .expect("读应用层"),
            Some("light".to_owned())
        );
        assert_eq!(
            first.get_in(&key, SettingScope::Project).expect("读工程层"),
            Some("solarized".to_owned())
        );
        assert_eq!(
            second
                .get_in(&key, SettingScope::Project)
                .expect("读空工程层"),
            None
        );

        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let _subscription =
            app_service.subscribe(move |event| log.borrow_mut().push(event.clone()));
        first
            .set_in(&key, SettingScope::Project, "project-a-theme".to_owned())
            .expect("子服务写入");
        assert_eq!(events.borrow().len(), 1);
        assert_eq!(events.borrow()[0].key, "ui.theme");
        assert_eq!(events.borrow()[0].scope, SettingScope::Project);
        assert_eq!(first.get(&key).expect("工程 A 更新"), "project-a-theme");
        assert_eq!(second.get(&key).expect("工程 B 仍回退应用层"), "light");
        assert_eq!(
            first.get_in(&key, SettingScope::Project).expect("读工程层"),
            Some("project-a-theme".to_owned())
        );
        assert_eq!(
            second
                .get_in(&key, SettingScope::Project)
                .expect("读空工程层"),
            None
        );
    }

    #[test]
    fn raw_api_reads_effective_values_validates_and_commits_transactions() {
        let dir = TestDir::new("raw");
        let service = service_with_application_store(&dir);
        let theme = SettingKey::new(
            "ui.raw",
            "core",
            SettingScope::Application,
            "dark".to_owned(),
        );
        let count = SettingKey::new("ui.raw-count", "core", SettingScope::Application, 1i32)
            .with_validator(|value| {
                if *value > 0 {
                    Ok(())
                } else {
                    Err("必须为正".to_owned())
                }
            });
        service.register(&theme).expect("注册 theme");
        service.register(&count).expect("注册 count");
        assert_eq!(
            service.get_raw("ui.raw").expect("默认值"),
            Value::from("dark")
        );
        assert_eq!(
            service
                .get_raw_in("ui.raw", SettingScope::Application)
                .expect("未写"),
            None
        );

        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let _subscription = service.subscribe(move |event| log.borrow_mut().push(event.clone()));
        service
            .set_raw("ui.raw", SettingScope::Application, Value::from("light"))
            .expect("raw 写入");
        assert_eq!(
            service.get_raw("ui.raw").expect("有效值"),
            Value::from("light")
        );
        assert_eq!(
            service
                .get_raw_in("ui.raw", SettingScope::Application)
                .expect("读应用层"),
            Some(Value::from("light"))
        );
        assert_eq!(events.borrow().len(), 1);
        assert_eq!(events.borrow()[0].old_value, Some(Value::from("dark")));
        assert_eq!(events.borrow()[0].new_value, Some(Value::from("light")));
        assert!(matches!(
            service.set_raw("ui.raw", SettingScope::Application, Value::from(42)),
            Err(SettingsError::Json { .. })
        ));

        let project_store = SettingsStore::new(dir.path.join("project-raw"));
        let project = service.child_with_store(SettingScope::Project, project_store);
        project
            .set_raw("ui.raw", SettingScope::Project, Value::from("solarized"))
            .expect("工程层 raw");
        assert_eq!(
            project.get_raw("ui.raw").expect("工程有效值"),
            Value::from("solarized")
        );
        assert_eq!(
            project
                .get_raw_in("ui.raw", SettingScope::Application)
                .expect("应用层"),
            Some(Value::from("light"))
        );

        assert!(matches!(
            project.transaction(|transaction| {
                transaction.set_raw(
                    "ui.raw",
                    SettingScope::Project,
                    Value::from("high-contrast"),
                )?;
                transaction.set_raw("ui.raw-count", SettingScope::Project, Value::from(0))?;
                Ok(())
            }),
            Err(SettingsError::Validation { .. })
        ));
        assert_eq!(
            project.get_raw("ui.raw").expect("失败事务不落盘"),
            Value::from("solarized")
        );
        project
            .transaction(|transaction| {
                transaction.set_raw(
                    "ui.raw",
                    SettingScope::Project,
                    Value::from("high-contrast"),
                )?;
                transaction.set_raw("ui.raw-count", SettingScope::Project, Value::from(3))?;
                Ok(())
            })
            .expect("raw 事务");
        assert_eq!(
            project.get_raw("ui.raw").expect("事务生效"),
            Value::from("high-contrast")
        );
        assert_eq!(
            project.get_raw("ui.raw-count").expect("数字字段"),
            Value::from(3)
        );
        project
            .transaction(|transaction| {
                transaction.reset_raw("ui.raw", SettingScope::Project)?;
                Ok(())
            })
            .expect("raw 重置");
        assert_eq!(
            project.get_raw("ui.raw").expect("回退应用层"),
            Value::from("light")
        );
    }

    #[test]
    fn registry_rejects_duplicates_and_unknown_or_mismatched_keys() {
        let dir = TestDir::new("registry");
        let service = service_with_application_store(&dir);
        let key = SettingKey::new("ui.count", "core", SettingScope::Application, 1u32);
        service.register(&key).expect("注册");
        assert!(matches!(
            service.register(&key),
            Err(SettingsError::DuplicateKey { .. })
        ));
        let wrong_type = SettingKey::new(
            "ui.count",
            "core",
            SettingScope::Application,
            "x".to_owned(),
        );
        assert!(matches!(
            service.get(&wrong_type),
            Err(SettingsError::TypeMismatch { .. })
        ));
        let unknown = SettingKey::new("ui.unknown", "core", SettingScope::Application, 0u32);
        assert!(matches!(
            service.get(&unknown),
            Err(SettingsError::UnknownKey { .. })
        ));
        assert!(matches!(
            service.set_in(&key, SettingScope::Project, 2),
            Err(SettingsError::ScopeUnavailable {
                scope: SettingScope::Project,
                ..
            })
        ));
        let metadata = service.registered_settings();
        assert_eq!(metadata.len(), 1);
        assert_eq!(metadata[0].owner, "core");
        assert_eq!(metadata[0].key, "ui.count");
    }
}
