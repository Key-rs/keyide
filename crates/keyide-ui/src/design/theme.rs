//! 通用 UI 主题与 Laf 管理（UIF-2）：`UITheme` / `UIThemeBean` / `UIThemeLookAndFeelInfo` /
//! `LafManager` / `UiThemeProvider` / `ThemeMetadataRegistry`。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

use keyide_platform::appearance::ThemeKind;
use keyide_platform::ui::theme::{ThemeTokenMetadata, TokenKind};

use super::color::UiColor;

/// 一套解析后的 UI 主题（颜色/值表；产品负责从主题 JSON 构造）。
#[derive(Clone, Debug, PartialEq)]
pub struct UITheme {
    pub id: String,
    pub name: String,
    pub kind: ThemeKind,
    pub parent: Option<String>,
    pub colors: BTreeMap<String, UiColor>,
    pub values: BTreeMap<String, String>,
    pub metadata: Vec<ThemeTokenMetadata>,
}

impl UITheme {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: ThemeKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            parent: None,
            colors: BTreeMap::new(),
            values: BTreeMap::new(),
            metadata: Vec::new(),
        }
    }

    pub fn with_parent(mut self, parent: impl Into<String>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    pub fn with_color(mut self, key: impl Into<String>, color: UiColor) -> Self {
        self.colors.insert(key.into(), color);
        self
    }

    pub fn with_value(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }

    pub fn with_metadata(mut self, metadata: impl IntoIterator<Item = ThemeTokenMetadata>) -> Self {
        self.metadata = metadata.into_iter().collect();
        self
    }

    pub fn color(&self, key: &str) -> Option<UiColor> {
        self.colors.get(key).copied()
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.colors.contains_key(key) || self.values.contains_key(key)
    }

    pub fn is_dark(&self) -> bool {
        self.kind == ThemeKind::Dark
    }

    /// 主题自身元数据完整性校验：id/name 非空、每条令牌元数据合法且 key 不重复。
    pub fn validate_metadata(&self) -> Result<(), ThemeError> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err(ThemeError::InvalidMetadata(
                "主题 id/name 不能为空".to_string(),
            ));
        }
        let mut seen = BTreeSet::new();
        for metadata in &self.metadata {
            metadata.validate().map_err(ThemeError::InvalidMetadata)?;
            if !seen.insert(metadata.key.as_str()) {
                return Err(ThemeError::DuplicateToken(metadata.key.clone()));
            }
        }
        Ok(())
    }

    /// 结合全局令牌元数据注册表做完整校验（缺键/未知键/废弃键/类型不符）。
    pub fn validate_with_registry(
        &self,
        registry: &ThemeMetadataRegistry,
    ) -> Result<(), ThemeError> {
        self.validate_metadata()?;
        let report = registry.validate_theme(self);
        if !report.is_ok() {
            return Err(ThemeError::InvalidMetadata(format!(
                "主题 {} 元数据覆盖不完整: missing={:?} unknown={:?} deprecated={:?}",
                self.id, report.missing, report.unknown, report.deprecated
            )));
        }
        let kinds = registry.validate_theme_kinds(self);
        if !kinds.is_empty() {
            return Err(ThemeError::InvalidMetadata(format!(
                "主题 {} 令牌类型不符: {:?}",
                self.id, kinds
            )));
        }
        Ok(())
    }

    fn merge_missing_from(&mut self, parent: &UITheme) {
        for (key, color) in &parent.colors {
            self.colors.entry(key.clone()).or_insert(*color);
        }
        for (key, value) in &parent.values {
            self.values
                .entry(key.clone())
                .or_insert_with(|| value.clone());
        }
    }
}

/// 主题声明 Bean（提供者/插件声明主题时使用）。
#[derive(Clone, Debug, PartialEq)]
pub struct UIThemeBean {
    pub id: String,
    pub name: String,
    pub kind: ThemeKind,
    pub parent: Option<String>,
    pub colors: BTreeMap<String, UiColor>,
    pub values: BTreeMap<String, String>,
}

impl UIThemeBean {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: ThemeKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            parent: None,
            colors: BTreeMap::new(),
            values: BTreeMap::new(),
        }
    }

    pub fn with_parent(mut self, parent: impl Into<String>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    pub fn with_color(mut self, key: impl Into<String>, color: UiColor) -> Self {
        self.colors.insert(key.into(), color);
        self
    }

    pub fn with_value(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }

    pub fn into_theme(self) -> UITheme {
        UITheme {
            id: self.id,
            name: self.name,
            kind: self.kind,
            parent: self.parent,
            colors: self.colors,
            values: self.values,
            metadata: Vec::new(),
        }
    }
}

/// 主题列表项（对应 `UIThemeLookAndFeelInfo`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UIThemeLookAndFeelInfo {
    pub id: String,
    pub name: String,
    pub kind: ThemeKind,
    pub parent: Option<String>,
}

impl UIThemeLookAndFeelInfo {
    pub fn from_theme(theme: &UITheme) -> Self {
        Self {
            id: theme.id.clone(),
            name: theme.name.clone(),
            kind: theme.kind,
            parent: theme.parent.clone(),
        }
    }

    pub fn is_dark(&self) -> bool {
        self.kind == ThemeKind::Dark
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeError {
    NotFound(String),
    MissingParent(String),
    DuplicateTheme(String),
    DuplicateToken(String),
    InvalidMetadata(String),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "主题不存在: {id}"),
            Self::MissingParent(id) => write!(f, "父主题不存在: {id}"),
            Self::DuplicateTheme(id) => write!(f, "主题 id 重复: {id}"),
            Self::DuplicateToken(key) => write!(f, "主题令牌元数据重复: {key}"),
            Self::InvalidMetadata(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ThemeError {}

/// 主题切换监听订阅句柄；drop 时退订。
pub struct ThemeSubscription {
    inner: Rc<RefCell<LafInner>>,
    id: u64,
}

impl Drop for ThemeSubscription {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.try_borrow_mut() {
            inner
                .listeners
                .retain(|(listener_id, _)| *listener_id != self.id);
        }
    }
}

type ThemeListener = Rc<dyn Fn(&UITheme)>;

struct LafInner {
    themes: BTreeMap<String, UITheme>,
    active: Option<String>,
    failures: Vec<String>,
    revision: u64,
    next_listener: u64,
    listeners: Vec<(u64, ThemeListener)>,
}

/// Laf 管理器（对应 `LafManager`/`UIThemeProviderListManager` 的通用实现）。
#[derive(Clone)]
pub struct LafManager {
    inner: Rc<RefCell<LafInner>>,
}

impl Default for LafManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LafManager {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(LafInner {
                themes: BTreeMap::new(),
                active: None,
                failures: Vec::new(),
                revision: 0,
                next_listener: 1,
                listeners: Vec::new(),
            })),
        }
    }

    pub fn add_theme(&self, mut theme: UITheme) -> Result<(), ThemeError> {
        let mut inner = self.inner.borrow_mut();
        if inner.themes.contains_key(&theme.id) {
            return Err(ThemeError::DuplicateTheme(theme.id));
        }
        if let Some(parent_id) = &theme.parent {
            let Some(parent) = inner.themes.get(parent_id).cloned() else {
                let message = format!("主题 {} 的父主题 {} 不存在", theme.id, parent_id);
                inner.failures.push(message);
                return Err(ThemeError::MissingParent(parent_id.clone()));
            };
            theme.merge_missing_from(&parent);
        }
        let is_first = inner.themes.is_empty();
        let id = theme.id.clone();
        inner.themes.insert(id.clone(), theme);
        if is_first || inner.active.is_none() {
            inner.active = Some(id);
        }
        inner.revision = inner.revision.saturating_add(1);
        Ok(())
    }

    pub fn remove_theme(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let removed = inner.themes.remove(id).is_some();
        if removed {
            if inner.active.as_deref() == Some(id) {
                inner.active = inner.themes.keys().next().cloned();
            }
            inner.revision = inner.revision.saturating_add(1);
        }
        removed
    }

    pub fn set_active(&self, id: &str) -> Result<UITheme, ThemeError> {
        let (theme, listeners) = {
            let mut inner = self.inner.borrow_mut();
            let Some(theme) = inner.themes.get(id).cloned() else {
                return Err(ThemeError::NotFound(id.to_string()));
            };
            inner.active = Some(id.to_string());
            inner.revision = inner.revision.saturating_add(1);
            let listeners: Vec<ThemeListener> = inner
                .listeners
                .iter()
                .map(|(_, listener)| listener.clone())
                .collect();
            (theme, listeners)
        };
        for listener in listeners {
            listener(&theme);
        }
        Ok(theme)
    }

    pub fn active(&self) -> Option<UITheme> {
        let inner = self.inner.borrow();
        inner
            .active
            .as_ref()
            .and_then(|id| inner.themes.get(id).cloned())
    }

    pub fn active_id(&self) -> Option<String> {
        self.inner.borrow().active.clone()
    }

    pub fn theme(&self, id: &str) -> Option<UITheme> {
        self.inner.borrow().themes.get(id).cloned()
    }

    pub fn available(&self) -> Vec<UIThemeLookAndFeelInfo> {
        self.inner
            .borrow()
            .themes
            .values()
            .map(UIThemeLookAndFeelInfo::from_theme)
            .collect()
    }

    pub fn failures(&self) -> Vec<String> {
        self.inner.borrow().failures.clone()
    }

    pub fn record_failure(&self, message: impl Into<String>) {
        let mut inner = self.inner.borrow_mut();
        inner.failures.push(message.into());
        inner.revision = inner.revision.saturating_add(1);
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    pub fn subscribe(&self, listener: impl Fn(&UITheme) + 'static) -> ThemeSubscription {
        let mut inner = self.inner.borrow_mut();
        let id = inner.next_listener;
        inner.next_listener = inner.next_listener.saturating_add(1);
        inner.listeners.push((id, Rc::new(listener)));
        drop(inner);
        ThemeSubscription {
            inner: Rc::clone(&self.inner),
            id,
        }
    }
}

/// 主题提供者（对应 `UiThemeProvider`/`UIThemeProvider`）。
pub trait UiThemeProvider {
    fn id(&self) -> &str;
    fn themes(&self) -> Vec<UITheme>;
}

/// 汇总多个主题提供者（对应 `UIThemeProviderListManager`）。
#[derive(Clone, Default)]
pub struct UIThemeProviderListManager {
    providers: Vec<Rc<dyn UiThemeProvider>>,
}

impl UIThemeProviderListManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_provider(&mut self, provider: Rc<dyn UiThemeProvider>) -> &mut Self {
        self.providers.push(provider);
        self
    }

    pub fn providers(&self) -> &[Rc<dyn UiThemeProvider>] {
        &self.providers
    }

    pub fn themes(&self) -> Vec<UITheme> {
        self.providers
            .iter()
            .flat_map(|provider| provider.themes())
            .collect()
    }

    pub fn load_into(&self, laf: &LafManager) {
        for theme in self.themes() {
            if let Err(error) = laf.add_theme(theme) {
                laf.record_failure(error.to_string());
            }
        }
    }
}

/// 主题元数据校验结果（coverage/废弃 key 检测）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeMetadataReport {
    pub missing: Vec<String>,
    pub unknown: Vec<String>,
    pub deprecated: Vec<String>,
}

impl ThemeMetadataReport {
    pub fn is_ok(&self) -> bool {
        self.missing.is_empty() && self.unknown.is_empty() && self.deprecated.is_empty()
    }
}

/// 主题令牌元数据注册表（对应 `UIThemeMetadata`）。
#[derive(Clone, Default)]
pub struct ThemeMetadataRegistry {
    metadata: Vec<ThemeTokenMetadata>,
}

impl ThemeMetadataRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_metadata(metadata: impl IntoIterator<Item = ThemeTokenMetadata>) -> Self {
        let mut registry = Self::new();
        for item in metadata {
            let _ = registry.register(item);
        }
        registry
    }

    pub fn register(&mut self, metadata: ThemeTokenMetadata) -> Result<(), ThemeError> {
        metadata.validate().map_err(ThemeError::InvalidMetadata)?;
        if self
            .metadata
            .iter()
            .any(|existing| existing.key == metadata.key)
        {
            return Err(ThemeError::DuplicateToken(metadata.key));
        }
        self.metadata.push(metadata);
        Ok(())
    }

    pub fn metadata(&self) -> &[ThemeTokenMetadata] {
        &self.metadata
    }

    pub fn metadata_for(&self, key: &str) -> Option<&ThemeTokenMetadata> {
        self.metadata.iter().find(|item| item.key == key)
    }

    pub fn validate_theme(&self, theme: &UITheme) -> ThemeMetadataReport {
        let mut report = ThemeMetadataReport::default();
        let known: BTreeSet<&str> = self.metadata.iter().map(|item| item.key.as_str()).collect();
        for item in &self.metadata {
            if !theme.contains_key(&item.key) {
                report.missing.push(item.key.clone());
            }
            if item.deprecated && theme.contains_key(&item.key) {
                report.deprecated.push(item.key.clone());
            }
        }
        if !self.metadata.is_empty() {
            for key in theme.colors.keys().chain(theme.values.keys()) {
                if !known.contains(key.as_str()) {
                    report.unknown.push(key.clone());
                }
            }
        }
        report.unknown.sort();
        report.unknown.dedup();
        report
    }

    /// 按元数据 kind 检查主题值是否存在（颜色 vs 值表）。
    pub fn validate_theme_kinds(&self, theme: &UITheme) -> Vec<String> {
        let mut failures = Vec::new();
        for item in &self.metadata {
            match item.kind {
                TokenKind::Color => {
                    if theme.color(&item.key).is_none() {
                        failures.push(item.key.clone());
                    }
                }
                TokenKind::Float
                | TokenKind::Integer
                | TokenKind::String
                | TokenKind::Boolean
                | TokenKind::Insets
                | TokenKind::Icon
                | TokenKind::Other => {
                    if theme.value(&item.key).is_none() {
                        failures.push(item.key.clone());
                    }
                }
            }
        }
        failures
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::ui::theme::{ThemeTokenMetadata, TokenKind};

    fn theme(id: &str, kind: ThemeKind) -> UITheme {
        UITheme::new(id, id, kind).with_color("panel", UiColor::transparent())
    }

    #[test]
    fn laf_manager_switches_theme_inherits_parent_and_notifies() {
        let laf = LafManager::new();
        laf.add_theme(
            UITheme::new("base", "Base", ThemeKind::Dark)
                .with_color("panel", UiColor::transparent())
                .with_value("font", "12"),
        )
        .unwrap();
        laf.add_theme(
            UITheme::new("child", "Child", ThemeKind::Dark)
                .with_parent("base")
                .with_color("accent", UiColor::transparent()),
        )
        .unwrap();
        let child = laf.theme("child").expect("child");
        assert!(child.color("panel").is_some(), "继承父主题颜色");
        assert_eq!(child.value("font"), Some("12"));

        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let subscription = laf.subscribe(move |theme| log.borrow_mut().push(theme.id.clone()));
        laf.set_active("child").unwrap();
        assert_eq!(laf.active_id().as_deref(), Some("child"));
        assert_eq!(*seen.borrow(), vec!["child".to_string()]);
        drop(subscription);
        laf.set_active("base").unwrap();
        assert_eq!(seen.borrow().len(), 1, "退订后不再通知");
        assert!(matches!(
            laf.set_active("missing"),
            Err(ThemeError::NotFound(_))
        ));
        assert!(matches!(
            laf.add_theme(UITheme::new("orphan", "Orphan", ThemeKind::Dark).with_parent("nope")),
            Err(ThemeError::MissingParent(_))
        ));
        assert!(!laf.failures().is_empty());
    }

    #[test]
    fn metadata_registry_detects_missing_unknown_and_deprecated_keys() {
        let mut registry = ThemeMetadataRegistry::new();
        registry
            .register(ThemeTokenMetadata::new(
                "panel",
                TokenKind::Color,
                "面板底色",
            ))
            .unwrap();
        registry
            .register(
                ThemeTokenMetadata::new("old", TokenKind::Color, "旧键")
                    .deprecated("用 panel 替代"),
            )
            .unwrap();
        assert!(matches!(
            registry.register(ThemeTokenMetadata::new("panel", TokenKind::Color, "重复")),
            Err(ThemeError::DuplicateToken(_))
        ));
        let theme = UITheme::new("t", "T", ThemeKind::Dark)
            .with_color("panel", UiColor::transparent())
            .with_color("old", UiColor::transparent())
            .with_color("unknown", UiColor::transparent());
        let report = registry.validate_theme(&theme);
        assert!(report.missing.is_empty());
        assert_eq!(report.deprecated, vec!["old".to_string()]);
        assert_eq!(report.unknown, vec!["unknown".to_string()]);
        assert!(!report.is_ok());
        let kinds = registry.validate_theme_kinds(&theme);
        assert!(kinds.is_empty());
    }

    #[test]
    fn theme_validate_metadata_and_registry_coverage() {
        let mut registry = ThemeMetadataRegistry::new();
        registry
            .register(ThemeTokenMetadata::new("panel", TokenKind::Color, "底色"))
            .unwrap();
        registry
            .register(ThemeTokenMetadata::new("radius", TokenKind::Float, "圆角"))
            .unwrap();
        let theme = UITheme::new("t", "T", ThemeKind::Dark)
            .with_color("panel", UiColor::transparent())
            .with_value("radius", "4")
            .with_metadata([ThemeTokenMetadata::new("panel", TokenKind::Color, "底色")]);
        assert!(theme.validate_metadata().is_ok());
        // 主题缺键 + 未知键均拒绝
        let incomplete = UITheme::new("t", "T", ThemeKind::Dark)
            .with_color("panel", UiColor::transparent())
            .with_color("extra", UiColor::transparent());
        assert!(incomplete.validate_with_registry(&registry).is_err());
        // 类型不符：radius 放在 colors 而非 values
        let wrong_kind = UITheme::new("t", "T", ThemeKind::Dark)
            .with_color("panel", UiColor::transparent())
            .with_color("radius", UiColor::transparent());
        assert!(wrong_kind.validate_with_registry(&registry).is_err());
        // 主题内元数据重复 key 拒绝
        let duplicate = UITheme::new("t", "T", ThemeKind::Dark).with_metadata([
            ThemeTokenMetadata::new("panel", TokenKind::Color, "a"),
            ThemeTokenMetadata::new("panel", TokenKind::Color, "b"),
        ]);
        assert!(matches!(
            duplicate.validate_metadata(),
            Err(ThemeError::DuplicateToken(_))
        ));
        assert!(
            UITheme::new(" ", "T", ThemeKind::Dark)
                .validate_metadata()
                .is_err()
        );
        let complete = theme.clone();
        assert!(complete.validate_with_registry(&registry).is_ok());
        let _ = theme;
    }

    #[test]
    fn provider_list_loads_beans_into_laf() {
        struct Provider(Vec<UITheme>);
        impl UiThemeProvider for Provider {
            fn id(&self) -> &str {
                "provider"
            }
            fn themes(&self) -> Vec<UITheme> {
                self.0.clone()
            }
        }
        let mut providers = UIThemeProviderListManager::new();
        providers.add_provider(Rc::new(Provider(vec![
            UIThemeBean::new("bean", "Bean", ThemeKind::Light)
                .with_color("panel", UiColor::transparent())
                .into_theme(),
        ])));
        let laf = LafManager::new();
        providers.load_into(&laf);
        assert_eq!(laf.available().len(), 1);
        assert_eq!(laf.active().map(|theme| theme.id), Some("bean".to_string()));
        assert!(laf.failures().is_empty());
        let _ = theme("unused", ThemeKind::Dark);
    }
}
