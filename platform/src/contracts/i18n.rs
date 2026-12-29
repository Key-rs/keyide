//! 平台国际化内核：英文基础 bundle + IDEA 兼容的本地化查找 + 纯数据语言包。
//!
//! 语言资源位于平台旁路目录 `platform/i18n/`，不放入产品 crate；运行时由
//! [`I18nService::bootstrap`] 发现并加载。`I18nService` 的 catalog 在启动后不可变，
//! 语言选择持久化在 `options/ide.general.xml` 的 `LocalizationStateService` 中，
//! 切换语言只标记 `restartRequired`，新进程启动时才真正生效。

mod language_pack;
mod properties;
mod state;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use crate::application::Application;

pub use language_pack::{
    LanguagePackDescriptor, LanguagePackDiscovery, LanguagePackError, LanguagePackSource,
    discover_language_packs, install_language_pack, read_pack_bundle, read_pack_resource,
};
pub use properties::{
    PropertyError, decode_properties, format_args, format_message, parse_properties,
};
pub use state::{LocalizationState, detect_system_locale};

/// 默认界面语言；英文是基础资源与默认回退。
pub const DEFAULT_LOCALE: &str = "en";
/// 缺译文时的回退语言。
pub const FALLBACK_LOCALE: &str = "en";
/// 内置官方中文语言包的 locale。
pub const OFFICIAL_CHINESE_LOCALE: &str = "zh-CN";

/// BCP-47 标签的规范化表示。首期把英文所有地区变体统一为 `en`，中文保留
/// `zh-CN`/`zh-TW` 等区域，便于后续增加官方繁中包。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocaleTag(String);

impl LocaleTag {
    pub fn en() -> Self {
        Self("en".to_string())
    }

    pub fn parse(raw: &str) -> Self {
        let normalized = raw.trim().replace('_', "-");
        if normalized.is_empty() {
            return Self::en();
        }
        let mut parts = normalized.split('-').filter(|part| !part.is_empty());
        let Some(language) = parts.next() else {
            return Self::en();
        };
        let language = language.to_ascii_lowercase();
        if language == "en" {
            return Self::en();
        }
        let rest = parts.peekable();
        let mut script = None;
        let mut region = None;
        for part in rest {
            if script.is_none()
                && part.len() == 4
                && part.chars().all(|ch| ch.is_ascii_alphabetic())
            {
                let mut normalized = part.to_ascii_lowercase();
                if let Some(first) = normalized.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                script = Some(normalized);
            } else if region.is_none() && (part.len() == 2 || part.len() == 3) {
                region = Some(part.to_ascii_uppercase());
            }
        }
        if language == "zh" && script.is_none() && region.is_none() {
            return Self("zh-CN".to_string());
        }
        if language == "zh" {
            if let Some(script) = &script {
                if script == "Hans" {
                    region = Some("CN".to_string());
                } else if script == "Hant" {
                    region = Some("TW".to_string());
                }
            }
            if region.is_none() {
                region = Some("CN".to_string());
            }
        }
        let mut out = language;
        if let Some(script) = script
            && !(script == "Hans" || script == "Hant")
        {
            out.push('-');
            out.push_str(&script);
        }
        if let Some(region) = region {
            out.push('-');
            out.push_str(&region);
        }
        Self(out)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }

    pub fn region(&self) -> Option<&str> {
        let mut parts = self.0.split('-');
        parts.next()?;
        parts.next()
    }

    /// IDEA `ide.general.xml` 中使用的 locale 值。
    pub fn idea_name(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for LocaleTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 可选语言（供 Language and Region 下拉使用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocaleInfo {
    pub locale: LocaleTag,
    pub display_name: String,
    pub pack_id: Option<String>,
    pub bundled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct I18nDiagnostic {
    pub path: Option<PathBuf>,
    pub message: String,
}

impl fmt::Display for I18nDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.path {
            Some(path) => write!(f, "{}: {}", path.display(), self.message),
            None => f.write_str(&self.message),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct I18nBootstrapReport {
    pub active_locale: LocaleTag,
    pub selected_locale: LocaleTag,
    pub first_run: bool,
    pub packs: Vec<LanguagePackDescriptor>,
    pub locales: Vec<LocaleInfo>,
    pub diagnostics: Vec<I18nDiagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocaleSelection {
    pub selected_locale: LocaleTag,
    pub active_locale: LocaleTag,
    pub restart_required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum I18nError {
    UnknownLocale(String),
    Storage(String),
}

impl fmt::Display for I18nError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownLocale(locale) => write!(f, "找不到界面语言: {locale}"),
            Self::Storage(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for I18nError {}

#[derive(Clone, Debug, Default)]
struct Catalog {
    active_locale: LocaleTag,
    base_bundles: BTreeMap<String, BTreeMap<String, String>>,
    localized_bundles: BTreeMap<String, BTreeMap<String, String>>,
    packs: Vec<LanguagePackDescriptor>,
    locales: Vec<LocaleInfo>,
    diagnostics: Vec<I18nDiagnostic>,
}

impl Default for LocaleTag {
    fn default() -> Self {
        Self::en()
    }
}

struct Inner {
    catalog: Arc<Catalog>,
    state: LocalizationState,
    config_dir: Option<PathBuf>,
}

/// 应用级国际化服务。读取路径为无锁/读锁内的不可变 `Arc<Catalog>`，可在后台任务读取。
pub struct I18nService {
    inner: RwLock<Inner>,
    missing: Mutex<BTreeSet<String>>,
}

impl Default for I18nService {
    fn default() -> Self {
        Self::new()
    }
}

impl I18nService {
    pub fn new() -> Self {
        let catalog = Catalog {
            active_locale: LocaleTag::en(),
            locales: vec![LocaleInfo {
                locale: LocaleTag::en(),
                display_name: "English".to_string(),
                pack_id: None,
                bundled: false,
            }],
            ..Catalog::default()
        };
        Self {
            inner: RwLock::new(Inner {
                catalog: Arc::new(catalog),
                state: LocalizationState::default(),
                config_dir: None,
            }),
            missing: Mutex::new(BTreeSet::new()),
        }
    }

    /// 启动时安装资源根、语言包和语言状态。返回报告供启动日志/测试检查。
    ///
    /// `bundled_root` 提供 `base/` 和 `keyide/`；安装版从安装根的 `plugins/` 加载
    /// 内置语言包，开发版从 `bundled_root/plugins/` 加载。用户语言包在数据根的 `plugins/`。
    pub fn bootstrap(
        &self,
        config_dir: &Path,
        bundled_root: &Path,
        disabled_plugin_ids: &[String],
        legacy_locale: Option<&str>,
        system_locale: Option<&str>,
    ) -> I18nBootstrapReport {
        let user_root = config_dir.join("plugins");
        let mut diagnostics = Vec::new();
        let discovery = discover_language_packs(
            &bundled_language_pack_root(bundled_root),
            Some(&user_root),
            disabled_plugin_ids,
        );
        diagnostics.extend(discovery.errors.into_iter().map(|error| I18nDiagnostic {
            path: Some(error.path),
            message: error.message,
        }));
        let packs = discovery.packs;
        let locales = build_locale_list(&packs);
        let available = |locale: &LocaleTag| -> bool {
            locale.as_str() == "en"
                || packs
                    .iter()
                    .any(|pack| pack.enabled && pack.locale == *locale)
        };

        let persisted = LocalizationState::load(config_dir);
        let first_run = persisted.is_none();
        let mut state = persisted.unwrap_or_default();
        let mut state_changed = first_run;
        if first_run {
            let legacy = legacy_locale
                .map(LocaleTag::parse)
                .filter(|locale| available(locale));
            let detected = legacy
                .unwrap_or_else(|| first_run_locale(detect_system_locale(system_locale), &packs));
            state.selected_locale = detected.clone();
            state.last_selected_locale = detected;
            state.restart_required = false;
        } else {
            if state.selected_locale.as_str() != "en" && !available(&state.selected_locale) {
                diagnostics.push(I18nDiagnostic {
                    path: None,
                    message: format!(
                        "界面语言 {} 没有启用的语言包，已回退到英文",
                        state.selected_locale
                    ),
                });
                state.selected_locale = LocaleTag::en();
                state_changed = true;
            }
            state.last_selected_locale = state.selected_locale.clone();
            state.restart_required = false;
        }
        if state_changed && let Err(error) = state.save(config_dir) {
            diagnostics.push(I18nDiagnostic {
                path: None,
                message: error,
            });
        }

        let active_locale = state.selected_locale.clone();
        let base_dir = bundled_root.join("base").join("messages");
        let base_bundles = load_base_bundles(&base_dir, &mut diagnostics);
        let mut localized_bundles = load_localized_bundles(
            bundled_root,
            &active_locale,
            &base_bundles,
            &mut diagnostics,
        );
        for pack in packs
            .iter()
            .filter(|pack| pack.enabled && pack.locale == active_locale)
        {
            for bundle in base_bundles.keys() {
                if let Some(messages) = read_pack_bundle(pack, &active_locale, bundle) {
                    let entry = localized_bundles.entry(bundle.clone()).or_default();
                    entry.extend(messages);
                }
            }
            if base_bundles.is_empty() {
                diagnostics.push(I18nDiagnostic {
                    path: Some(pack.source.path().to_path_buf()),
                    message: "没有可加载的基础消息 bundle".to_string(),
                });
            }
        }
        let diagnostic_snapshot = diagnostics.clone();
        let catalog = Arc::new(Catalog {
            active_locale,
            base_bundles,
            localized_bundles,
            packs: packs.clone(),
            locales: locales.clone(),
            diagnostics,
        });
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner());
        inner.catalog = catalog;
        inner.state = state.clone();
        inner.config_dir = Some(config_dir.to_path_buf());
        if let Ok(mut missing) = self.missing.lock() {
            missing.clear();
        }
        I18nBootstrapReport {
            active_locale: state.last_selected_locale.clone(),
            selected_locale: state.selected_locale.clone(),
            first_run,
            packs,
            locales,
            diagnostics: diagnostic_snapshot,
        }
    }

    pub fn default_locale(&self) -> String {
        DEFAULT_LOCALE.to_string()
    }

    /// 当前运行实例实际使用的语言；切换语言后直到重启前不变。
    pub fn locale(&self) -> String {
        self.catalog().active_locale.as_str().to_string()
    }

    pub fn active_locale(&self) -> LocaleTag {
        self.catalog().active_locale.clone()
    }

    /// 已选择、将在下次启动生效的语言。
    pub fn selected_locale(&self) -> String {
        self.inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .state
            .selected_locale
            .as_str()
            .to_string()
    }

    pub fn restart_required(&self) -> bool {
        self.inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .state
            .restart_required
    }

    /// 切换界面语言：只写 `selectedLocale` 并标记需要重启，立即返回当前运行语言不变。
    pub fn select_locale(&self, locale: &str) -> Result<LocaleSelection, I18nError> {
        let locale = LocaleTag::parse(locale);
        let catalog = self.catalog();
        if !catalog.locales.iter().any(|info| info.locale == locale) {
            return Err(I18nError::UnknownLocale(locale.as_str().to_string()));
        }
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner());
        let previous = inner.state.clone();
        inner.state.selected_locale = locale.clone();
        inner.state.restart_required = inner.state.selected_locale != inner.catalog.active_locale;
        if let Some(config_dir) = &inner.config_dir
            && let Err(error) = inner.state.save(config_dir)
        {
            inner.state = previous;
            return Err(I18nError::Storage(error));
        }
        Ok(LocaleSelection {
            selected_locale: inner.state.selected_locale.clone(),
            active_locale: inner.catalog.active_locale.clone(),
            restart_required: inner.state.restart_required,
        })
    }

    /// 已启用语言包 + 英文。供 Language and Region / 启动报告使用。
    pub fn available_locale_info(&self) -> Vec<LocaleInfo> {
        self.catalog().locales.clone()
    }

    /// 兼容旧调用：返回可选 locale 的字符串列表。
    pub fn locales(&self) -> Vec<String> {
        self.catalog()
            .locales
            .iter()
            .map(|info| info.locale.as_str().to_string())
            .collect()
    }

    pub fn language_packs(&self) -> Vec<LanguagePackDescriptor> {
        self.catalog().packs.clone()
    }

    pub fn display_name(&self, locale: &str) -> Option<String> {
        let locale = LocaleTag::parse(locale);
        self.catalog()
            .locales
            .iter()
            .find(|info| info.locale == locale)
            .map(|info| info.display_name.clone())
    }

    pub fn diagnostics(&self) -> Vec<I18nDiagnostic> {
        self.catalog().diagnostics.clone()
    }

    pub fn missing_keys(&self) -> Vec<String> {
        self.missing
            .lock()
            .map(|missing| missing.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn state(&self) -> LocalizationState {
        self.inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .state
            .clone()
    }

    fn catalog(&self) -> Arc<Catalog> {
        self.inner
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .catalog
            .clone()
    }

    pub fn text(&self, key: &str) -> Option<String> {
        self.lookup(Some("messages.KeyideBundle"), key)
    }

    /// 按 IntelliJ `bundle:key` 查找；当前 locale 缺译文时回退英文基础 bundle。
    pub fn text_in_bundle(&self, bundle: Option<&str>, key: &str) -> Option<String> {
        self.lookup(bundle, key)
    }

    /// Look up an optional override without falling back to a different language.
    pub fn text_in_active_bundle(&self, bundle: &str, key: &str) -> Option<String> {
        let catalog = self.catalog();
        let bundles = if catalog.active_locale.language() == "en" {
            &catalog.base_bundles
        } else {
            &catalog.localized_bundles
        };
        bundles.get(bundle)?.get(key).cloned()
    }

    fn lookup(&self, bundle: Option<&str>, key: &str) -> Option<String> {
        let catalog = self.catalog();
        let bundle_name = bundle.unwrap_or("messages.KeyideBundle");
        if let Some(messages) = catalog.localized_bundles.get(bundle_name)
            && let Some(value) = messages.get(key)
        {
            return Some(value.clone());
        }
        if let Some(messages) = catalog.base_bundles.get(bundle_name)
            && let Some(value) = messages.get(key)
        {
            return Some(value.clone());
        }
        if let Ok(mut missing) = self.missing.lock() {
            missing.insert(format!("{bundle_name}:{key}"));
        }
        None
    }

    pub fn text_or_key(&self, key: &str) -> String {
        self.text(key).unwrap_or_else(|| key.to_string())
    }

    pub fn text_or_key_in_bundle(&self, bundle: &str, key: &str) -> String {
        self.text_in_bundle(Some(bundle), key)
            .unwrap_or_else(|| key.to_string())
    }

    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        format_args(&self.text_or_key(key), args)
    }

    pub fn format_in_bundle(&self, bundle: &str, key: &str, args: &[(&str, &str)]) -> String {
        format_args(&self.text_or_key_in_bundle(bundle, key), args)
    }
}

fn build_locale_list(packs: &[LanguagePackDescriptor]) -> Vec<LocaleInfo> {
    let mut locales = vec![LocaleInfo {
        locale: LocaleTag::en(),
        display_name: "English".to_string(),
        pack_id: None,
        bundled: false,
    }];
    let mut seen = BTreeSet::new();
    seen.insert("en".to_string());
    for pack in packs.iter().filter(|pack| pack.enabled) {
        let key = pack.locale.as_str().to_string();
        if !seen.insert(key) {
            continue;
        }
        if pack.locale.as_str() == "en" {
            if let Some(english) = locales.first_mut() {
                english.display_name = pack.display_name.clone();
                english.pack_id = Some(pack.id.clone());
                english.bundled = pack.bundled;
            }
            continue;
        }
        locales.push(LocaleInfo {
            locale: pack.locale.clone(),
            display_name: pack.display_name.clone(),
            pack_id: Some(pack.id.clone()),
            bundled: pack.bundled,
        });
    }
    locales
}

fn first_run_locale(system: LocaleTag, packs: &[LanguagePackDescriptor]) -> LocaleTag {
    if system.language() != "zh" {
        return LocaleTag::en();
    }
    packs
        .iter()
        .filter(|pack| pack.enabled && pack.locale.as_str() == "zh-CN")
        .map(|pack| pack.locale.clone())
        .next()
        .or_else(|| {
            packs
                .iter()
                .filter(|pack| pack.enabled && pack.locale.language() == "zh")
                .map(|pack| pack.locale.clone())
                .next()
        })
        .unwrap_or_else(LocaleTag::en)
}

fn load_base_bundles(
    base_dir: &Path,
    diagnostics: &mut Vec<I18nDiagnostic>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut bundles = BTreeMap::new();
    let entries = match std::fs::read_dir(base_dir) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                diagnostics.push(I18nDiagnostic {
                    path: Some(base_dir.to_path_buf()),
                    message: format!("读取基础语言资源失败: {error}"),
                });
            }
            return bundles;
        }
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "properties") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let messages = parse_properties(&decode_properties(&bytes));
                bundles.insert(format!("messages.{stem}"), messages);
            }
            Err(error) => diagnostics.push(I18nDiagnostic {
                path: Some(path),
                message: format!("读取基础 bundle 失败: {error}"),
            }),
        }
    }
    bundles
}

fn load_localized_bundles(
    root: &Path,
    locale: &LocaleTag,
    base_bundles: &BTreeMap<String, BTreeMap<String, String>>,
    diagnostics: &mut Vec<I18nDiagnostic>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut localized = BTreeMap::new();
    if locale.as_str() == "en" {
        return localized;
    }
    let language = locale.language();
    let region = locale.region().unwrap_or("");
    let locale_name = locale.as_str();
    for bundle in base_bundles.keys() {
        let stem = bundle.strip_prefix("messages.").unwrap_or(bundle);
        let mut merged = BTreeMap::new();
        let candidates = language_level_candidates(root, stem, language);
        for candidate in candidates {
            merge_properties_file(&candidate, &mut merged, diagnostics);
        }
        if !region.is_empty() {
            for candidate in [
                root.join("messages")
                    .join(format!("{stem}_{language}_{region}.properties")),
                root.join("localization")
                    .join(language)
                    .join(region)
                    .join("messages")
                    .join(format!("{stem}.properties")),
            ] {
                merge_properties_file(&candidate, &mut merged, diagnostics);
            }
        }
        for candidate in keyide_overlay_candidates(root, stem, locale_name, language) {
            merge_properties_file(&candidate, &mut merged, diagnostics);
        }
        if !merged.is_empty() {
            localized.insert(bundle.clone(), merged);
        }
    }
    // 语言包由调用方 merge；这里返回 bundled 区域/语言层，保证顺序低于官方语言包。
    localized
}

fn language_level_candidates(root: &Path, stem: &str, language: &str) -> Vec<PathBuf> {
    vec![
        root.join("messages")
            .join(format!("{stem}_{language}.properties")),
        root.join("localization")
            .join(language)
            .join("messages")
            .join(format!("{stem}.properties")),
    ]
}

fn keyide_overlay_candidates(
    root: &Path,
    stem: &str,
    locale_name: &str,
    language: &str,
) -> Vec<PathBuf> {
    let suffix = locale_name.replace('-', "_");
    vec![
        root.join("keyide")
            .join(locale_name)
            .join(format!("{stem}_{suffix}.properties")),
        root.join("keyide")
            .join(locale_name)
            .join(format!("{stem}.properties")),
        root.join("keyide")
            .join(language)
            .join(format!("{stem}_{suffix}.properties")),
    ]
}

fn merge_properties_file(
    path: &Path,
    merged: &mut BTreeMap<String, String>,
    diagnostics: &mut Vec<I18nDiagnostic>,
) {
    if !path.is_file() {
        return;
    }
    match std::fs::read(path) {
        Ok(bytes) => {
            merged.extend(parse_properties(&decode_properties(&bytes)));
        }
        Err(error) => diagnostics.push(I18nDiagnostic {
            path: Some(path.to_path_buf()),
            message: format!("读取本地化资源失败: {error}"),
        }),
    }
}

/// 解析运行时语言资源根：环境变量优先；安装版仅查找安装根的 `resources/i18n`。
/// 开发版先查找可执行文件旁的 `resources/i18n`，再回退到开发树的 `platform/i18n`。
pub fn bundled_i18n_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("KEYIDE_I18N_DIR") {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return Some(path);
        }
    }
    default_bundled_i18n_root(std::env::current_exe().ok().as_deref())
}

fn default_bundled_i18n_root(exe: Option<&Path>) -> Option<PathBuf> {
    if let Some(exe) = exe
        && let Some(dir) = exe.parent()
    {
        if let Some(install) = crate::paths::install_root_for_exe(exe) {
            let candidate = install.join("resources").join("i18n");
            return candidate.is_dir().then_some(candidate);
        }
        let candidate = dir.join("resources").join("i18n");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("i18n");
    dev.is_dir().then_some(dev)
}

fn bundled_language_pack_root(bundled_root: &Path) -> PathBuf {
    if bundled_root.file_name().is_some_and(|name| name == "i18n")
        && let Some(resources) = bundled_root.parent()
        && resources
            .file_name()
            .is_some_and(|name| name == "resources")
        && let Some(install) = resources.parent()
        && crate::paths::install_root_for_exe(&install.join("bin").join("KeyIDE.exe")).is_some()
    {
        install.join("plugins")
    } else {
        bundled_root.join("plugins")
    }
}

/// 生成 i18n 校验报告：基础 bundle、官方语言包和 overlay。
pub fn validate_platform_resources(bundled_root: &Path) -> Vec<I18nDiagnostic> {
    let mut diagnostics = Vec::new();
    let discovery = discover_language_packs(&bundled_language_pack_root(bundled_root), None, &[]);
    diagnostics.extend(discovery.errors.into_iter().map(|error| I18nDiagnostic {
        path: Some(error.path),
        message: error.message,
    }));
    let base_bundles = load_base_bundles(
        &bundled_root.join("base").join("messages"),
        &mut diagnostics,
    );
    let mut official_keys = BTreeMap::<String, BTreeSet<String>>::new();
    for pack in &discovery.packs {
        for (bundle, base) in &base_bundles {
            if bundle == "messages.KeyideBundle" {
                continue;
            }
            let Some(translated) = read_pack_bundle(pack, &pack.locale, bundle) else {
                diagnostics.push(I18nDiagnostic {
                    path: Some(pack.source.path().to_path_buf()),
                    message: format!("{} 缺少基础 bundle: {bundle}", pack.id),
                });
                continue;
            };
            if bundle != "messages.KeyideBundle" {
                official_keys
                    .entry(bundle.clone())
                    .or_default()
                    .extend(translated.keys().cloned());
            }
            let missing = base
                .keys()
                .filter(|key| !translated.contains_key(*key))
                .count();
            if missing > 0 {
                diagnostics.push(I18nDiagnostic {
                    path: Some(pack.source.path().to_path_buf()),
                    message: format!(
                        "{} 缺少 {} 条 {} 基础 key（回退英文）",
                        pack.id, missing, bundle
                    ),
                });
            }
            for key in translated.keys() {
                if key.starts_with("keyide.") || bundle == "messages.KeyideBundle" {
                    diagnostics.push(I18nDiagnostic {
                        path: Some(pack.source.path().to_path_buf()),
                        message: format!("官方语言包不应包含 KeyIDE 独有 key: {bundle}:{key}"),
                    });
                }
            }
        }
    }
    let overlay_root = bundled_root.join("keyide");
    if overlay_root.is_dir() {
        let all_official: BTreeSet<String> = official_keys.values().flatten().cloned().collect();
        collect_overlay_checks(
            bundled_root,
            &overlay_root,
            &base_bundles,
            &all_official,
            &mut diagnostics,
        );
    }
    diagnostics
}

fn collect_overlay_checks(
    bundled_root: &Path,
    root: &Path,
    base_bundles: &BTreeMap<String, BTreeMap<String, String>>,
    official_keys: &BTreeSet<String>,
    diagnostics: &mut Vec<I18nDiagnostic>,
) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect_overlay_checks(
                bundled_root,
                &path,
                base_bundles,
                official_keys,
                diagnostics,
            );
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "properties") {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let messages = parse_properties(&decode_properties(&bytes));
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let bundle_stem = stem
            .split_once('_')
            .map(|(bundle, _)| bundle)
            .unwrap_or(stem);
        let bundle = format!("messages.{bundle_stem}");
        let base = base_bundles.get(&bundle);
        if let Some(base) = base {
            if base.len() != messages.len() || base.keys().any(|key| !messages.contains_key(key)) {
                diagnostics.push(I18nDiagnostic {
                    path: Some(path.clone()),
                    message: format!("overlay 与英文基础 bundle 的 key 不对称: {bundle}"),
                });
            }
            for (key, english) in base {
                if let Some(translated) = messages.get(key)
                    && placeholders(english) != placeholders(translated)
                {
                    diagnostics.push(I18nDiagnostic {
                        path: Some(path.clone()),
                        message: format!("overlay 参数标记不一致: {bundle}:{key}"),
                    });
                }
            }
        }
        for key in messages.keys() {
            if key.is_empty() {
                diagnostics.push(I18nDiagnostic {
                    path: Some(path.clone()),
                    message: "overlay 包含空 key".to_string(),
                });
            }
            if official_keys.contains(key) {
                diagnostics.push(I18nDiagnostic {
                    path: Some(path.clone()),
                    message: format!("overlay 与官方 key 重叠: {key}"),
                });
            }
        }
        let _ = bundled_root;
    }
}

fn placeholders(text: &str) -> BTreeSet<String> {
    let mut result = BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            break;
        };
        result.insert(format!("{{{}}}", &after[..end]));
        rest = &after[end + 1..];
    }
    result
}

pub(crate) fn install_application_services(application: &Application) {
    application.services().register(I18nService::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "keyide-i18n-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn locale_tags_normalize_idea_aliases() {
        assert_eq!(LocaleTag::parse("en-US").as_str(), "en");
        assert_eq!(LocaleTag::parse("EN_us").as_str(), "en");
        assert_eq!(LocaleTag::parse("zh_CN").as_str(), "zh-CN");
        assert_eq!(LocaleTag::parse("zh-Hans").as_str(), "zh-CN");
        assert_eq!(LocaleTag::parse("zh-Hant").as_str(), "zh-TW");
        assert_eq!(LocaleTag::parse("ja-JP").as_str(), "ja-JP");
    }

    #[test]
    fn bootstrap_loads_base_and_official_pack_and_falls_back_english() {
        let root = temp_root("bootstrap");
        let i18n_root = root.join("i18n");
        let config = root.join("config");
        write(
            &i18n_root.join("base/messages/IdeBundle.properties"),
            "hello=Hello\nonly.english=Only English\n",
        );
        write(
            &i18n_root.join("base/messages/KeyideBundle.properties"),
            "keyide.unique=Unique\n",
        );
        write(
            &i18n_root.join("keyide/zh-CN/KeyideBundle_zh_CN.properties"),
            "keyide.unique=独有\n",
        );
        let pack_dir = i18n_root.join("plugins/localization-zh");
        write(
            &pack_dir.join("META-INF/plugin.xml"),
            r#"<idea-plugin><id>com.intellij.zh</id><name>Chinese</name><version>1.0</version><extensions defaultExtensionNs="com.intellij"><languageBundle locale="zh-CN" displayName="Chinese (Simplified) 简体中文" /></extensions></idea-plugin>"#,
        );
        write(
            &pack_dir.join("messages/IdeBundle.properties"),
            "hello=你好\n",
        );
        let service = I18nService::new();
        let report = service.bootstrap(&config, &i18n_root, &[], None, Some("zh-CN"));
        assert!(report.first_run);
        assert_eq!(report.active_locale.as_str(), "zh-CN");
        assert_eq!(service.locale(), "zh-CN");
        assert_eq!(
            service
                .text_in_bundle(Some("messages.IdeBundle"), "hello")
                .as_deref(),
            Some("你好")
        );
        assert_eq!(
            service
                .text_in_bundle(Some("messages.IdeBundle"), "only.english")
                .as_deref(),
            Some("Only English")
        );
        assert_eq!(service.text_or_key("keyide.unique"), "独有");
        assert_eq!(service.locales(), vec!["en", "zh-CN"]);
        assert_eq!(
            service.display_name("zh-CN").as_deref(),
            Some("Chinese (Simplified) 简体中文")
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn marked_install_uses_external_language_packs_and_does_not_fall_back_to_dev_resources() {
        let root = temp_root("installed");
        let exe = root.join("bin/KeyIDE.exe");
        write(&exe.with_file_name("keyide.install"), "");
        write(
            &root.join("bin/resources/i18n/base/messages/IdeBundle.properties"),
            "hello=wrong layout\n",
        );
        assert!(default_bundled_i18n_root(Some(&exe)).is_none());

        let i18n_root = root.join("resources/i18n");
        write(
            &i18n_root.join("base/messages/IdeBundle.properties"),
            "hello=Hello\n",
        );
        let pack_dir = root.join("plugins/localization-zh");
        write(
            &pack_dir.join("META-INF/plugin.xml"),
            r#"<idea-plugin><id>com.intellij.zh</id><version>1.0</version><extensions><languageBundle locale="zh-CN" displayName="简体中文" /></extensions></idea-plugin>"#,
        );
        write(
            &pack_dir.join("messages/IdeBundle.properties"),
            "hello=你好\n",
        );
        let bundled_root = default_bundled_i18n_root(Some(&exe)).unwrap();
        assert_eq!(bundled_root, i18n_root);
        let service = I18nService::new();
        service.bootstrap(&root.join("data"), &bundled_root, &[], None, Some("zh-CN"));
        assert_eq!(service.locale(), "zh-CN");
        assert_eq!(
            service
                .text_in_bundle(Some("messages.IdeBundle"), "hello")
                .as_deref(),
            Some("你好")
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn first_run_detects_system_language_once_and_non_chinese_starts_english() {
        let root = temp_root("system");
        let i18n_root = root.join("i18n");
        write(
            &i18n_root.join("base/messages/IdeBundle.properties"),
            "hello=Hello\n",
        );
        let pack_dir = i18n_root.join("plugins/localization-zh");
        write(
            &pack_dir.join("META-INF/plugin.xml"),
            r#"<idea-plugin><id>com.intellij.zh</id><version>1.0</version><extensions><languageBundle locale="zh-CN" displayName="简体中文" /></extensions></idea-plugin>"#,
        );
        let service = I18nService::new();
        let config_ja = root.join("config-ja");
        service.bootstrap(&config_ja, &i18n_root, &[], None, Some("ja-JP"));
        assert_eq!(service.locale(), "en");
        let config_zh = root.join("config-zh");
        service.bootstrap(&config_zh, &i18n_root, &[], None, Some("zh-TW"));
        assert_eq!(service.locale(), "zh-CN");
        // 已有配置后不再被系统语言覆盖
        service.bootstrap(&config_zh, &i18n_root, &[], None, Some("en-US"));
        assert_eq!(service.locale(), "zh-CN");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn selecting_locale_requires_restart_and_disabled_pack_falls_back_english() {
        let root = temp_root("restart");
        let i18n_root = root.join("i18n");
        let config = root.join("config");
        write(
            &i18n_root.join("base/messages/IdeBundle.properties"),
            "hello=Hello\n",
        );
        let pack_dir = i18n_root.join("plugins/localization-zh");
        write(
            &pack_dir.join("META-INF/plugin.xml"),
            r#"<idea-plugin><id>com.intellij.zh</id><version>1.0</version><extensions><languageBundle locale="zh-CN" displayName="简体中文" /></extensions></idea-plugin>"#,
        );
        write(
            &pack_dir.join("messages/IdeBundle.properties"),
            "hello=你好\n",
        );
        let service = I18nService::new();
        service.bootstrap(&config, &i18n_root, &[], None, Some("en-US"));
        let selection = service.select_locale("zh-CN").unwrap();
        assert!(selection.restart_required);
        assert_eq!(service.locale(), "en");
        assert_eq!(service.selected_locale(), "zh-CN");
        assert!(service.restart_required());
        // 新进程按 selectedLocale 启动
        let restarted = I18nService::new();
        restarted.bootstrap(&config, &i18n_root, &[], None, Some("en-US"));
        assert_eq!(restarted.locale(), "zh-CN");
        assert!(!restarted.restart_required());
        // 禁用语言包后启动回退英文
        let disabled = I18nService::new();
        disabled.bootstrap(
            &config,
            &i18n_root,
            &["com.intellij.zh".to_string()],
            None,
            Some("zh-CN"),
        );
        assert_eq!(disabled.locale(), "en");
        assert_eq!(disabled.locales(), vec!["en"]);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn missing_keys_fall_back_to_english_and_are_diagnosable() {
        let root = temp_root("missing");
        let i18n_root = root.join("i18n");
        let config = root.join("config");
        write(
            &i18n_root.join("base/messages/IdeBundle.properties"),
            "hello=Hello\n",
        );
        let service = I18nService::new();
        service.bootstrap(&config, &i18n_root, &[], None, Some("en"));
        assert_eq!(
            service.text_in_bundle(Some("messages.IdeBundle"), "missing"),
            None
        );
        assert!(
            service
                .missing_keys()
                .iter()
                .any(|key| key == "messages.IdeBundle:missing")
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn bundled_platform_resources_pass_the_structural_gate() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("i18n");
        let discovery = discover_language_packs(&root.join("plugins"), None, &[]);
        assert!(discovery.errors.is_empty(), "{:?}", discovery.errors);
        assert!(
            discovery.packs.iter().any(|pack| {
                pack.id == "com.intellij.zh"
                    && pack.locale.as_str() == OFFICIAL_CHINESE_LOCALE
                    && pack.bundled
                    && pack.enabled
            }),
            "应发现内置官方中文语言包: {:?}",
            discovery.packs
        );
        let diagnostics = validate_platform_resources(&root);
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|diagnostic| {
                !(diagnostic.message.contains("缺少") && diagnostic.message.contains("回退英文"))
            })
            .collect();
        assert!(errors.is_empty(), "平台语言资源校验失败: {errors:?}");
    }
}
