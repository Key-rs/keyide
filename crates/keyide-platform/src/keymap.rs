//! 键位映射契约（INF-P1.5a）：方案继承、插件贡献、用户覆盖与冲突检测。
//!
//! 平台层只保留中性数据与算法：动作 id、GPUI 风格的键串（`ctrl-shift-a`）与上下文谓词字符串。
//! 把键位真正注册进 GPUI、以及按键位编辑界面，由产品 UI 壳完成。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 内置默认键位方案 id（对应 `$default`）。
pub const DEFAULT_KEYMAP_SCHEME_ID: &str = "$default";
/// 默认方案显示名。
pub const DEFAULT_KEYMAP_SCHEME_NAME: &str = "默认";

/// 一条键位绑定。`keystrokes` 为 gpui 写法，例如 `ctrl-shift-a`；`context` 为可选谓词。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeymapBinding {
    pub action: String,
    pub keystrokes: String,
    pub context: Option<String>,
}

impl KeymapBinding {
    pub fn new(action: impl Into<String>, keystrokes: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            keystrokes: keystrokes.into(),
            context: None,
        }
    }

    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        let context = context.into();
        self.context = (!context.trim().is_empty()).then_some(context);
        self
    }
}

/// 一个键位方案。子方案按 `parent` 继承父方案，同动作的绑定由子方案覆盖。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeymapScheme {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub bindings: Vec<KeymapBinding>,
}

impl KeymapScheme {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            parent: None,
            bindings: Vec::new(),
        }
    }

    pub fn with_parent(mut self, parent: impl Into<String>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    pub fn with_bindings(mut self, bindings: impl IntoIterator<Item = KeymapBinding>) -> Self {
        self.bindings = bindings.into_iter().collect();
        self
    }
}

/// 插件对键位的贡献：注册一个方案，或给已有方案追加默认绑定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapContribution {
    Scheme(KeymapScheme),
    Bindings {
        scheme: String,
        bindings: Vec<KeymapBinding>,
    },
}

impl KeymapContribution {
    pub fn scheme(scheme: KeymapScheme) -> Self {
        Self::Scheme(scheme)
    }

    pub fn bindings(scheme: impl Into<String>, bindings: Vec<KeymapBinding>) -> Self {
        Self::Bindings {
            scheme: scheme.into(),
            bindings,
        }
    }
}

/// 应用级键位贡献扩展点。
pub const KEYMAP_EP: ExtensionPoint<KeymapContribution> =
    ExtensionPoint::new("keyide.keymap", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&KEYMAP_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, contribution: KeymapContribution) {
    host.register_extension(&KEYMAP_EP, 0, contribution);
}

/// 用户对单个动作的覆盖：改绑到新键串，或显式解绑（`Unbind`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapOverride {
    Bind(String),
    Unbind,
}

/// 一个键位冲突：同一键串（同一上下文）被多个动作占用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeymapConflict {
    pub keystrokes: String,
    pub context: Option<String>,
    pub actions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeymapError {
    EmptyAction,
    EmptyKeystrokes,
    InvalidKeystrokes(String),
    SchemeNotFound(String),
    DuplicateScheme(String),
    UnknownParent(String),
    ParentCycle(String),
}

impl std::fmt::Display for KeymapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyAction => f.write_str("动作 id 不能为空"),
            Self::EmptyKeystrokes => f.write_str("快捷键不能为空"),
            Self::InvalidKeystrokes(value) => write!(f, "快捷键格式无效: {value}"),
            Self::SchemeNotFound(id) => write!(f, "找不到键位方案: {id}"),
            Self::DuplicateScheme(id) => write!(f, "键位方案重复: {id}"),
            Self::UnknownParent(id) => write!(f, "父键位方案不存在: {id}"),
            Self::ParentCycle(id) => write!(f, "键位方案继承成环: {id}"),
        }
    }
}

impl std::error::Error for KeymapError {}

/// 归一化并校验键串，返回 gpui 写法（修饰键按 ctrl/alt/shift/meta 排序）。
///
/// 接受 `Ctrl+Shift+A`、`ctrl-shift-a`、`shift f6` 等写法；多段和弦以空格分隔，每段独立归一化。
pub fn normalize_keystrokes(input: &str) -> Result<String, KeymapError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(KeymapError::EmptyKeystrokes);
    }
    let mut chords = Vec::new();
    for chord in trimmed.split_whitespace() {
        let tokens: Vec<&str> = chord
            .split(['-', '+'])
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .collect();
        if tokens.is_empty() {
            return Err(KeymapError::InvalidKeystrokes(input.to_string()));
        }
        let mut modifiers = BTreeSet::new();
        let mut key = None;
        for token in tokens {
            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => {
                    modifiers.insert("ctrl");
                }
                "alt" | "option" => {
                    modifiers.insert("alt");
                }
                "shift" => {
                    modifiers.insert("shift");
                }
                "meta" | "cmd" | "command" | "super" | "win" => {
                    modifiers.insert("meta");
                }
                _ => {
                    if key.is_some() {
                        return Err(KeymapError::InvalidKeystrokes(input.to_string()));
                    }
                    if token.chars().any(char::is_whitespace) {
                        return Err(KeymapError::InvalidKeystrokes(input.to_string()));
                    }
                    key = Some(lower);
                }
            }
        }
        let Some(key) = key else {
            return Err(KeymapError::InvalidKeystrokes(input.to_string()));
        };
        let mut normalized = String::new();
        for modifier in ["ctrl", "alt", "shift", "meta"] {
            if modifiers.contains(modifier) {
                if !normalized.is_empty() {
                    normalized.push('-');
                }
                normalized.push_str(modifier);
            }
        }
        if !normalized.is_empty() {
            normalized.push('-');
        }
        normalized.push_str(&key);
        chords.push(normalized);
    }
    Ok(chords.join(" "))
}

struct KeymapData {
    base_scheme: KeymapScheme,
    schemes: BTreeMap<String, KeymapScheme>,
    active_scheme: String,
    overrides: BTreeMap<String, KeymapOverride>,
    /// 用户方案各自的覆盖（可变方案）；存在条目时优先于 `overrides`。
    scheme_overrides: BTreeMap<String, BTreeMap<String, KeymapOverride>>,
    /// 由 `sync_user_schemes` 管理的用户方案 id 集合。
    user_scheme_ids: BTreeSet<String>,
    revision: u64,
}

impl Default for KeymapData {
    fn default() -> Self {
        let base = KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, DEFAULT_KEYMAP_SCHEME_NAME);
        let mut schemes = BTreeMap::new();
        schemes.insert(base.id.clone(), base.clone());
        Self {
            base_scheme: base,
            schemes,
            active_scheme: DEFAULT_KEYMAP_SCHEME_ID.to_string(),
            overrides: BTreeMap::new(),
            scheme_overrides: BTreeMap::new(),
            user_scheme_ids: BTreeSet::new(),
            revision: 0,
        }
    }
}

/// 应用级键位服务：插件通过 [`KEYMAP_EP`] 贡献方案/绑定，用户覆盖持久化由产品壳完成。
pub struct KeymapService {
    inner: RefCell<KeymapData>,
}

impl Default for KeymapService {
    fn default() -> Self {
        Self::new()
    }
}

impl KeymapService {
    pub fn new() -> Self {
        Self {
            inner: RefCell::new(KeymapData::default()),
        }
    }

    /// 设置内置默认方案（保留插件已追加的绑定与用户覆盖）。
    pub fn set_base_scheme(&self, scheme: KeymapScheme) {
        let mut data = self.inner.borrow_mut();
        let mut merged = scheme;
        if merged.id.is_empty() {
            merged.id = DEFAULT_KEYMAP_SCHEME_ID.to_string();
        }
        if merged.name.is_empty() {
            merged.name = DEFAULT_KEYMAP_SCHEME_NAME.to_string();
        }
        let id = merged.id.clone();
        data.base_scheme = merged.clone();
        data.schemes.insert(id, merged);
        data.revision += 1;
    }

    /// 在默认方案上追加内置绑定（产品默认表）。
    pub fn add_base_bindings(&self, bindings: impl IntoIterator<Item = KeymapBinding>) {
        let mut data = self.inner.borrow_mut();
        for binding in bindings {
            if let Some(existing) = data
                .base_scheme
                .bindings
                .iter_mut()
                .find(|existing| existing.action == binding.action)
            {
                *existing = binding;
            } else {
                data.base_scheme.bindings.push(binding);
            }
        }
        let base = data.base_scheme.clone();
        data.schemes.insert(base.id.clone(), base);
        data.revision += 1;
    }

    /// 应用插件贡献；方案重复返回错误，绑定贡献给未知方案时静默跳过并返回错误。
    pub fn apply_contribution(&self, contribution: KeymapContribution) -> Result<(), KeymapError> {
        match contribution {
            KeymapContribution::Scheme(scheme) => self.register_scheme(scheme),
            KeymapContribution::Bindings { scheme, bindings } => {
                let mut data = self.inner.borrow_mut();
                if !data.schemes.contains_key(&scheme) {
                    return Err(KeymapError::SchemeNotFound(scheme));
                }
                let mut normalized = Vec::with_capacity(bindings.len());
                for mut binding in bindings {
                    if binding.action.trim().is_empty() {
                        return Err(KeymapError::EmptyAction);
                    }
                    binding.keystrokes = normalize_keystrokes(&binding.keystrokes)?;
                    normalized.push(binding);
                }
                let target = data.schemes.get_mut(&scheme).expect("checked contains_key");
                target.bindings.extend(normalized);
                data.revision += 1;
                Ok(())
            }
        }
    }

    pub fn register_scheme(&self, scheme: KeymapScheme) -> Result<(), KeymapError> {
        if scheme.id.trim().is_empty() {
            return Err(KeymapError::SchemeNotFound(scheme.id));
        }
        let mut data = self.inner.borrow_mut();
        if data.schemes.contains_key(&scheme.id) {
            return Err(KeymapError::DuplicateScheme(scheme.id));
        }
        if let Some(parent) = &scheme.parent
            && !data.schemes.contains_key(parent)
        {
            return Err(KeymapError::UnknownParent(parent.clone()));
        }
        data.schemes.insert(scheme.id.clone(), scheme);
        data.revision += 1;
        Ok(())
    }

    pub fn active_scheme_id(&self) -> String {
        self.inner.borrow().active_scheme.clone()
    }

    pub fn set_active_scheme(&self, id: impl Into<String>) -> Result<(), KeymapError> {
        let id = id.into();
        let mut data = self.inner.borrow_mut();
        if !data.schemes.contains_key(&id) {
            return Err(KeymapError::SchemeNotFound(id));
        }
        if data.active_scheme != id {
            data.active_scheme = id;
            data.revision += 1;
        }
        Ok(())
    }

    pub fn schemes(&self) -> Vec<KeymapScheme> {
        self.inner.borrow().schemes.values().cloned().collect()
    }

    pub fn scheme(&self, id: &str) -> Option<KeymapScheme> {
        self.inner.borrow().schemes.get(id).cloned()
    }

    /// 当前由 `sync_user_schemes` 管理的可变（用户）方案 id 列表。
    pub fn user_scheme_ids(&self) -> Vec<String> {
        self.inner
            .borrow()
            .user_scheme_ids
            .iter()
            .cloned()
            .collect()
    }

    pub fn is_user_scheme(&self, id: &str) -> bool {
        self.inner.borrow().user_scheme_ids.contains(id)
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    /// 方案链（从根到当前方案），用于继承合并与环检测。
    fn chain(&self, data: &KeymapData, scheme_id: &str) -> Result<Vec<KeymapScheme>, KeymapError> {
        let mut chain = Vec::new();
        let mut seen = BTreeSet::new();
        let mut current = Some(scheme_id.to_string());
        while let Some(id) = current {
            if !seen.insert(id.clone()) {
                return Err(KeymapError::ParentCycle(id));
            }
            let scheme = data
                .schemes
                .get(&id)
                .ok_or_else(|| KeymapError::SchemeNotFound(id.clone()))?;
            chain.push(scheme.clone());
            current = scheme.parent.clone();
        }
        chain.reverse();
        Ok(chain)
    }

    /// 有效绑定：父链合并（同动作后出现者覆盖）+ 当前用户覆盖（Bind 改绑 / Unbind 删除）。
    pub fn effective_bindings(&self) -> Vec<KeymapBinding> {
        self.effective_bindings_for(&self.inner.borrow().active_scheme)
    }

    pub fn effective_bindings_for(&self, scheme_id: &str) -> Vec<KeymapBinding> {
        let data = self.inner.borrow();
        let chain = match self.chain(&data, scheme_id) {
            Ok(chain) => chain,
            Err(_) => data
                .schemes
                .get(scheme_id)
                .cloned()
                .map(|scheme| vec![scheme])
                .unwrap_or_default(),
        };
        let mut merged: Vec<KeymapBinding> = Vec::new();
        for scheme in chain {
            for binding in scheme.bindings {
                if let Some(existing) = merged
                    .iter_mut()
                    .find(|existing| existing.action == binding.action)
                {
                    *existing = binding;
                } else {
                    merged.push(binding);
                }
            }
        }
        // 用户方案使用自己的覆盖；当前活动方案（内置时）沿用顶层用户覆盖。
        let overrides = data
            .scheme_overrides
            .get(scheme_id)
            .or_else(|| (scheme_id == data.active_scheme).then_some(&data.overrides));
        if let Some(overrides) = overrides {
            apply_overrides(&mut merged, overrides);
        }
        merged
    }

    pub fn binding_for(&self, action: &str) -> Option<KeymapBinding> {
        self.effective_bindings()
            .into_iter()
            .find(|binding| binding.action == action)
    }

    pub fn overrides_snapshot(&self) -> BTreeMap<String, KeymapOverride> {
        let data = self.inner.borrow();
        if data.user_scheme_ids.contains(&data.active_scheme) {
            data.scheme_overrides
                .get(&data.active_scheme)
                .cloned()
                .unwrap_or_default()
        } else {
            data.overrides.clone()
        }
    }

    /// 恢复持久化的用户覆盖（启动装载）。
    pub fn set_overrides(
        &self,
        overrides: BTreeMap<String, KeymapOverride>,
    ) -> Result<(), KeymapError> {
        let mut normalized = BTreeMap::new();
        for (action, value) in overrides {
            if action.trim().is_empty() {
                return Err(KeymapError::EmptyAction);
            }
            let value = match value {
                KeymapOverride::Bind(keystrokes) => {
                    KeymapOverride::Bind(normalize_keystrokes(&keystrokes)?)
                }
                KeymapOverride::Unbind => KeymapOverride::Unbind,
            };
            normalized.insert(action, value);
        }
        let mut data = self.inner.borrow_mut();
        data.overrides = normalized;
        data.revision += 1;
        Ok(())
    }

    /// 同步用户（可变）键位方案及其各自覆盖；替换上一次由本方法注册的全部用户方案。
    ///
    /// 校验：方案 id 非空且不与内置/插件方案冲突、方案 id 唯一、父方案存在且父链无环、
    /// 覆盖动作 id 非空且键串可归一化。成功返回前递增修订号。
    pub fn sync_user_schemes(
        &self,
        schemes: Vec<KeymapScheme>,
        scheme_overrides: BTreeMap<String, BTreeMap<String, KeymapOverride>>,
    ) -> Result<(), KeymapError> {
        let mut data = self.inner.borrow_mut();
        let existing_ids: BTreeSet<String> = data
            .schemes
            .keys()
            .filter(|id| !data.user_scheme_ids.contains(*id))
            .cloned()
            .collect();
        let mut new_ids: BTreeSet<String> = BTreeSet::new();
        for scheme in &schemes {
            if scheme.id.trim().is_empty() {
                return Err(KeymapError::SchemeNotFound(String::new()));
            }
            if existing_ids.contains(&scheme.id) || !new_ids.insert(scheme.id.clone()) {
                return Err(KeymapError::DuplicateScheme(scheme.id.clone()));
            }
        }
        let parent_map: BTreeMap<&str, Option<&str>> = schemes
            .iter()
            .map(|scheme| (scheme.id.as_str(), scheme.parent.as_deref()))
            .collect();
        for scheme in &schemes {
            if let Some(parent) = &scheme.parent {
                if parent == &scheme.id {
                    return Err(KeymapError::ParentCycle(parent.clone()));
                }
                if !existing_ids.contains(parent) && !new_ids.contains(parent) {
                    return Err(KeymapError::UnknownParent(parent.clone()));
                }
            }
            let mut seen = BTreeSet::new();
            let mut current = Some(scheme.id.as_str());
            while let Some(id) = current {
                if !seen.insert(id) {
                    return Err(KeymapError::ParentCycle(id.to_string()));
                }
                match parent_map.get(id) {
                    Some(Some(parent)) if new_ids.contains(*parent) => current = Some(*parent),
                    _ => break,
                }
            }
        }
        let mut normalized: BTreeMap<String, BTreeMap<String, KeymapOverride>> = BTreeMap::new();
        for (scheme_id, overrides) in scheme_overrides {
            if !new_ids.contains(&scheme_id) {
                continue;
            }
            let mut map = BTreeMap::new();
            for (action, value) in overrides {
                if action.trim().is_empty() {
                    return Err(KeymapError::EmptyAction);
                }
                let value = match value {
                    KeymapOverride::Bind(keystrokes) => {
                        KeymapOverride::Bind(normalize_keystrokes(&keystrokes)?)
                    }
                    KeymapOverride::Unbind => KeymapOverride::Unbind,
                };
                map.insert(action, value);
            }
            normalized.insert(scheme_id, map);
        }
        for id in &new_ids {
            normalized.entry(id.clone()).or_default();
        }
        let old_ids: Vec<String> = data.user_scheme_ids.iter().cloned().collect();
        for id in &old_ids {
            data.schemes.remove(id);
            data.scheme_overrides.remove(id);
        }
        for scheme in schemes {
            data.schemes.insert(scheme.id.clone(), scheme);
        }
        data.user_scheme_ids = new_ids;
        data.scheme_overrides = normalized;
        if !data.schemes.contains_key(&data.active_scheme) {
            data.active_scheme = DEFAULT_KEYMAP_SCHEME_ID.to_string();
        }
        data.revision += 1;
        Ok(())
    }

    /// 写入/清除单动作用户覆盖；返回写入后受影响键串的冲突清单。
    pub fn set_override(
        &self,
        action: &str,
        value: Option<KeymapOverride>,
    ) -> Result<Vec<KeymapConflict>, KeymapError> {
        if action.trim().is_empty() {
            return Err(KeymapError::EmptyAction);
        }
        let normalized = match value {
            Some(KeymapOverride::Bind(keystrokes)) => {
                Some(KeymapOverride::Bind(normalize_keystrokes(&keystrokes)?))
            }
            other => other,
        };
        {
            let mut data = self.inner.borrow_mut();
            let active = data.active_scheme.clone();
            if data.user_scheme_ids.contains(&active) {
                let map = data.scheme_overrides.entry(active).or_default();
                match normalized {
                    Some(value) => {
                        map.insert(action.to_string(), value);
                    }
                    None => {
                        map.remove(action);
                    }
                }
            } else {
                match normalized {
                    Some(value) => {
                        data.overrides.insert(action.to_string(), value);
                    }
                    None => {
                        data.overrides.remove(action);
                    }
                }
            }
            data.revision += 1;
        }
        let action_binding = self.binding_for(action);
        Ok(match action_binding {
            Some(binding) => self
                .conflicts()
                .into_iter()
                .filter(|conflict| {
                    conflict.keystrokes == binding.keystrokes
                        && conflict.context == binding.context
                        && conflict.actions.iter().any(|item| item == action)
                })
                .collect(),
            None => Vec::new(),
        })
    }

    pub fn clear_override(&self, action: &str) -> Result<(), KeymapError> {
        self.set_override(action, None).map(|_| ())
    }

    /// 当前方案的全部键位冲突（按归一化键串 + 上下文分组）。
    pub fn conflicts(&self) -> Vec<KeymapConflict> {
        group_conflicts(&self.effective_bindings())
    }

    /// 指定键串/上下文上的冲突（不含 except_action）。
    pub fn conflicts_for(
        &self,
        keystrokes: &str,
        context: Option<&str>,
        except_action: Option<&str>,
    ) -> Result<Vec<KeymapConflict>, KeymapError> {
        let normalized = normalize_keystrokes(keystrokes)?;
        let bindings: Vec<KeymapBinding> = self
            .effective_bindings()
            .into_iter()
            .filter(|binding| {
                Some(binding.action.as_str()) != except_action
                    && binding.keystrokes == normalized
                    && binding.context.as_deref() == context
            })
            .collect();
        Ok(group_conflicts(&bindings))
    }
}

fn apply_overrides(
    bindings: &mut Vec<KeymapBinding>,
    overrides: &BTreeMap<String, KeymapOverride>,
) {
    for (action, user) in overrides {
        if let Some(existing) = bindings.iter_mut().find(|item| &item.action == action) {
            match user {
                KeymapOverride::Bind(keystrokes) => {
                    existing.keystrokes = keystrokes.clone();
                }
                KeymapOverride::Unbind => {
                    existing.action.clear();
                }
            }
        } else if let KeymapOverride::Bind(keystrokes) = user {
            bindings.push(KeymapBinding::new(action.clone(), keystrokes.clone()));
        }
    }
    bindings.retain(|binding| !binding.action.is_empty());
}

fn group_conflicts(bindings: &[KeymapBinding]) -> Vec<KeymapConflict> {
    let mut groups: BTreeMap<(String, Option<String>), BTreeSet<String>> = BTreeMap::new();
    for binding in bindings {
        groups
            .entry((binding.keystrokes.clone(), binding.context.clone()))
            .or_default()
            .insert(binding.action.clone());
    }
    groups
        .into_iter()
        .filter(|(_, actions)| actions.len() > 1)
        .map(|((keystrokes, context), actions)| KeymapConflict {
            keystrokes,
            context,
            actions: actions.into_iter().collect(),
        })
        .collect()
}

/// 把平台绑定列表交给产品键位层；不依赖 GPUI。
pub fn bindings_for_scheme(service: &KeymapService, scheme_id: &str) -> Vec<KeymapBinding> {
    service.effective_bindings_for(scheme_id)
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(KeymapService::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::path::PathBuf;

    struct KeymapPlugin;

    impl Plugin for KeymapPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("keymap-plugin", "Keymap Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute(
                host,
                KeymapContribution::Bindings {
                    scheme: DEFAULT_KEYMAP_SCHEME_ID.to_string(),
                    bindings: vec![
                        KeymapBinding::new("Plugin.Action", "Ctrl+Alt+P"),
                        KeymapBinding::new("Plugin.Radio", "alt-9").with_context("editor"),
                    ],
                },
            );
            contribute(
                host,
                KeymapContribution::scheme(
                    KeymapScheme::new("plugin-scheme", "插件方案")
                        .with_parent(DEFAULT_KEYMAP_SCHEME_ID)
                        .with_bindings([KeymapBinding::new("Plugin.Action", "ctrl-alt-q")]),
                ),
            );
        }
    }

    #[test]
    fn normalize_keystrokes_accepts_human_and_gpui_forms() {
        assert_eq!(
            normalize_keystrokes("Ctrl+Shift+A").unwrap(),
            "ctrl-shift-a"
        );
        assert_eq!(
            normalize_keystrokes("shift+alt+ctrl+f6").unwrap(),
            "ctrl-alt-shift-f6"
        );
        assert_eq!(
            normalize_keystrokes("ctrl-k ctrl-c").unwrap(),
            "ctrl-k ctrl-c"
        );
        assert_eq!(normalize_keystrokes("  F12 ").unwrap(), "f12");
        assert!(matches!(
            normalize_keystrokes("ctrl-shift"),
            Err(KeymapError::InvalidKeystrokes(_))
        ));
        assert!(matches!(
            normalize_keystrokes(""),
            Err(KeymapError::EmptyKeystrokes) | Err(KeymapError::InvalidKeystrokes(_))
        ));
    }

    #[test]
    fn scheme_inheritance_and_user_overrides_merge_in_order() {
        let service = KeymapService::new();
        service.set_base_scheme(
            KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, "默认").with_bindings([
                KeymapBinding::new("SaveAll", "ctrl-s"),
                KeymapBinding::new("GotoAction", "ctrl-shift-a"),
            ]),
        );
        service
            .register_scheme(
                KeymapScheme::new("idea", "IDEA")
                    .with_parent(DEFAULT_KEYMAP_SCHEME_ID)
                    .with_bindings([KeymapBinding::new("SaveAll", "ctrl-shift-s")]),
            )
            .unwrap();
        service.set_active_scheme("idea").unwrap();
        let bindings = service.effective_bindings();
        assert_eq!(
            bindings
                .iter()
                .find(|b| b.action == "SaveAll")
                .unwrap()
                .keystrokes,
            "ctrl-shift-s",
            "子方案覆盖父方案的同动作绑定"
        );
        assert_eq!(
            bindings
                .iter()
                .find(|b| b.action == "GotoAction")
                .unwrap()
                .keystrokes,
            "ctrl-shift-a",
            "父方案其他动作继续继承"
        );
        service
            .set_override("SaveAll", Some(KeymapOverride::Bind("alt-s".into())))
            .unwrap();
        assert_eq!(service.binding_for("SaveAll").unwrap().keystrokes, "alt-s");
        service
            .set_override("GotoAction", Some(KeymapOverride::Unbind))
            .unwrap();
        assert!(service.binding_for("GotoAction").is_none());
        assert_eq!(service.overrides_snapshot().len(), 2);
    }

    #[test]
    fn conflicts_report_all_actions_sharing_a_shortcut_and_ignore_context_mismatch() {
        let service = KeymapService::new();
        service.set_base_scheme(
            KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, "默认").with_bindings([
                KeymapBinding::new("A", "ctrl-k"),
                KeymapBinding::new("B", "ctrl-k"),
                KeymapBinding::new("C", "ctrl-k").with_context("editor"),
                KeymapBinding::new("D", "ctrl-l"),
            ]),
        );
        let conflicts = service.conflicts();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].keystrokes, "ctrl-k");
        assert_eq!(conflicts[0].context, None);
        assert_eq!(conflicts[0].actions, vec!["A", "B"]);
        assert!(
            service
                .conflicts_for("Ctrl+L", None, Some("D"))
                .unwrap()
                .is_empty()
        );
        let new_conflicts = service
            .set_override("D", Some(KeymapOverride::Bind("ctrl-k".into())))
            .unwrap();
        assert_eq!(new_conflicts.len(), 1);
        assert!(new_conflicts[0].actions.contains(&"D".to_string()));
    }

    #[test]
    fn parent_cycles_and_unknown_parents_are_rejected() {
        let service = KeymapService::new();
        assert!(matches!(
            service.register_scheme(KeymapScheme::new("child", "Child").with_parent("missing")),
            Err(KeymapError::UnknownParent(_))
        ));
        service
            .register_scheme(KeymapScheme::new("a", "A").with_parent(DEFAULT_KEYMAP_SCHEME_ID))
            .unwrap();
        service
            .register_scheme(KeymapScheme::new("b", "B").with_parent("a"))
            .unwrap();
        service
            .register_scheme(KeymapScheme::new("a2", "A2").with_parent("b"))
            .unwrap();
        // 直接篡改父链成环，确认解析返回错误而不是死循环。
        service
            .inner
            .borrow_mut()
            .schemes
            .get_mut("a")
            .unwrap()
            .parent = Some("a2".to_string());
        let cycle = service.chain(&service.inner.borrow(), "a2");
        assert!(matches!(cycle, Err(KeymapError::ParentCycle(_))));
    }

    #[test]
    fn plugin_contributions_flow_through_extension_point() {
        let app = Application::new(PathBuf::from("target/test-tmp/keymap-tests"));
        declare_extensions(&app).expect("声明键位扩展点");
        let report = app.load_plugins(&[&KeymapPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let keymap = app.keymap();
        keymap.set_base_scheme(
            KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, "默认")
                .with_bindings([KeymapBinding::new("SaveAll", "ctrl-s")]),
        );
        for entry in app.extensions().items(&KEYMAP_EP) {
            keymap.apply_contribution((*entry.value).clone()).unwrap();
        }
        assert_eq!(
            keymap.binding_for("Plugin.Action").unwrap().keystrokes,
            "ctrl-alt-p"
        );
        assert!(
            keymap
                .schemes()
                .iter()
                .any(|scheme| scheme.id == "plugin-scheme")
        );
        keymap.set_active_scheme("plugin-scheme").unwrap();
        assert_eq!(
            keymap.binding_for("Plugin.Action").unwrap().keystrokes,
            "ctrl-alt-q",
            "子方案覆盖父方案绑定"
        );
        assert_eq!(keymap.binding_for("SaveAll").unwrap().keystrokes, "ctrl-s");
    }

    #[test]
    fn persisted_overrides_round_trip() {
        let service = KeymapService::new();
        service.set_base_scheme(
            KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, "默认")
                .with_bindings([KeymapBinding::new("A", "ctrl-a")]),
        );
        let _ = service.set_override("A", Some(KeymapOverride::Bind("alt-a".into())));
        let _ = service.set_override("B", Some(KeymapOverride::Unbind));
        let snapshot = service.overrides_snapshot();
        let restored = KeymapService::new();
        restored.set_base_scheme(
            KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, "默认").with_bindings([
                KeymapBinding::new("A", "ctrl-a"),
                KeymapBinding::new("B", "ctrl-b"),
            ]),
        );
        restored.set_overrides(snapshot).unwrap();
        assert_eq!(restored.binding_for("A").unwrap().keystrokes, "alt-a");
        assert!(restored.binding_for("B").is_none());
    }
    #[test]
    fn user_schemes_keep_their_own_overrides_and_validate_names() {
        let service = KeymapService::new();
        service.set_base_scheme(
            KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, "默认")
                .with_bindings([KeymapBinding::new("SaveAll", "ctrl-s")]),
        );
        let mut overrides = BTreeMap::new();
        overrides.insert(
            "custom".to_string(),
            BTreeMap::from([
                ("SaveAll".to_string(), KeymapOverride::Bind("alt-s".into())),
                (
                    "Extra".to_string(),
                    KeymapOverride::Bind("ctrl-alt-e".into()),
                ),
            ]),
        );
        service
            .sync_user_schemes(
                vec![
                    KeymapScheme::new("custom", "自定义").with_parent(DEFAULT_KEYMAP_SCHEME_ID),
                    KeymapScheme::new("child", "子方案").with_parent("custom"),
                ],
                overrides,
            )
            .unwrap();
        assert_eq!(
            service
                .effective_bindings_for("custom")
                .into_iter()
                .find(|b| b.action == "SaveAll")
                .unwrap()
                .keystrokes,
            "alt-s"
        );
        assert_eq!(
            service
                .effective_bindings_for("child")
                .into_iter()
                .find(|b| b.action == "SaveAll")
                .unwrap()
                .keystrokes,
            "ctrl-s"
        );
        assert_eq!(service.binding_for("SaveAll").unwrap().keystrokes, "ctrl-s");
        assert!(matches!(
            service.sync_user_schemes(
                vec![KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, "重复")],
                BTreeMap::new(),
            ),
            Err(KeymapError::DuplicateScheme(_))
        ));
        assert!(matches!(
            service.sync_user_schemes(
                vec![
                    KeymapScheme::new("u1", "U1"),
                    KeymapScheme::new("u1", "U1 again"),
                ],
                BTreeMap::new(),
            ),
            Err(KeymapError::DuplicateScheme(_))
        ));
        assert!(matches!(
            service.sync_user_schemes(
                vec![KeymapScheme::new("u2", "U2").with_parent("missing")],
                BTreeMap::new(),
            ),
            Err(KeymapError::UnknownParent(_))
        ));
        service.set_active_scheme("custom").unwrap();
        service
            .sync_user_schemes(
                vec![KeymapScheme::new("next", "下一个").with_parent(DEFAULT_KEYMAP_SCHEME_ID)],
                BTreeMap::new(),
            )
            .unwrap();
        assert!(service.scheme("custom").is_none());
        assert!(service.scheme("next").is_some());
        assert_eq!(service.active_scheme_id(), DEFAULT_KEYMAP_SCHEME_ID);
    }
}
