//! 编辑区框架契约（UIF-4）：`FileEditorProviderDescriptor`、`EditorNotificationProviderDescriptor`、
//! `EditorAreaState`/`EditorTabState`/`FileEditorState`/`OpenFileDescriptor` 与配色元数据。
//!
//! 对应 IntelliJ `fileEditorProvider`/`editorNotificationProvider`/`FileEditorState`/
//! `EditorWindow`/`EditorColorsScheme`；平台不含 gpui-kit/gpui 类型。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 编辑器种类（文本/Diff/自定义）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorKind {
    #[default]
    Text,
    Diff,
    Custom(String),
}

impl EditorKind {
    pub fn as_key(&self) -> &str {
        match self {
            Self::Text => "text",
            Self::Diff => "diff",
            Self::Custom(key) => key.as_str(),
        }
    }
}

/// 文件编辑器提供者声明（`plugin.xml <fileEditorProvider>` 等价）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEditorProviderDescriptor {
    pub id: String,
    /// 接受的文件模式（例如扩展名/glob；由宿主匹配）。
    pub file_patterns: Vec<String>,
    pub kind: EditorKind,
    pub priority: i32,
    pub factory_key: String,
}

impl FileEditorProviderDescriptor {
    pub fn new(id: impl Into<String>, factory_key: impl Into<String>, kind: EditorKind) -> Self {
        Self {
            id: id.into(),
            file_patterns: Vec::new(),
            kind,
            priority: 0,
            factory_key: factory_key.into(),
        }
    }

    pub fn with_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.file_patterns.push(pattern.into());
        self
    }

    pub fn with_priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    pub fn accepts(&self, path: &std::path::Path) -> bool {
        if self.file_patterns.is_empty() {
            return true;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        self.file_patterns.iter().any(|pattern| {
            if let Some(suffix) = pattern.strip_prefix("*.") {
                name.ends_with(&format!(".{suffix}"))
            } else if let Some(suffix) = pattern.strip_prefix('.') {
                name.ends_with(&format!(".{suffix}"))
            } else {
                name == pattern || name.ends_with(pattern)
            }
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("文件编辑器 provider id 不能为空".to_string());
        }
        if self.factory_key.trim().is_empty() {
            return Err(format!("文件编辑器 provider {} 缺少 factory_key", self.id));
        }
        Ok(())
    }
}

/// 编辑器通知提供者声明（`plugin.xml <editorNotificationProvider>` 等价）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorNotificationProviderDescriptor {
    pub id: String,
    pub factory_key: String,
    pub condition: Option<String>,
    pub order: i32,
}

impl EditorNotificationProviderDescriptor {
    pub fn new(id: impl Into<String>, factory_key: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            factory_key: factory_key.into(),
            condition: None,
            order: 0,
        }
    }

    pub fn with_condition(mut self, condition: impl Into<String>) -> Self {
        self.condition = Some(condition.into());
        self
    }

    pub fn with_order(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("编辑器通知 provider id 不能为空".to_string());
        }
        if self.factory_key.trim().is_empty() {
            return Err(format!("编辑器通知 provider {} 缺少 factory_key", self.id));
        }
        Ok(())
    }
}

/// 标签状态（可序列化 DTO；窗口会话/工程状态持久化）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorTabState {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub modified: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub preview: bool,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub closable: bool,
}

impl EditorTabState {
    pub fn new(id: impl Into<String>, path: impl Into<PathBuf>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            title: title.into(),
            icon: None,
            modified: false,
            pinned: false,
            preview: false,
            active: false,
            closable: true,
        }
    }

    pub fn modified(mut self, modified: bool) -> Self {
        self.modified = modified;
        self
    }

    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    pub fn preview(mut self, preview: bool) -> Self {
        self.preview = preview;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

/// 单个文件编辑器的状态（`FileEditorState`；`data` 为不透明状态串，由 provider 解释）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEditorState {
    pub tab_id: String,
    pub kind: EditorKind,
    pub data: String,
}

impl FileEditorState {
    pub fn new(tab_id: impl Into<String>, kind: EditorKind, data: impl Into<String>) -> Self {
        Self {
            tab_id: tab_id.into(),
            kind,
            data: data.into(),
        }
    }

    pub fn empty(tab_id: impl Into<String>, kind: EditorKind) -> Self {
        Self::new(tab_id, kind, String::new())
    }
}

/// 编辑区窗口/分屏状态（`EditorWindow` 的持久化形状）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorWindowState {
    pub id: String,
    pub tabs: Vec<String>,
    pub active_tab: Option<String>,
}

impl EditorWindowState {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            tabs: Vec::new(),
            active_tab: None,
        }
    }
}

/// 编辑区整体状态（标签/分屏/导航历史；可序列化）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorAreaState {
    pub version: u32,
    pub windows: Vec<EditorWindowState>,
    pub tabs: Vec<EditorTabState>,
    #[serde(default)]
    pub active_window: Option<String>,
    #[serde(default)]
    pub navigation_history: Vec<PathBuf>,
    #[serde(default)]
    pub navigation_index: usize,
}

impl Default for EditorAreaState {
    fn default() -> Self {
        Self {
            version: 1,
            windows: vec![EditorWindowState::new("main")],
            tabs: Vec::new(),
            active_window: Some("main".to_string()),
            navigation_history: Vec::new(),
            navigation_index: 0,
        }
    }
}

impl EditorAreaState {
    pub fn active_tab(&self) -> Option<&EditorTabState> {
        self.tabs.iter().find(|tab| tab.active)
    }

    pub fn tab(&self, id: &str) -> Option<&EditorTabState> {
        self.tabs.iter().find(|tab| tab.id == id)
    }
}

/// 打开文件描述符（打开并定位）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenFileDescriptor {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub focus: bool,
    pub preview: bool,
    pub provider_id: Option<String>,
}

impl OpenFileDescriptor {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            line: None,
            column: None,
            focus: true,
            preview: false,
            provider_id: None,
        }
    }

    pub fn at_line(mut self, line: u32, column: Option<u32>) -> Self {
        self.line = Some(line);
        self.column = column;
        self
    }

    pub fn preview(mut self, preview: bool) -> Self {
        self.preview = preview;
        self
    }

    pub fn focus(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }

    pub fn with_provider(mut self, provider_id: impl Into<String>) -> Self {
        self.provider_id = Some(provider_id.into());
        self
    }
}

/// 文本属性 key 元数据（编辑器配色独立于 UI 主题）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextAttributesKeyMetadata {
    pub key: String,
    pub description: String,
}

impl TextAttributesKeyMetadata {
    pub fn new(key: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            description: description.into(),
        }
    }
}

/// 编辑器配色方案描述符（元数据；值由产品/语言包提供）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorColorsSchemeDescriptor {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub attributes: Vec<TextAttributesKeyMetadata>,
}

impl EditorColorsSchemeDescriptor {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            parent: None,
            attributes: Vec::new(),
        }
    }

    pub fn with_parent(mut self, parent: impl Into<String>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    pub fn with_attribute(mut self, attribute: TextAttributesKeyMetadata) -> Self {
        self.attributes.push(attribute);
        self
    }
}

/// 文件编辑器提供者扩展点（应用级）。
pub const FILE_EDITOR_PROVIDER_EP: ExtensionPoint<FileEditorProviderDescriptor> =
    ExtensionPoint::new("keyide.fileEditorProvider", ExtensionArea::Application);

/// 编辑器通知提供者扩展点（应用级）。
pub const EDITOR_NOTIFICATION_PROVIDER_EP: ExtensionPoint<EditorNotificationProviderDescriptor> =
    ExtensionPoint::new(
        "keyide.editorNotificationProvider",
        ExtensionArea::Application,
    );

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&FILE_EDITOR_PROVIDER_EP)?;
    application
        .extensions()
        .declare(&EDITOR_NOTIFICATION_PROVIDER_EP)
}

pub fn contribute_file_editor_provider(
    host: &mut PluginHost<'_>,
    provider: FileEditorProviderDescriptor,
) {
    let order = provider.priority;
    host.register_extension(&FILE_EDITOR_PROVIDER_EP, order, provider);
}

pub fn contribute_editor_notification_provider(
    host: &mut PluginHost<'_>,
    provider: EditorNotificationProviderDescriptor,
) {
    let order = provider.order;
    host.register_extension(&EDITOR_NOTIFICATION_PROVIDER_EP, order, provider);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    struct EditorPlugin;
    impl Plugin for EditorPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("editor-plugin", "Editor Plugin", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_file_editor_provider(
                host,
                FileEditorProviderDescriptor::new("diff-viewer", "diff.factory", EditorKind::Diff)
                    .with_pattern("*.diff")
                    .with_priority(10),
            );
            contribute_editor_notification_provider(
                host,
                EditorNotificationProviderDescriptor::new("missing-config", "notify.missing")
                    .with_condition("file.isConfig")
                    .with_order(2),
            );
        }
    }

    #[test]
    fn editor_provider_eps_flow_through_extension_points_and_validate() {
        let app = Application::new(
            std::env::temp_dir().join(format!("keyide-platform-ui-editor-{}", std::process::id())),
        );
        declare_extensions(&app).expect("声明编辑区 EP");
        let report = app.load_plugins(&[&EditorPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let providers = app.extensions().items(&FILE_EDITOR_PROVIDER_EP);
        assert_eq!(providers.len(), 1);
        let provider = &providers[0].value;
        assert_eq!(provider.id, "diff-viewer");
        assert_eq!(provider.kind, EditorKind::Diff);
        assert!(provider.accepts(std::path::Path::new("patch.diff")));
        assert!(!provider.accepts(std::path::Path::new("main.txt")));
        assert!(provider.validate().is_ok());
        assert!(
            FileEditorProviderDescriptor::new("", "k", EditorKind::Text)
                .validate()
                .is_err()
        );
        assert!(
            FileEditorProviderDescriptor::new("x", " ", EditorKind::Text)
                .validate()
                .is_err()
        );
        let notifications = app.extensions().items(&EDITOR_NOTIFICATION_PROVIDER_EP);
        assert_eq!(notifications.len(), 1);
        assert_eq!(notifications[0].value.id, "missing-config");
        assert_eq!(
            notifications[0].value.condition.as_deref(),
            Some("file.isConfig")
        );
        assert_eq!(notifications[0].value.order, 2);
    }

    #[test]
    fn editor_state_dtos_round_trip_and_open_descriptor_locates() {
        let state = EditorAreaState {
            version: 2,
            windows: vec![EditorWindowState {
                id: "main".into(),
                tabs: vec!["tab-1".into()],
                active_tab: Some("tab-1".into()),
            }],
            tabs: vec![
                EditorTabState::new("tab-1", "src/main.rs", "main.rs")
                    .modified(true)
                    .active(true),
            ],
            active_window: Some("main".to_string()),
            navigation_history: vec![PathBuf::from("src/main.rs")],
            navigation_index: 0,
        };
        let json = serde_json::to_string(&state).expect("序列化");
        let decoded: EditorAreaState = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(decoded, state);
        assert_eq!(
            decoded.active_tab().map(|tab| tab.id.as_str()),
            Some("tab-1")
        );
        let descriptor = OpenFileDescriptor::new("src/lib.rs")
            .at_line(12, Some(3))
            .preview(true)
            .focus(false)
            .with_provider("text");
        assert_eq!(descriptor.line, Some(12));
        assert_eq!(descriptor.column, Some(3));
        assert!(descriptor.preview);
        assert!(!descriptor.focus);
        assert_eq!(descriptor.provider_id.as_deref(), Some("text"));
        let file_state = FileEditorState::new("tab-1", EditorKind::Text, "caret=4");
        let json = serde_json::to_string(&file_state).expect("序列化文件状态");
        let decoded: FileEditorState = serde_json::from_str(&json).expect("反序列化文件状态");
        assert_eq!(decoded, file_state);
        let scheme = EditorColorsSchemeDescriptor::new("dark", "Dark")
            .with_parent("base")
            .with_attribute(TextAttributesKeyMetadata::new("keyword", "关键字"));
        assert_eq!(scheme.attributes.len(), 1);
    }
}
