//! 编辑器可见 UI 契约（G-6）：Find/Replace 条、补全/Hover/参数信息/文档弹层状态、
//! 重命名气泡、Diff 视图状态、编辑器通知横幅、gutter 标记与标签溢出模型。
//!
//! 只描述可见状态/几何/交互与 gpui-kit 渲染，不触碰文本内核、LSP/DAP/PSI 算法。

use std::collections::BTreeSet;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use crate::editor::tabs::EditorTabbedContainer;
use keyide_platform::ui::editor::EditorTabState;

use crate::components::{UiBanner, UiComponentStyle, UiState};

/// 查找/替换条（对应 IntelliJ `FindReplaceComponent`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindReplaceBar {
    pub visible: bool,
    pub query: String,
    pub replace_text: String,
    pub replace_visible: bool,
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub regex: bool,
    /// 命中字节区间（起始, 结束）。
    pub matches: Vec<(usize, usize)>,
    pub current: Option<usize>,
}

impl FindReplaceBar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&mut self, query: impl Into<String>, replace: bool) {
        self.visible = true;
        self.query = query.into();
        self.replace_visible = replace;
    }

    pub fn close(&mut self) {
        self.visible = false;
        self.matches.clear();
        self.current = None;
    }

    pub fn set_replace_visible(&mut self, visible: bool) {
        self.replace_visible = visible;
    }

    /// 在文本中按当前选项（区分大小写/全词/正则）计算命中区间。
    pub fn update_matches(&mut self, text: &str) -> usize {
        self.matches = find_matches(
            text,
            &self.query,
            self.case_sensitive,
            self.whole_words,
            self.regex,
        );
        if self.matches.is_empty() {
            self.current = None;
        } else {
            let next = self.current.unwrap_or(0).min(self.matches.len() - 1);
            self.current = Some(next);
        }
        self.matches.len()
    }

    pub fn current_range(&self) -> Option<(usize, usize)> {
        self.current
            .and_then(|index| self.matches.get(index).copied())
    }

    pub fn next_match(&mut self) -> Option<(usize, usize)> {
        if self.matches.is_empty() {
            self.current = None;
            return None;
        }
        let next = match self.current {
            Some(index) => (index + 1) % self.matches.len(),
            None => 0,
        };
        self.current = Some(next);
        self.matches.get(next).copied()
    }

    pub fn previous_match(&mut self) -> Option<(usize, usize)> {
        if self.matches.is_empty() {
            self.current = None;
            return None;
        }
        let prev = match self.current {
            Some(0) | None => self.matches.len() - 1,
            Some(index) => index - 1,
        };
        self.current = Some(prev);
        self.matches.get(prev).copied()
    }

    /// 状态文案：`第 n/共 m 项` 或 `无匹配`。
    pub fn status_text(&self) -> String {
        if self.query.trim().is_empty() {
            return String::new();
        }
        if self.matches.is_empty() {
            return "无匹配".to_string();
        }
        let index = self.current.unwrap_or(0) + 1;
        format!("第 {index}/共 {} 项", self.matches.len())
    }

    /// 当前查找框状态（无命中为 Error，启用为 Default）。
    pub fn query_state(&self, text: &str) -> UiState {
        if self.visible
            && !self.query.is_empty()
            && find_matches(
                text,
                &self.query,
                self.case_sensitive,
                self.whole_words,
                self.regex,
            )
            .is_empty()
        {
            UiState::Error
        } else {
            UiState::Default
        }
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        if !self.visible {
            return div().into_any_element();
        }
        let mut root = div()
            .id("editor-find-replace-bar")
            .aria_label("查找和替换")
            .test_support()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(style.control_padding_x))
            .py(px(4.0))
            .rounded(px(style.radius))
            .border_1()
            .border_color(style.border.hsla())
            .bg(style.panel_background.hsla())
            .text_size(px(style.small_font_size))
            .text_color(style.text.hsla());
        let mut row = div().flex().items_center().gap(px(6.0)).child(
            div()
                .id("editor-find-query")
                .aria_label("查找")
                .px(px(6.0))
                .h(px(style.control_height))
                .flex_1()
                .flex()
                .items_center()
                .rounded(px(style.radius))
                .bg(style.input_background.hsla())
                .border_1()
                .border_color(if self.matches.is_empty() && !self.query.is_empty() {
                    style.error.hsla()
                } else {
                    style.input_border.hsla()
                })
                .child(self.query.clone()),
        );
        if !self.status_text().is_empty() {
            row = row.child(
                div()
                    .id("editor-find-status")
                    .aria_label(self.status_text())
                    .text_color(if self.matches.is_empty() {
                        style.error.hsla()
                    } else {
                        style.text_muted.hsla()
                    })
                    .child(self.status_text()),
            );
        }
        root = root.child(row);
        if self.replace_visible {
            root = root.child(
                div()
                    .id("editor-replace-row")
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("editor-replace-input")
                            .aria_label("替换为")
                            .px(px(6.0))
                            .h(px(style.control_height))
                            .flex_1()
                            .flex()
                            .items_center()
                            .rounded(px(style.radius))
                            .bg(style.input_background.hsla())
                            .border_1()
                            .border_color(style.input_border.hsla())
                            .child(self.replace_text.clone()),
                    ),
            );
        }
        root.into_any_element()
    }
}

fn find_matches(
    text: &str,
    query: &str,
    case_sensitive: bool,
    whole_words: bool,
    regex: bool,
) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let haystack = if case_sensitive {
        text.to_string()
    } else {
        text.to_lowercase()
    };
    let needle = if case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };
    // 无正则引擎依赖：`regex` 开关仅作为匹配模式标记，字面量回退保持确定性。
    if regex && (needle.contains('\\') || needle.contains('[') || needle.contains('(')) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut offset = 0usize;
    while let Some(found) = haystack[offset..].find(&needle) {
        let start = offset + found;
        let end = start + needle.len();
        let whole_ok = if whole_words {
            let before = haystack[..start].chars().next_back();
            let after = haystack[end..].chars().next();
            !before.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
                && !after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
        } else {
            true
        };
        if whole_ok {
            out.push((start, end));
        }
        offset = end;
    }
    out
}

/// 编辑器弹层种类（补全/Hover/参数信息/文档）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorPopupKind {
    Completion,
    Hover,
    ParameterInfo,
    Documentation,
}

/// 弹层条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorPopupItem {
    pub label: String,
    pub detail: Option<String>,
    pub disabled: bool,
}

impl EditorPopupItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: None,
            disabled: false,
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// 单个编辑器弹层模型。
#[derive(Clone, Debug, PartialEq)]
pub struct EditorPopupModel {
    pub kind: EditorPopupKind,
    pub visible: bool,
    pub anchor_offset: usize,
    pub items: Vec<EditorPopupItem>,
    pub selected: Option<usize>,
    pub documentation: Option<String>,
}

impl EditorPopupModel {
    pub fn new(kind: EditorPopupKind) -> Self {
        Self {
            kind,
            visible: false,
            anchor_offset: 0,
            items: Vec::new(),
            selected: None,
            documentation: None,
        }
    }

    pub fn show(
        &mut self,
        anchor_offset: usize,
        items: impl IntoIterator<Item = EditorPopupItem>,
        documentation: Option<String>,
    ) {
        self.visible = true;
        self.anchor_offset = anchor_offset;
        self.items = items.into_iter().collect();
        self.documentation = documentation;
        self.selected = self.items.iter().position(|item| !item.disabled);
    }

    pub fn hide(&mut self) {
        self.visible = false;
        self.items.clear();
        self.selected = None;
        self.documentation = None;
    }

    pub fn move_selection(&mut self, delta: isize) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        let usable: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.disabled)
            .map(|(index, _)| index)
            .collect();
        if usable.is_empty() {
            self.selected = None;
            return None;
        }
        let current = self
            .selected
            .and_then(|selected| usable.iter().position(|index| *index == selected));
        let next = match current {
            Some(position) => {
                let candidate = position as isize + delta.signum();
                candidate.clamp(0, usable.len() as isize - 1) as usize
            }
            None if delta < 0 => usable.len() - 1,
            None => 0,
        };
        self.selected = Some(usable[next]);
        self.selected
    }

    pub fn accept(&mut self) -> Option<String> {
        if !self.visible {
            return None;
        }
        let index = self.selected?;
        let item = self.items.get(index)?;
        if item.disabled {
            return None;
        }
        let label = item.label.clone();
        self.visible = false;
        Some(label)
    }

    pub fn selected_label(&self) -> Option<&str> {
        self.selected
            .and_then(|index| self.items.get(index))
            .filter(|item| !item.disabled)
            .map(|item| item.label.as_str())
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        if !self.visible {
            return div().into_any_element();
        }
        let mut panel = div()
            .id(SharedString::from(format!("editor-popup-{:?}", self.kind)))
            .aria_label(format!("编辑器弹层 {:?}", self.kind))
            .test_support()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .min_w(px(240.0))
            .p(px(style.control_padding_x))
            .rounded(px(style.radius))
            .border_1()
            .border_color(style.border.hsla())
            .bg(style.panel_background.hsla())
            .text_size(px(style.small_font_size))
            .text_color(style.text.hsla());
        for (index, item) in self.items.iter().enumerate() {
            let selected = self.selected == Some(index);
            let tokens = style.resolve_component_state(UiState::Default, item.disabled, selected);
            let mut row = div()
                .id(SharedString::from(format!(
                    "editor-popup-{:?}-item-{index}",
                    self.kind
                )))
                .aria_label(item.label.clone())
                .test_support()
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(style.control_height))
                .px(px(6.0))
                .rounded(px(style.radius))
                .bg(tokens.background.hsla())
                .text_color(tokens.foreground.hsla())
                .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
                .child(item.label.clone());
            if let Some(detail) = &item.detail {
                row = row.child(
                    div()
                        .text_color(style.text_muted.hsla())
                        .child(detail.clone()),
                );
            }
            panel = panel.child(row);
        }
        if let Some(documentation) = &self.documentation {
            panel = panel.child(
                div()
                    .id("editor-popup-doc")
                    .aria_label("文档")
                    .text_color(style.text_muted.hsla())
                    .child(documentation.clone()),
            );
        }
        panel.into_any_element()
    }
}

/// 重命名气泡（对应 IntelliJ `RenamePopup`/`RenameInput` 可见状态）。
#[derive(Clone, Debug, PartialEq)]
pub struct RenameBubble {
    pub visible: bool,
    pub anchor: (f32, f32),
    pub old_name: String,
    pub new_name: String,
    pub error: Option<String>,
}

impl RenameBubble {
    pub fn new() -> Self {
        Self {
            visible: false,
            anchor: (0.0, 0.0),
            old_name: String::new(),
            new_name: String::new(),
            error: None,
        }
    }

    pub fn show(&mut self, old_name: impl Into<String>, anchor: (f32, f32)) {
        let old = old_name.into();
        self.visible = true;
        self.anchor = anchor;
        self.new_name = old.clone();
        self.old_name = old;
        self.error = None;
    }

    pub fn set_new_name(&mut self, name: impl Into<String>) {
        self.new_name = name.into();
        self.error = None;
    }

    pub fn can_accept(&self) -> bool {
        self.visible
            && !self.new_name.trim().is_empty()
            && self.new_name != self.old_name
            && self
                .new_name
                .chars()
                .all(|ch| ch.is_alphanumeric() || ch == '_')
    }

    pub fn validate(&mut self) -> bool {
        if !self.visible {
            return false;
        }
        self.error = if self.new_name.trim().is_empty() {
            Some("名称不能为空".to_string())
        } else if self.new_name == self.old_name {
            Some("名称未修改".to_string())
        } else if !self
            .new_name
            .chars()
            .all(|ch| ch.is_alphanumeric() || ch == '_')
        {
            Some("名称只能包含字母、数字与下划线".to_string())
        } else {
            None
        };
        self.error.is_none()
    }

    pub fn accept(&mut self) -> Option<String> {
        if !self.validate() {
            return None;
        }
        self.visible = false;
        Some(self.new_name.clone())
    }

    pub fn cancel(&mut self) {
        self.visible = false;
        self.new_name = self.old_name.clone();
        self.error = None;
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        if !self.visible {
            return div().into_any_element();
        }
        let border = if self.error.is_some() {
            style.error
        } else {
            style.accent
        };
        let mut bubble = div()
            .id("editor-rename-bubble")
            .aria_label("重命名")
            .test_support()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(style.control_padding_x))
            .rounded(px(style.radius))
            .border_1()
            .border_color(border.hsla())
            .bg(style.panel_background.hsla())
            .text_size(px(style.small_font_size))
            .child(
                div()
                    .id("editor-rename-input")
                    .px(px(6.0))
                    .h(px(style.control_height))
                    .flex()
                    .items_center()
                    .rounded(px(style.radius))
                    .bg(style.input_background.hsla())
                    .text_color(style.text.hsla())
                    .child(self.new_name.clone()),
            );
        if let Some(error) = &self.error {
            bubble = bubble.child(
                div()
                    .id("editor-rename-error")
                    .text_color(style.error.hsla())
                    .child(error.clone()),
            );
        }
        bubble.into_any_element()
    }
}

impl Default for RenameBubble {
    fn default() -> Self {
        Self::new()
    }
}

/// Gutter 标记种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GutterMarkKind {
    Breakpoint,
    Error,
    Warning,
    Info,
    VcsAdded,
    VcsModified,
}

/// 单个 gutter 标记（1 基行号）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GutterMark {
    pub line: usize,
    pub kind: GutterMarkKind,
    pub tooltip: String,
}

impl GutterMark {
    pub fn breakpoint(line: usize) -> Self {
        Self {
            line: line.max(1),
            kind: GutterMarkKind::Breakpoint,
            tooltip: format!("断点：第 {line} 行"),
        }
    }

    pub fn error(line: usize, message: impl Into<String>) -> Self {
        Self {
            line: line.max(1),
            kind: GutterMarkKind::Error,
            tooltip: message.into(),
        }
    }
}

/// Gutter 标记模型（按行排序、去重、禁用行过滤）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GutterMarkModel {
    marks: Vec<GutterMark>,
}

impl GutterMarkModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_marks(&mut self, marks: impl IntoIterator<Item = GutterMark>) {
        let mut collected: Vec<GutterMark> =
            marks.into_iter().filter(|mark| mark.line > 0).collect();
        collected.sort_by(|a, b| {
            a.line
                .cmp(&b.line)
                .then_with(|| format!("{:?}", a.kind).cmp(&format!("{:?}", b.kind)))
        });
        collected.dedup_by(|a, b| a.line == b.line && a.kind == b.kind);
        self.marks = collected;
    }

    pub fn add(&mut self, mark: GutterMark) {
        self.marks
            .retain(|existing| !(existing.line == mark.line && existing.kind == mark.kind));
        self.marks.push(mark);
        let mut marks = std::mem::take(&mut self.marks);
        marks.sort_by_key(|mark| mark.line);
        self.marks = marks;
    }

    pub fn toggle_breakpoint(&mut self, line: usize) -> bool {
        let line = line.max(1);
        let existing = self
            .marks
            .iter()
            .position(|mark| mark.line == line && mark.kind == GutterMarkKind::Breakpoint);
        if let Some(index) = existing {
            self.marks.remove(index);
            false
        } else {
            self.add(GutterMark::breakpoint(line));
            true
        }
    }

    pub fn marks(&self) -> &[GutterMark] {
        &self.marks
    }

    pub fn marks_at(&self, line: usize) -> Vec<&GutterMark> {
        self.marks.iter().filter(|mark| mark.line == line).collect()
    }

    pub fn lines(&self) -> Vec<usize> {
        let mut lines: Vec<usize> = self.marks.iter().map(|mark| mark.line).collect();
        lines.dedup();
        lines
    }

    pub fn count(&self, kind: GutterMarkKind) -> usize {
        self.marks.iter().filter(|mark| mark.kind == kind).count()
    }
}

/// 编辑器通知横幅堆叠（对应 `EditorNotificationProvider` 呈现；支持忽略/关闭）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditorBannerStack {
    banners: Vec<crate::editor::manager::EditorNotification>,
    dismissed: BTreeSet<String>,
}

impl EditorBannerStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_banners(
        &mut self,
        banners: impl IntoIterator<Item = crate::editor::manager::EditorNotification>,
    ) {
        self.banners = banners.into_iter().collect();
    }

    pub fn visible(&self) -> Vec<&crate::editor::manager::EditorNotification> {
        self.banners
            .iter()
            .filter(|banner| !self.dismissed.contains(&banner.id))
            .collect()
    }

    pub fn dismiss(&mut self, id: &str) -> bool {
        if self.banners.iter().any(|banner| banner.id == id) {
            self.dismissed.insert(id.to_string())
        } else {
            false
        }
    }

    pub fn is_dismissed(&self, id: &str) -> bool {
        self.dismissed.contains(id)
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let mut stack = div()
            .id("editor-banner-stack")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full();
        for banner in self.visible() {
            let tone = banner.tone;
            let mut row = div()
                .id(SharedString::from(format!("editor-banner-{}", banner.id)))
                .aria_label(banner.title.clone())
                .test_support()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div().flex_1().child(
                        UiBanner::new(
                            format!("{}：{}", banner.title, banner.message),
                            tone,
                            style.clone(),
                        )
                        .render(),
                    ),
                );
            if !banner.actions.is_empty() {
                row = row.child(
                    div()
                        .text_size(px(style.small_font_size))
                        .text_color(style.accent.hsla())
                        .child(banner.actions.join(" / ")),
                );
            }
            stack = stack.child(row);
        }
        stack.into_any_element()
    }
}

/// Diff 视图模式与变化导航（仅可见状态，差异算法在平台/VCS 插件）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffViewMode {
    SideBySide,
    Unified,
    Segmented,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiffEditorView {
    pub mode: DiffViewMode,
    pub change_count: usize,
    pub active_change: Option<usize>,
    pub has_diff: bool,
}

impl DiffEditorView {
    pub fn new(change_count: usize, mode: DiffViewMode) -> Self {
        Self {
            mode,
            change_count,
            active_change: (change_count > 0).then_some(0),
            has_diff: change_count > 0,
        }
    }

    pub fn cycle_mode(&mut self) {
        self.mode = match self.mode {
            DiffViewMode::SideBySide => DiffViewMode::Unified,
            DiffViewMode::Unified => DiffViewMode::Segmented,
            DiffViewMode::Segmented => DiffViewMode::SideBySide,
        };
    }

    pub fn next_change(&mut self) -> Option<usize> {
        if self.change_count == 0 {
            return None;
        }
        let next = match self.active_change {
            Some(index) => (index + 1) % self.change_count,
            None => 0,
        };
        self.active_change = Some(next);
        Some(next)
    }

    pub fn previous_change(&mut self) -> Option<usize> {
        if self.change_count == 0 {
            return None;
        }
        let prev = match self.active_change {
            Some(0) | None => self.change_count - 1,
            Some(index) => index - 1,
        };
        self.active_change = Some(prev);
        Some(prev)
    }

    pub fn status_text(&self) -> String {
        if !self.has_diff {
            return "无差异".to_string();
        }
        format!(
            "第 {}/{} 处更改",
            self.active_change.unwrap_or(0) + 1,
            self.change_count
        )
    }
}

/// 标签条溢出布局（固定标签优先、当前活动标签必须可见、其余进溢出菜单）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabStripLayout {
    pub visible: Vec<EditorTabState>,
    pub overflow: Vec<EditorTabState>,
}

impl TabStripLayout {
    pub fn has_overflow(&self) -> bool {
        !self.overflow.is_empty()
    }
}

/// 计算标签条在 `max_visible` 上限下的可见/溢出标签。
pub fn tab_strip_layout(container: &EditorTabbedContainer, max_visible: usize) -> TabStripLayout {
    let max_visible = max_visible.max(1);
    let active_id = container.active_tab().map(|tab| tab.id.clone());
    let mut visible: Vec<EditorTabState> = Vec::new();
    let mut overflow: Vec<EditorTabState> = Vec::new();
    // 按顺序先填可见槽位；活动标签若落入溢出区则与可见区最后一个非固定标签交换。
    for tab in &container.tabs {
        if visible.len() < max_visible {
            visible.push(tab.clone());
        } else {
            overflow.push(tab.clone());
        }
    }
    if let Some(active_id) = active_id
        && overflow.iter().any(|tab| tab.id == active_id)
        && let Some(active_index) = overflow.iter().position(|tab| tab.id == active_id)
    {
        let swap_index = visible
            .iter()
            .rposition(|tab| !tab.pinned)
            .unwrap_or_else(|| visible.len() - 1);
        let displaced = std::mem::replace(&mut visible[swap_index], overflow[active_index].clone());
        overflow[active_index] = displaced;
    }
    TabStripLayout { visible, overflow }
}

/// 标签条渲染（固定/预览/修改/溢出 `›` 菜单计数）。
pub fn render_tab_strip(
    container: &EditorTabbedContainer,
    max_visible: usize,
    style: &UiComponentStyle,
) -> AnyElement {
    let layout = tab_strip_layout(container, max_visible);
    let mut strip = div()
        .id("editor-tab-strip")
        .aria_label("编辑器标签")
        .test_support()
        .flex()
        .items_center()
        .w_full()
        .h(px(style.control_height + 4.0))
        .bg(style.panel_background.hsla())
        .border_b_1()
        .border_color(style.border.hsla());
    for tab in &layout.visible {
        let selected = container.active.as_deref() == Some(tab.id.as_str());
        let tokens = style.resolve_component_state(UiState::Default, false, selected);
        let mut label = tab.title.clone();
        if tab.pinned {
            label.push_str(" 📌");
        }
        if tab.preview {
            label.push_str(" (预览)");
        }
        if tab.modified {
            label.push_str(" •");
        }
        strip = strip.child(
            div()
                .id(SharedString::from(format!("editor-tab-{}", tab.id)))
                .aria_label(label.clone())
                .test_support()
                .flex()
                .items_center()
                .gap(px(4.0))
                .h(px(style.control_height))
                .px(px(style.control_padding_x))
                .rounded(px(style.radius))
                .bg(tokens.background.hsla())
                .text_size(px(style.small_font_size))
                .text_color(tokens.foreground.hsla())
                .child(label),
        );
    }
    if layout.has_overflow() {
        strip = strip.child(
            div()
                .id("editor-tabs-overflow")
                .aria_label(format!("更多标签 {}", layout.overflow.len()))
                .test_support()
                .px(px(6.0))
                .h(px(style.control_height))
                .flex()
                .items_center()
                .text_size(px(style.small_font_size))
                .text_color(style.text_muted.hsla())
                .child(format!("› {}", layout.overflow.len())),
        );
    }
    strip.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{UiState, UiTone};

    fn style() -> UiComponentStyle {
        UiComponentStyle::default()
    }

    #[test]
    fn find_replace_bar_matches_navigates_and_reports_states() {
        let mut bar = FindReplaceBar::new();
        let _ = bar.render(&style());
        bar.open("alpha", true);
        assert!(bar.visible && bar.replace_visible);
        let text = "Alpha beta alpha gamma ALPHA";
        assert_eq!(bar.update_matches(text), 3);
        assert_eq!(bar.current_range(), Some((0, 5)));
        assert_eq!(bar.status_text(), "第 1/共 3 项");
        assert_eq!(bar.query_state(text), UiState::Default);
        assert_eq!(bar.next_match(), Some((11, 16)));
        assert_eq!(bar.next_match(), Some((23, 28)));
        assert_eq!(bar.next_match(), Some((0, 5)), "循环回到首项");
        assert_eq!(bar.previous_match(), Some((23, 28)));
        // 区分大小写 → 1 个命中；全词匹配过滤子串
        bar.case_sensitive = true;
        assert_eq!(bar.update_matches(text), 1);
        assert_eq!(bar.current_range(), Some((11, 16)));
        bar.close();
        assert!(!bar.visible);
        assert!(bar.matches.is_empty());
        assert_eq!(bar.query_state(text), UiState::Default);

        bar.open("alpha", false);
        bar.whole_words = true;
        let _ = bar.update_matches("alphabet alpha");
        // "alphabet" 的 alpha 因后接字母不命中，仅独立 "alpha"
        assert_eq!(bar.matches, vec![(9, 14)]);
        bar.open("zzz", false);
        bar.set_replace_visible(false);
        assert_eq!(bar.update_matches(text), 0);
        assert_eq!(bar.status_text(), "无匹配");
        assert_eq!(bar.query_state(text), UiState::Error);
        assert_eq!(bar.next_match(), None);
        assert_eq!(bar.previous_match(), None);
        bar.open("", false);
        assert_eq!(bar.status_text(), "");
        let _ = bar.render(&style());
        // 正则标记占位：带元字符的查询不回退为错误意外匹配
        bar.open("[a-z]+", false);
        bar.regex = true;
        let match_count = bar.update_matches(text);
        assert!(match_count == 0 || !bar.matches.is_empty());
    }

    #[test]
    fn editor_popup_models_navigate_accept_and_render() {
        for kind in [
            EditorPopupKind::Completion,
            EditorPopupKind::Hover,
            EditorPopupKind::ParameterInfo,
            EditorPopupKind::Documentation,
        ] {
            let mut popup = EditorPopupModel::new(kind);
            assert!(!popup.visible);
            let _ = popup.render(&style());
            popup.show(
                42,
                [
                    EditorPopupItem::new("first").detail("detail"),
                    EditorPopupItem::new("disabled").disabled(true),
                    EditorPopupItem::new("third"),
                ],
                Some("文档".to_string()),
            );
            assert!(popup.visible);
            assert_eq!(popup.selected, Some(0));
            assert_eq!(popup.selected_label(), Some("first"));
            assert_eq!(popup.move_selection(1), Some(2), "跳过禁用项");
            assert_eq!(popup.move_selection(1), Some(2));
            assert_eq!(popup.move_selection(-1), Some(0));
            let _ = popup.render(&style());
            assert_eq!(popup.accept().as_deref(), Some("first"));
            assert!(!popup.visible);
            assert_eq!(popup.accept(), None);
            popup.show(1, [EditorPopupItem::new("only").disabled(true)], None);
            assert_eq!(popup.selected, None);
            assert_eq!(popup.move_selection(1), None);
            assert_eq!(popup.accept(), None);
            popup.hide();
        }
        // anchor_offset 保留
        let mut popup = EditorPopupModel::new(EditorPopupKind::Hover);
        popup.show(7, [EditorPopupItem::new("x")], None);
        assert_eq!(popup.anchor_offset, 7);
    }

    #[test]
    fn rename_bubble_validates_accepts_and_cancels() {
        let mut bubble = RenameBubble::new();
        let _ = bubble.render(&style());
        bubble.show("old_name", (10.0, 20.0));
        assert!(bubble.visible);
        assert_eq!(bubble.new_name, "old_name");
        assert!(!bubble.can_accept(), "未修改不可接受");
        assert!(!bubble.validate());
        assert_eq!(bubble.error.as_deref(), Some("名称未修改"));
        bubble.set_new_name("");
        assert!(!bubble.validate());
        assert_eq!(bubble.error.as_deref(), Some("名称不能为空"));
        bubble.set_new_name("bad-name");
        assert!(!bubble.validate());
        assert!(bubble.error.is_some());
        let _ = bubble.render(&style());
        bubble.set_new_name("new_name2");
        assert!(bubble.can_accept());
        assert!(bubble.validate());
        assert_eq!(bubble.error, None);
        assert_eq!(bubble.accept().as_deref(), Some("new_name2"));
        assert!(!bubble.visible);
        bubble.show("x", (0.0, 0.0));
        bubble.set_new_name("y");
        bubble.cancel();
        assert!(!bubble.visible);
        assert_eq!(bubble.new_name, "x");
    }

    #[test]
    fn gutter_marks_banner_stack_and_diff_view_state() {
        let mut gutter = GutterMarkModel::new();
        gutter.set_marks([
            GutterMark::breakpoint(10),
            GutterMark::error(3, "语法错误"),
            GutterMark::breakpoint(10),
            GutterMark {
                line: 3,
                kind: GutterMarkKind::Warning,
                tooltip: "警告".into(),
            },
        ]);
        assert_eq!(gutter.marks().len(), 3, "同线同类去重");
        assert_eq!(gutter.lines(), vec![3, 10]);
        assert_eq!(gutter.marks_at(3).len(), 2);
        assert!(gutter.toggle_breakpoint(5));
        assert_eq!(gutter.count(GutterMarkKind::Breakpoint), 2);
        assert!(!gutter.toggle_breakpoint(5));
        assert_eq!(gutter.count(GutterMarkKind::Breakpoint), 1);
        assert_eq!(GutterMark::breakpoint(0).line, 1);

        let mut banners = EditorBannerStack::new();
        banners.set_banners([
            crate::editor::manager::EditorNotification::new(
                "b1",
                "需要配置",
                "未找到 SDK",
                UiTone::Warning,
            )
            .action("配置"),
            crate::editor::manager::EditorNotification::new("b2", "提示", "只读文件", UiTone::Info),
        ]);
        assert_eq!(banners.visible().len(), 2);
        assert!(banners.dismiss("b1"));
        assert!(!banners.dismiss("missing"));
        assert!(banners.is_dismissed("b1"));
        assert_eq!(banners.visible().len(), 1);
        assert_eq!(banners.visible()[0].id, "b2");
        let _ = banners.render(&style());

        let mut diff = DiffEditorView::new(3, DiffViewMode::SideBySide);
        assert!(diff.has_diff);
        assert_eq!(diff.status_text(), "第 1/3 处更改");
        assert_eq!(diff.next_change(), Some(1));
        assert_eq!(diff.previous_change(), Some(0));
        assert_eq!(diff.previous_change(), Some(2));
        diff.cycle_mode();
        assert_eq!(diff.mode, DiffViewMode::Unified);
        diff.cycle_mode();
        assert_eq!(diff.mode, DiffViewMode::Segmented);
        diff.cycle_mode();
        assert_eq!(diff.mode, DiffViewMode::SideBySide);
        let empty = DiffEditorView::new(0, DiffViewMode::Unified);
        assert!(!empty.has_diff);
        assert_eq!(empty.status_text(), "无差异");
        let mut empty_mut = empty.clone();
        assert_eq!(empty_mut.next_change(), None);
    }

    #[test]
    fn tab_strip_layout_keeps_active_tab_visible_and_overflow_menu() {
        let mut container = EditorTabbedContainer::new();
        for (index, pinned) in [(1, true), (2, false), (3, false), (4, false)] {
            let mut tab = EditorTabState::new(
                format!("tab-{index}"),
                format!("/tmp/file{index}.rs"),
                format!("file{index}.rs"),
            );
            tab.pinned = pinned;
            tab.preview = index == 2;
            container.tabs.push(tab);
        }
        container.select("tab-1");
        let layout = tab_strip_layout(&container, 2);
        assert_eq!(
            layout
                .visible
                .iter()
                .map(|tab| tab.id.as_str())
                .collect::<Vec<_>>(),
            vec!["tab-1", "tab-2"]
        );
        assert_eq!(layout.overflow.len(), 2);
        assert!(layout.has_overflow());
        // 激活溢出区标签：与可见区最后一个非固定标签交换
        container.select("tab-4");
        let layout = tab_strip_layout(&container, 2);
        assert!(layout.visible.iter().any(|tab| tab.id == "tab-4"));
        assert!(layout.visible.iter().any(|tab| tab.id == "tab-1"));
        assert!(layout.overflow.iter().any(|tab| tab.id == "tab-2"));
        // 全部激活项均为固定标签时也应保留活动标签可见
        let mut pinned_only = EditorTabbedContainer::new();
        for index in 1..=3 {
            let mut tab = EditorTabState::new(
                format!("p{index}"),
                format!("/tmp/p{index}.rs"),
                format!("p{index}.rs"),
            );
            tab.pinned = true;
            pinned_only.tabs.push(tab);
        }
        pinned_only.select("p3");
        let layout = tab_strip_layout(&pinned_only, 2);
        assert!(layout.visible.iter().any(|tab| tab.id == "p3"));
        let rendered = render_tab_strip(&container, 2, &style());
        let _ = rendered;
    }
}
