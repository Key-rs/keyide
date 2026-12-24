//! 编辑区框架（UIF-4）：`FileEditorManagerImpl` / `FileEditor` / `TextEditor` /
//! `FileEditorProvider` / `EditorNotificationProvider` / 标签分屏模型 / 编辑器模型适配。

pub mod highlighter;
pub mod manager;
pub mod models;
pub mod popups;
pub(crate) mod preferences;
pub mod session;
pub mod tabs;
pub mod visible;

pub use keyide_platform::ui::editor::{
    EditorAreaState, EditorKind, EditorTabState, EditorWindowState, FileEditorState,
    OpenFileDescriptor,
};
pub use manager::{
    EditorNotification, EditorNotificationContext, EditorNotificationProvider, FileEditor,
    FileEditorEvent, FileEditorManager, FileEditorManagerImpl, FileEditorManagerListener,
    FileEditorProvider, FileEditorSubscription, SimpleTextEditor, SimpleTextEditorProvider,
    TextEditor,
};
pub use models::{
    CaretModel, DefaultEditorFactory, Editor, EditorActionHandler, EditorColorsManager,
    EditorColorsScheme, EditorEvent, EditorEventMulticaster, EditorEx, EditorFactory,
    EditorFactoryListener, EditorHighlighter, EditorSettings, FoldingModel, IndentsModel, Inlay,
    InlayModel, MarkupModel, RangeHighlight, ScrollingModel, SelectionModel, SimpleHighlighter,
    SoftWrapModel, TextAttributes, TextAttributesKey, TypedAction, scheme_matches_descriptor,
};
pub use tabs::{EditorTabbedContainer, EditorTabs, EditorWindow, EditorsSplitters};
pub use visible::{
    DiffEditorView, DiffViewMode, EditorBannerStack, EditorPopupItem, EditorPopupKind,
    EditorPopupModel, FindReplaceBar, GutterMark, GutterMarkKind, GutterMarkModel, RenameBubble,
    TabStripLayout, render_tab_strip, tab_strip_layout,
};
