//! 编辑器模型适配（UIF-4）：`Editor`/`EditorEx`/`EditorFactory` + 光标/选区/折叠/标记/Inlay/
//! 软换行/滚动/缩进模型 + 事件/动作/高亮器适配。
//!
//! 底层文本渲染仍由 gpui-kit 编辑器承担；这里只提供 IntelliJ 语义模型与事件/动作接口。

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use keyide_platform::ui::editor::{EditorColorsSchemeDescriptor, EditorKind};

pub use crate::design::editor_colors::{
    EditorColorsManager, EditorColorsScheme, TextAttributes, TextAttributesKey,
};

/// 编辑器设置（对应 `EditorSettings` 的语义子集）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorSettings {
    pub viewer: bool,
    pub insert_mode: bool,
    pub column_mode: bool,
    pub one_line: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            viewer: false,
            insert_mode: true,
            column_mode: false,
            one_line: false,
        }
    }
}

/// 光标模型（对应 `CaretModel`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaretModel {
    carets: Vec<usize>,
    primary: usize,
}

impl CaretModel {
    pub fn new() -> Self {
        Self {
            carets: vec![0],
            primary: 0,
        }
    }

    pub fn offset(&self) -> usize {
        self.carets.get(self.primary).copied().unwrap_or(0)
    }

    pub fn set_offset(&mut self, offset: usize) {
        if self.carets.is_empty() {
            self.carets.push(offset);
            self.primary = 0;
        } else {
            self.carets[self.primary] = offset;
        }
    }

    pub fn add_caret(&mut self, offset: usize) {
        self.carets.push(offset);
    }

    pub fn carets(&self) -> &[usize] {
        &self.carets
    }

    pub fn caret_count(&self) -> usize {
        self.carets.len()
    }

    pub fn remove_caret(&mut self, index: usize) -> bool {
        if index == self.primary || index >= self.carets.len() || self.carets.len() <= 1 {
            return false;
        }
        self.carets.remove(index);
        if index < self.primary {
            self.primary -= 1;
        }
        true
    }
}

/// 选区模型（对应 `SelectionModel`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionModel {
    ranges: Vec<(usize, usize)>,
}

impl SelectionModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_range(&mut self, start: usize, end: usize) {
        self.ranges = vec![(start.min(end), start.max(end))];
    }

    pub fn clear(&mut self) {
        self.ranges.clear();
    }

    pub fn ranges(&self) -> &[(usize, usize)] {
        &self.ranges
    }

    pub fn selected_text(&self, text: &str) -> String {
        self.ranges
            .iter()
            .filter_map(|&(start, end)| text.get(start..end))
            .collect()
    }

    pub fn has_selection(&self) -> bool {
        self.ranges.iter().any(|(start, end)| end > start)
    }
}

/// 折叠模型（对应 `FoldingModel`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoldingModel {
    folded: BTreeSet<usize>,
}

impl FoldingModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toggle(&mut self, line: usize) {
        if !self.folded.remove(&line) {
            self.folded.insert(line);
        }
    }

    pub fn is_folded(&self, line: usize) -> bool {
        self.folded.contains(&line)
    }

    pub fn folded_lines(&self) -> Vec<usize> {
        self.folded.iter().copied().collect()
    }

    pub fn expand_all(&mut self) {
        self.folded.clear();
    }
}

/// 标记模型（对应 `MarkupModel` 的范围高亮/错误条）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeHighlight {
    pub start: usize,
    pub end: usize,
    pub key: String,
}

/// 标记模型（对应 `MarkupModel`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkupModel {
    highlights: Vec<RangeHighlight>,
}

impl MarkupModel {
    pub fn add_highlight(&mut self, start: usize, end: usize, key: impl Into<String>) {
        self.highlights.push(RangeHighlight {
            start: start.min(end),
            end: start.max(end),
            key: key.into(),
        });
    }

    pub fn highlights(&self) -> &[RangeHighlight] {
        &self.highlights
    }

    pub fn clear(&mut self) {
        self.highlights.clear();
    }
}

/// Inlay 模型（对应 `InlayModel` 的轻量描述）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inlay {
    pub offset: usize,
    pub text: String,
}

/// Inlay 模型（对应 `InlayModel`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InlayModel {
    inlays: Vec<Inlay>,
}

impl InlayModel {
    pub fn add(&mut self, offset: usize, text: impl Into<String>) {
        self.inlays.push(Inlay {
            offset,
            text: text.into(),
        });
    }

    pub fn inlays(&self) -> &[Inlay] {
        &self.inlays
    }

    pub fn clear(&mut self) {
        self.inlays.clear();
    }
}

/// 软换行模型（对应 `SoftWrapModel`）。
#[derive(Clone, Debug, PartialEq)]
pub struct SoftWrapModel {
    pub enabled: bool,
    pub width: f32,
}

impl Default for SoftWrapModel {
    fn default() -> Self {
        Self {
            enabled: true,
            width: 0.0,
        }
    }
}

/// 滚动模型（对应 `ScrollingModel`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScrollingModel {
    pub offset_x: f32,
    pub offset_y: f32,
}

impl ScrollingModel {
    pub fn scroll_to(&mut self, x: f32, y: f32) {
        self.offset_x = x.max(0.0);
        self.offset_y = y.max(0.0);
    }
}

/// 缩进模型（对应 `IndentsModel`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndentsModel {
    pub indent_size: usize,
    pub tab_size: usize,
    pub use_tabs: bool,
}

impl Default for IndentsModel {
    fn default() -> Self {
        Self {
            indent_size: 4,
            tab_size: 4,
            use_tabs: false,
        }
    }
}

/// 编辑器事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorEvent {
    CaretMoved(usize),
    SelectionChanged,
    DocumentChanged,
    FoldingChanged,
    MarkupChanged,
}

type EditorListener = Rc<dyn Fn(&EditorEvent)>;

/// 编辑器事件广播（对应 `EditorEventMulticaster`）。
#[derive(Clone, Default)]
pub struct EditorEventMulticaster {
    listeners: Rc<RefCell<Vec<(u64, EditorListener)>>>,
    next_id: Rc<RefCell<u64>>,
}

impl EditorEventMulticaster {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, listener: impl Fn(&EditorEvent) + 'static) -> u64 {
        let mut next = self.next_id.borrow_mut();
        let id = *next;
        *next += 1;
        drop(next);
        self.listeners.borrow_mut().push((id, Rc::new(listener)));
        id
    }

    pub fn unsubscribe(&self, id: u64) -> bool {
        let mut listeners = self.listeners.borrow_mut();
        let before = listeners.len();
        listeners.retain(|(listener_id, _)| *listener_id != id);
        listeners.len() != before
    }

    pub fn fire(&self, event: &EditorEvent) {
        let listeners: Vec<EditorListener> = self
            .listeners
            .borrow()
            .iter()
            .map(|(_, listener)| Rc::clone(listener))
            .collect();
        for listener in listeners {
            listener(event);
        }
    }
}

/// 编辑器工厂监听器（对应 `EditorFactoryListener`）。
pub trait EditorFactoryListener {
    fn editor_created(&self, _editor: &Editor) {}
    fn editor_released(&self, _editor: &Editor) {}
}

/// 编辑器动作处理器（对应 `EditorActionHandler`）。
pub trait EditorActionHandler {
    fn execute(&self, editor: &mut Editor) -> bool;
}

/// 键入动作（对应 `TypedAction`）：在光标处插入字符并移动光标。
pub struct TypedAction {
    pub text: String,
}

impl TypedAction {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

impl EditorActionHandler for TypedAction {
    fn execute(&self, editor: &mut Editor) -> bool {
        if editor.settings.viewer {
            return false;
        }
        let offset = editor.caret.offset().min(editor.text.len());
        editor.text.insert_str(offset, &self.text);
        let next = offset + self.text.len();
        editor.caret.set_offset(next);
        editor.events.fire(&EditorEvent::DocumentChanged);
        editor.events.fire(&EditorEvent::CaretMoved(next));
        true
    }
}

/// 编辑器高亮器（对应 `EditorHighlighter` 的最小适配）。
pub trait EditorHighlighter {
    fn highlight(&self, text: &str, scheme: &EditorColorsScheme) -> Vec<RangeHighlight>;
}

/// 简单高亮器：按 token key 做前缀/词匹配（真实语法高亮由语言层/产品提供）。
pub struct SimpleHighlighter {
    pub token: String,
}

impl EditorHighlighter for SimpleHighlighter {
    fn highlight(&self, text: &str, _scheme: &EditorColorsScheme) -> Vec<RangeHighlight> {
        let mut highlights = Vec::new();
        if self.token.is_empty() {
            return highlights;
        }
        let mut offset = 0;
        while let Some(found) = text[offset..].find(&self.token) {
            let start = offset + found;
            let end = start + self.token.len();
            highlights.push(RangeHighlight {
                start,
                end,
                key: self.token.clone(),
            });
            offset = end;
        }
        highlights
    }
}

/// 编辑器模型（对应 `Editor`/`EditorEx` 的语义状态；文本渲染仍由 gpui-kit 负责）。
pub struct Editor {
    pub id: String,
    pub path: PathBuf,
    pub kind: EditorKind,
    pub text: String,
    pub settings: EditorSettings,
    pub caret: CaretModel,
    pub selection: SelectionModel,
    pub folding: FoldingModel,
    pub markup: MarkupModel,
    pub inlay: InlayModel,
    pub soft_wrap: SoftWrapModel,
    pub scrolling: ScrollingModel,
    pub indents: IndentsModel,
    pub events: EditorEventMulticaster,
}

impl Editor {
    pub fn new(
        id: impl Into<String>,
        path: impl Into<PathBuf>,
        kind: EditorKind,
        text: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            kind,
            text: text.into(),
            settings: EditorSettings::default(),
            caret: CaretModel::new(),
            selection: SelectionModel::new(),
            folding: FoldingModel::new(),
            markup: MarkupModel::default(),
            inlay: InlayModel::default(),
            soft_wrap: SoftWrapModel::default(),
            scrolling: ScrollingModel::default(),
            indents: IndentsModel::default(),
            events: EditorEventMulticaster::new(),
        }
    }

    pub fn set_caret(&mut self, offset: usize) {
        self.caret.set_offset(offset);
        self.events.fire(&EditorEvent::CaretMoved(offset));
    }

    pub fn set_selection(&mut self, start: usize, end: usize) {
        self.selection.set_range(start, end);
        self.events.fire(&EditorEvent::SelectionChanged);
    }

    pub fn toggle_fold(&mut self, line: usize) {
        self.folding.toggle(line);
        self.events.fire(&EditorEvent::FoldingChanged);
    }

    pub fn add_highlight(&mut self, start: usize, end: usize, key: impl Into<String>) {
        self.markup.add_highlight(start, end, key);
        self.events.fire(&EditorEvent::MarkupChanged);
    }

    pub fn apply_handler(&mut self, handler: &dyn EditorActionHandler) -> bool {
        handler.execute(self)
    }
}

/// 编辑器扩展包装（对应 `EditorEx`：编辑器 + 高亮器）。
pub struct EditorEx {
    pub editor: Editor,
    pub highlighter: Rc<dyn EditorHighlighter>,
}

impl EditorEx {
    pub fn new(editor: Editor, highlighter: Rc<dyn EditorHighlighter>) -> Self {
        Self {
            editor,
            highlighter,
        }
    }

    pub fn highlights(&self, scheme: &EditorColorsScheme) -> Vec<RangeHighlight> {
        self.highlighter.highlight(&self.editor.text, scheme)
    }
}

/// 编辑器工厂（对应 `EditorFactory`）。
pub trait EditorFactory {
    fn create_editor(
        &self,
        id: impl Into<String>,
        path: impl Into<PathBuf>,
        kind: EditorKind,
        text: impl Into<String>,
    ) -> EditorEx;
}

/// 默认编辑器工厂：默认高亮器按关键字 token 做简单匹配。
#[derive(Clone, Default)]
pub struct DefaultEditorFactory {
    token: String,
}

impl DefaultEditorFactory {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
        }
    }
}

impl EditorFactory for DefaultEditorFactory {
    fn create_editor(
        &self,
        id: impl Into<String>,
        path: impl Into<PathBuf>,
        kind: EditorKind,
        text: impl Into<String>,
    ) -> EditorEx {
        EditorEx::new(
            Editor::new(id, path, kind, text),
            Rc::new(SimpleHighlighter {
                token: self.token.clone(),
            }),
        )
    }
}

/// 配色方案元数据校验辅助（UIF-2 的 `EditorColorsScheme` 与平台描述符衔接）。
pub fn scheme_matches_descriptor(
    scheme: &EditorColorsScheme,
    descriptor: &EditorColorsSchemeDescriptor,
) -> bool {
    descriptor.attributes.iter().all(|attribute| {
        let key = TextAttributesKey::new(attribute.key.clone());
        scheme.attribute(&key).is_some()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::UiColor;

    #[test]
    fn caret_selection_folding_markup_inlay_and_scroll_models() {
        let mut editor = Editor::new("e1", "src/a.rs", EditorKind::Text, "hello world");
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let subscription = editor
            .events
            .subscribe(move |event| log.borrow_mut().push(event.clone()));
        editor.set_caret(5);
        editor.set_selection(0, 5);
        assert_eq!(editor.selection.selected_text(&editor.text), "hello");
        assert!(editor.selection.has_selection());
        editor.toggle_fold(3);
        assert!(editor.folding.is_folded(3));
        editor.folding.expand_all();
        assert!(!editor.folding.is_folded(3));
        editor.add_highlight(0, 5, "keyword");
        assert_eq!(editor.markup.highlights().len(), 1);
        editor.markup.clear();
        editor.inlay.add(5, " hint");
        assert_eq!(editor.inlay.inlays().len(), 1);
        editor.soft_wrap.width = 80.0;
        editor.scrolling.scroll_to(-1.0, 12.0);
        assert_eq!(editor.scrolling.offset_x, 0.0);
        assert_eq!(editor.scrolling.offset_y, 12.0);
        assert_eq!(editor.indents.indent_size, 4);
        assert!(editor.events.unsubscribe(subscription));
        assert!(!events.borrow().is_empty());
        editor.caret.add_caret(9);
        assert_eq!(editor.caret.caret_count(), 2);
        assert!(editor.caret.remove_caret(1));
    }

    #[test]
    fn typed_action_inserts_at_caret_and_viewer_rejects() {
        let mut editor = Editor::new("e1", "src/a.rs", EditorKind::Text, "ac");
        editor.set_caret(1);
        assert!(editor.apply_handler(&TypedAction::new("b")));
        assert_eq!(editor.text, "abc");
        assert_eq!(editor.caret.offset(), 2);
        editor.settings.viewer = true;
        assert!(!editor.apply_handler(&TypedAction::new("x")));
        assert_eq!(editor.text, "abc");
    }

    #[test]
    fn editor_factory_highlights_and_scheme_descriptor_validation() {
        let factory = DefaultEditorFactory::new("let");
        let editor_ex = factory.create_editor("e1", "src/a.rs", EditorKind::Text, "let x; let y;");
        let scheme = EditorColorsScheme::new("dark", "Dark").with_attribute(
            TextAttributesKey::new("keyword"),
            TextAttributes::new().with_foreground(UiColor::transparent()),
        );
        assert_eq!(editor_ex.highlights(&scheme).len(), 2);
        let descriptor =
            keyide_platform::ui::editor::EditorColorsSchemeDescriptor::new("dark", "Dark")
                .with_attribute(keyide_platform::ui::editor::TextAttributesKeyMetadata::new(
                    "keyword",
                    "关键字",
                ));
        assert!(scheme_matches_descriptor(&scheme, &descriptor));
        let mut manager = EditorColorsManager::new();
        assert!(manager.add_scheme(scheme));
        assert!(
            manager
                .attribute(&TextAttributesKey::new("keyword"))
                .is_some()
        );
    }
}
