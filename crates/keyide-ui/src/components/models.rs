//! 组件模型层（G-1）：带选择/多选/禁用/过滤/排序/虚拟滚动的
//! `UiTableModel` / `UiListModel` / `UiTreeModel`，以及统一状态（空态/加载态）。
//!
//! 模型与渲染分离：几何与选择逻辑可直接无头测试，渲染只消费模型快照与
//! [`UiComponentStyle`] 状态令牌。

use std::collections::BTreeSet;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::{UiComponentStyle, UiState, hsla};

/// 表格列定义。
#[derive(Clone, Debug, PartialEq)]
pub struct UiColumn {
    pub id: String,
    pub title: String,
    pub width: f32,
    pub sortable: bool,
    pub numeric: bool,
}

impl UiColumn {
    pub fn new(id: impl Into<String>, title: impl Into<String>, width: f32) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            width: width.max(0.0),
            sortable: true,
            numeric: false,
        }
    }

    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    pub fn numeric(mut self, numeric: bool) -> Self {
        self.numeric = numeric;
        self
    }
}

/// 表格行数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiRow {
    pub id: String,
    pub cells: Vec<String>,
    pub disabled: bool,
}

impl UiRow {
    pub fn new(id: impl Into<String>, cells: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            id: id.into(),
            cells: cells.into_iter().map(Into::into).collect(),
            disabled: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn cell(&self, column: usize) -> &str {
        self.cells.get(column).map(String::as_str).unwrap_or("")
    }
}

/// 虚拟化窗口（按行高把滚动区间折算为可见行区间）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiVirtualWindow {
    pub start: usize,
    pub end: usize,
    pub total: usize,
}

impl UiVirtualWindow {
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn virtual_window(
    total: usize,
    row_height: f32,
    scroll_offset: f32,
    viewport_height: f32,
) -> UiVirtualWindow {
    if total == 0 || row_height <= 0.0 || viewport_height <= 0.0 {
        return UiVirtualWindow {
            start: 0,
            end: 0,
            total,
        };
    }
    let scroll = scroll_offset.max(0.0);
    let start = ((scroll / row_height).floor() as usize).min(total);
    let visible = ((scroll + viewport_height) / row_height).ceil() as usize;
    let end = (start + visible.max(1)).min(total);
    UiVirtualWindow { start, end, total }
}

fn normalized_filter(filter: &str) -> String {
    filter.trim().to_lowercase()
}

/// 可过滤/排序/选择/虚拟化的表格模型。
#[derive(Clone, Debug, PartialEq)]
pub struct UiTableModel {
    pub columns: Vec<UiColumn>,
    pub rows: Vec<UiRow>,
    pub selected: BTreeSet<String>,
    pub filter: String,
    pub sort: Option<(usize, bool)>,
    pub loading: bool,
    pub multi_select: bool,
    pub row_height: f32,
    pub viewport_height: f32,
    pub scroll_offset: f32,
}

impl UiTableModel {
    pub fn new(columns: impl IntoIterator<Item = UiColumn>) -> Self {
        Self {
            columns: columns.into_iter().collect(),
            rows: Vec::new(),
            selected: BTreeSet::new(),
            filter: String::new(),
            sort: None,
            loading: false,
            multi_select: false,
            row_height: 24.0,
            viewport_height: 240.0,
            scroll_offset: 0.0,
        }
    }

    pub fn with_rows(mut self, rows: impl IntoIterator<Item = UiRow>) -> Self {
        self.rows = rows.into_iter().collect();
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn multi_select(mut self, multi_select: bool) -> Self {
        self.multi_select = multi_select;
        self
    }

    pub fn set_filter(&mut self, filter: impl Into<String>) {
        self.filter = filter.into();
        self.prune_selection();
    }

    /// 按列排序；不可排序列或越界列返回 `false` 且不改变排序。
    pub fn toggle_sort(&mut self, column: usize) -> bool {
        let Some(spec) = self.columns.get(column) else {
            return false;
        };
        if !spec.sortable {
            return false;
        }
        let next = match self.sort {
            Some((current, ascending)) if current == column => (column, !ascending),
            _ => (column, true),
        };
        self.sort = Some(next);
        true
    }

    pub fn clear_sort(&mut self) {
        self.sort = None;
    }

    fn row_visible(&self, row: &UiRow, needle: &str) -> bool {
        if needle.is_empty() {
            return true;
        }
        row.cells
            .iter()
            .any(|cell| cell.to_lowercase().contains(needle))
    }

    /// 过滤 + 排序后的可见行（不应用虚拟窗口）。
    pub fn visible_rows(&self) -> Vec<&UiRow> {
        let needle = normalized_filter(&self.filter);
        let mut rows: Vec<&UiRow> = self
            .rows
            .iter()
            .filter(|row| self.row_visible(row, &needle))
            .collect();
        if let Some((column, ascending)) = self.sort {
            let numeric = self.columns.get(column).is_some_and(|spec| spec.numeric);
            rows.sort_by(|a, b| {
                let a_cell = a.cell(column);
                let b_cell = b.cell(column);
                let ordering = if numeric {
                    match (a_cell.trim().parse::<f64>(), b_cell.trim().parse::<f64>()) {
                        (Ok(left), Ok(right)) => left
                            .partial_cmp(&right)
                            .unwrap_or(std::cmp::Ordering::Equal),
                        _ => a_cell.cmp(b_cell),
                    }
                } else {
                    a_cell.to_lowercase().cmp(&b_cell.to_lowercase())
                };
                ordering.then_with(|| a.id.cmp(&b.id))
            });
            if !ascending {
                rows.reverse();
            }
        }
        rows
    }

    pub fn virtual_window(&self) -> UiVirtualWindow {
        let rows = self.visible_rows();
        virtual_window(
            rows.len(),
            self.row_height,
            self.scroll_offset,
            self.viewport_height,
        )
    }

    /// 当前虚拟窗口内的行（可见行切片）。
    pub fn window_rows(&self) -> Vec<&UiRow> {
        let rows = self.visible_rows();
        let window = self.virtual_window();
        rows.into_iter()
            .skip(window.start)
            .take(window.len())
            .collect()
    }

    fn row_by_id(&self, id: &str) -> Option<&UiRow> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// 选择/取消选择一行；禁用行或未知 id 返回 `false`。
    pub fn click_row(&mut self, id: &str) -> bool {
        let Some(row) = self.row_by_id(id) else {
            return false;
        };
        if row.disabled {
            return false;
        }
        if self.multi_select {
            if !self.selected.remove(id) {
                self.selected.insert(id.to_string());
            }
        } else if self.selected.len() == 1 && self.selected.contains(id) {
            self.selected.clear();
        } else {
            self.selected.clear();
            self.selected.insert(id.to_string());
        }
        true
    }

    pub fn select_row(&mut self, id: &str) -> bool {
        let Some(row) = self.row_by_id(id) else {
            return false;
        };
        if row.disabled {
            return false;
        }
        if self.multi_select {
            self.selected.insert(id.to_string());
        } else {
            self.selected.clear();
            self.selected.insert(id.to_string());
        }
        true
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }

    pub fn set_row_disabled(&mut self, id: &str, disabled: bool) -> bool {
        let Some(row) = self.rows.iter_mut().find(|row| row.id == id) else {
            return false;
        };
        row.disabled = disabled;
        if disabled {
            self.selected.remove(id);
        }
        true
    }

    fn prune_selection(&mut self) {
        let needle = normalized_filter(&self.filter);
        let keep: BTreeSet<String> = self
            .rows
            .iter()
            .filter(|row| !row.disabled && self.row_visible(row, &needle))
            .map(|row| row.id.clone())
            .collect();
        self.selected.retain(|id| keep.contains(id));
    }

    pub fn state(&self) -> UiState {
        if self.loading {
            UiState::Loading
        } else if self.visible_rows().is_empty() {
            UiState::Empty
        } else {
            UiState::Default
        }
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let state = self.state();
        let mut table = div()
            .id("ui-table")
            .aria_label("表格")
            .flex()
            .flex_col()
            .w_full()
            .text_size(px(style.small_font_size))
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(style.border))
            .bg(hsla(style.input_background));
        let mut header = div()
            .flex()
            .w_full()
            .bg(hsla(style.panel_background))
            .border_b_1()
            .border_color(hsla(style.border));
        for (index, column) in self.columns.iter().enumerate() {
            let sort_marker = match self.sort {
                Some((column_index, ascending)) if column_index == index => {
                    if ascending {
                        " ▲"
                    } else {
                        " ▼"
                    }
                }
                _ => "",
            };
            header = header.child(
                div()
                    .id(SharedString::from(format!("ui-table-col-{}", column.id)))
                    .aria_label(column.title.clone())
                    .w(px(column.width.max(40.0)))
                    .flex_none()
                    .px(px(style.control_padding_x))
                    .h(px(style.control_height))
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hsla(style.text))
                    .child(format!("{}{}", column.title, sort_marker)),
            );
        }
        table = table.child(header);
        let body = match state {
            UiState::Loading => div()
                .id("ui-table-loading")
                .aria_label("加载中")
                .px(px(style.control_padding_x))
                .py(px(6.0))
                .text_color(hsla(style.text_muted))
                .child("加载中…")
                .into_any_element(),
            UiState::Empty => div()
                .id("ui-table-empty")
                .aria_label("无数据")
                .px(px(style.control_padding_x))
                .py(px(6.0))
                .text_color(hsla(style.text_muted))
                .child("无匹配项")
                .into_any_element(),
            _ => {
                let mut rows = div().flex().flex_col().w_full();
                for row in self.window_rows() {
                    let selected = self.selected.contains(&row.id);
                    let tokens =
                        style.resolve_component_state(UiState::Default, row.disabled, selected);
                    let mut row_element = div()
                        .id(SharedString::from(format!("ui-table-row-{}", row.id)))
                        .aria_label(row.cells.join(" "))
                        .flex()
                        .w_full()
                        .h(px(self.row_height))
                        .items_center()
                        .bg(hsla(tokens.background))
                        .border_b_1()
                        .border_color(hsla(style.border))
                        .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
                        .when(tokens.interactive, |this| this.cursor_pointer());
                    for (index, column) in self.columns.iter().enumerate() {
                        row_element = row_element.child(
                            div()
                                .w(px(column.width.max(40.0)))
                                .flex_none()
                                .px(px(style.control_padding_x))
                                .overflow_hidden()
                                .text_color(hsla(tokens.foreground))
                                .child(row.cell(index).to_string()),
                        );
                    }
                    rows = rows.child(row_element);
                }
                rows.into_any_element()
            }
        };
        table
            .child(
                div()
                    .id("ui-table-body")
                    .h(px(self.viewport_height))
                    .overflow_y_scroll()
                    .child(body),
            )
            .into_any_element()
    }
}

/// 列表项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiListItem {
    pub id: String,
    pub label: String,
    pub detail: Option<String>,
    pub disabled: bool,
}

impl UiListItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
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

/// 可过滤/选择/虚拟化的列表模型。
#[derive(Clone, Debug, PartialEq)]
pub struct UiListModel {
    pub items: Vec<UiListItem>,
    pub selected: BTreeSet<String>,
    pub filter: String,
    pub loading: bool,
    pub multi_select: bool,
    pub row_height: f32,
    pub viewport_height: f32,
    pub scroll_offset: f32,
}

impl UiListModel {
    pub fn new(items: impl IntoIterator<Item = UiListItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            selected: BTreeSet::new(),
            filter: String::new(),
            loading: false,
            multi_select: false,
            row_height: 24.0,
            viewport_height: 240.0,
            scroll_offset: 0.0,
        }
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn multi_select(mut self, multi_select: bool) -> Self {
        self.multi_select = multi_select;
        self
    }

    pub fn set_filter(&mut self, filter: impl Into<String>) {
        self.filter = filter.into();
        let needle = normalized_filter(&self.filter);
        let keep: BTreeSet<String> = self
            .items
            .iter()
            .filter(|item| {
                !item.disabled && (needle.is_empty() || item.label.to_lowercase().contains(&needle))
            })
            .map(|item| item.id.clone())
            .collect();
        self.selected.retain(|id| keep.contains(id));
    }

    pub fn visible_items(&self) -> Vec<&UiListItem> {
        let needle = normalized_filter(&self.filter);
        self.items
            .iter()
            .filter(|item| needle.is_empty() || item.label.to_lowercase().contains(&needle))
            .collect()
    }

    pub fn virtual_window(&self) -> UiVirtualWindow {
        virtual_window(
            self.visible_items().len(),
            self.row_height,
            self.scroll_offset,
            self.viewport_height,
        )
    }

    pub fn window_items(&self) -> Vec<&UiListItem> {
        let items = self.visible_items();
        let window = self.virtual_window();
        items
            .into_iter()
            .skip(window.start)
            .take(window.len())
            .collect()
    }

    pub fn click_item(&mut self, id: &str) -> bool {
        let Some(item) = self.items.iter().find(|item| item.id == id) else {
            return false;
        };
        if item.disabled {
            return false;
        }
        if self.multi_select {
            if !self.selected.remove(id) {
                self.selected.insert(id.to_string());
            }
        } else if self.selected.len() == 1 && self.selected.contains(id) {
            self.selected.clear();
        } else {
            self.selected.clear();
            self.selected.insert(id.to_string());
        }
        true
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }

    pub fn state(&self) -> UiState {
        if self.loading {
            UiState::Loading
        } else if self.visible_items().is_empty() {
            UiState::Empty
        } else {
            UiState::Default
        }
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let state = self.state();
        let mut list = div()
            .id("ui-list")
            .aria_label("列表")
            .flex()
            .flex_col()
            .w_full()
            .h(px(self.viewport_height))
            .overflow_y_scroll()
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(style.border))
            .bg(hsla(style.input_background));
        match state {
            UiState::Loading => {
                list = list.child(
                    div()
                        .id("ui-list-loading")
                        .aria_label("加载中")
                        .px(px(style.control_padding_x))
                        .py(px(6.0))
                        .text_size(px(style.small_font_size))
                        .text_color(hsla(style.text_muted))
                        .child("加载中…"),
                );
            }
            UiState::Empty => {
                list = list.child(
                    div()
                        .id("ui-list-empty")
                        .aria_label("无数据")
                        .px(px(style.control_padding_x))
                        .py(px(6.0))
                        .text_size(px(style.small_font_size))
                        .text_color(hsla(style.text_muted))
                        .child("无匹配项"),
                );
            }
            _ => {
                for item in self.window_items() {
                    let selected = self.selected.contains(&item.id);
                    let tokens =
                        style.resolve_component_state(UiState::Default, item.disabled, selected);
                    let mut row = div()
                        .id(SharedString::from(format!("ui-list-item-{}", item.id)))
                        .aria_label(item.label.clone())
                        .flex()
                        .w_full()
                        .h(px(self.row_height))
                        .items_center()
                        .justify_between()
                        .px(px(style.control_padding_x))
                        .text_size(px(style.small_font_size))
                        .text_color(hsla(tokens.foreground))
                        .bg(hsla(tokens.background))
                        .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
                        .when(tokens.interactive, |this| this.cursor_pointer())
                        .child(item.label.clone());
                    if let Some(detail) = &item.detail {
                        row = row.child(
                            div()
                                .text_color(hsla(style.text_muted))
                                .child(detail.clone()),
                        );
                    }
                    list = list.child(row);
                }
            }
        }
        list.into_any_element()
    }
}

/// 树模型行（按 parent 关系组成层级；同层按插入顺序）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiTreeItem {
    pub id: String,
    pub parent: Option<String>,
    pub label: String,
    pub disabled: bool,
}

impl UiTreeItem {
    pub fn root(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            parent: None,
            label: label.into(),
            disabled: false,
        }
    }

    pub fn child(
        id: impl Into<String>,
        parent: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            parent: Some(parent.into()),
            label: label.into(),
            disabled: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// 树模型可见行（深度 + 节点快照 + 是否有子项）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiTreeVisibleRow {
    pub id: String,
    pub label: String,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub disabled: bool,
}

/// 可展开/过滤/选择/虚拟化的树模型。
#[derive(Clone, Debug, PartialEq)]
pub struct UiTreeModel {
    pub items: Vec<UiTreeItem>,
    pub expanded: BTreeSet<String>,
    pub selected: BTreeSet<String>,
    pub filter: String,
    pub loading: bool,
    pub multi_select: bool,
    pub row_height: f32,
    pub viewport_height: f32,
    pub scroll_offset: f32,
}

impl UiTreeModel {
    pub fn new(items: impl IntoIterator<Item = UiTreeItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            expanded: BTreeSet::new(),
            selected: BTreeSet::new(),
            filter: String::new(),
            loading: false,
            multi_select: false,
            row_height: 24.0,
            viewport_height: 240.0,
            scroll_offset: 0.0,
        }
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn multi_select(mut self, multi_select: bool) -> Self {
        self.multi_select = multi_select;
        self
    }

    pub fn set_filter(&mut self, filter: impl Into<String>) {
        self.filter = filter.into();
    }

    fn children_of(&self, parent: Option<&str>) -> Vec<&UiTreeItem> {
        self.items
            .iter()
            .filter(|item| item.parent.as_deref() == parent)
            .collect()
    }

    fn has_children(&self, id: &str) -> bool {
        self.items
            .iter()
            .any(|item| item.parent.as_deref() == Some(id))
    }

    fn subtree_matches(&self, id: &str, needle: &str, seen: &mut Vec<String>) -> bool {
        if seen.iter().any(|item| item == id) {
            return false;
        }
        seen.push(id.to_string());
        let node_matches = self
            .items
            .iter()
            .find(|item| item.id == id)
            .is_some_and(|item| item.label.to_lowercase().contains(needle));
        node_matches
            || self
                .children_of(Some(id))
                .iter()
                .any(|child| self.subtree_matches(&child.id, needle, seen))
    }

    /// 过滤 + 展开状态下的可见行；过滤命中时自动展开命中分支。
    pub fn visible_rows(&self) -> Vec<UiTreeVisibleRow> {
        let needle = normalized_filter(&self.filter);
        let mut out = Vec::new();
        self.collect_rows(None, 0, &needle, &mut out);
        out
    }

    fn collect_rows(
        &self,
        parent: Option<&str>,
        depth: usize,
        needle: &str,
        out: &mut Vec<UiTreeVisibleRow>,
    ) {
        for item in self.children_of(parent) {
            let has_children = self.has_children(&item.id);
            let filtering = !needle.is_empty();
            let visible = if filtering {
                self.subtree_matches(&item.id, needle, &mut Vec::new())
            } else {
                true
            };
            if !visible {
                continue;
            }
            let expanded = if filtering {
                has_children
                    && self
                        .children_of(Some(&item.id))
                        .iter()
                        .any(|child| self.subtree_matches(&child.id, needle, &mut Vec::new()))
            } else {
                self.expanded.contains(&item.id)
            };
            out.push(UiTreeVisibleRow {
                id: item.id.clone(),
                label: item.label.clone(),
                depth,
                has_children,
                expanded,
                disabled: item.disabled,
            });
            if has_children && expanded {
                self.collect_rows(Some(&item.id), depth + 1, needle, out);
            }
        }
    }

    pub fn toggle_expanded(&mut self, id: &str) -> bool {
        if !self.has_children(id) {
            return false;
        }
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_string());
        }
        true
    }

    pub fn expand(&mut self, id: &str) -> bool {
        if !self.has_children(id) {
            return false;
        }
        self.expanded.insert(id.to_string());
        true
    }

    pub fn collapse(&mut self, id: &str) {
        self.expanded.remove(id);
    }

    pub fn click_row(&mut self, id: &str) -> bool {
        let Some(item) = self.visible_rows().into_iter().find(|row| row.id == id) else {
            return false;
        };
        if item.disabled {
            return false;
        }
        if self.multi_select {
            if !self.selected.remove(id) {
                self.selected.insert(id.to_string());
            }
        } else if self.selected.len() == 1 && self.selected.contains(id) {
            self.selected.clear();
        } else {
            self.selected.clear();
            self.selected.insert(id.to_string());
        }
        true
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }

    pub fn virtual_window(&self) -> UiVirtualWindow {
        virtual_window(
            self.visible_rows().len(),
            self.row_height,
            self.scroll_offset,
            self.viewport_height,
        )
    }

    pub fn state(&self) -> UiState {
        if self.loading {
            UiState::Loading
        } else if self.visible_rows().is_empty() {
            UiState::Empty
        } else {
            UiState::Default
        }
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let state = self.state();
        let mut tree = div()
            .id("ui-tree-model")
            .aria_label("树")
            .flex()
            .flex_col()
            .w_full()
            .h(px(self.viewport_height))
            .overflow_y_scroll()
            .rounded(px(style.radius))
            .border_1()
            .border_color(hsla(style.border))
            .bg(hsla(style.input_background));
        if state == UiState::Loading {
            tree = tree.child(
                div()
                    .id("ui-tree-loading")
                    .aria_label("加载中")
                    .px(px(style.control_padding_x))
                    .py(px(6.0))
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(style.text_muted))
                    .child("加载中…"),
            );
        } else if state == UiState::Empty {
            tree = tree.child(
                div()
                    .id("ui-tree-empty")
                    .aria_label("无数据")
                    .px(px(style.control_padding_x))
                    .py(px(6.0))
                    .text_size(px(style.small_font_size))
                    .text_color(hsla(style.text_muted))
                    .child("无匹配项"),
            );
        } else {
            let window = self.virtual_window();
            for row in self
                .visible_rows()
                .into_iter()
                .skip(window.start)
                .take(window.len())
            {
                let selected = self.selected.contains(&row.id);
                let tokens =
                    style.resolve_component_state(UiState::Default, row.disabled, selected);
                let marker = if row.has_children {
                    if row.expanded { "▾" } else { "▸" }
                } else {
                    " "
                };
                tree = tree.child(
                    div()
                        .id(SharedString::from(format!("ui-tree-row-{}", row.id)))
                        .aria_label(row.label.clone())
                        .flex()
                        .w_full()
                        .h(px(self.row_height))
                        .items_center()
                        .pl(px(style.control_padding_x + row.depth as f32 * 14.0))
                        .text_size(px(style.small_font_size))
                        .text_color(hsla(tokens.foreground))
                        .bg(hsla(tokens.background))
                        .when(tokens.opacity < 1.0, |this| this.opacity(tokens.opacity))
                        .when(tokens.interactive, |this| this.cursor_pointer())
                        .child(format!("{marker} {}", row.label)),
                );
            }
        }
        tree.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    fn style() -> UiComponentStyle {
        UiComponentStyle::default()
    }

    #[test]
    fn table_filters_sorts_selects_and_virtualizes() {
        let mut table = UiTableModel::new([
            UiColumn::new("name", "名称", 160.0),
            UiColumn::new("size", "大小", 80.0).numeric(true),
            UiColumn::new("fixed", "固定", 80.0).sortable(false),
        ])
        .with_rows([
            UiRow::new("b", ["beta.rs", "20"]),
            UiRow::new("a", ["alpha.rs", "100"]),
            UiRow::new("c", ["gamma.rs", "3"]).disabled(true),
        ]);
        table.row_height = 20.0;
        table.viewport_height = 40.0;

        // 过滤 + 禁用行不可选择
        table.set_filter("a.rs");
        assert_eq!(
            table
                .visible_rows()
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "a", "c"]
        );
        assert!(!table.click_row("c"));
        assert!(!table.click_row("missing"));
        assert!(table.click_row("b"));
        assert_eq!(table.selected.len(), 1);

        // 数值列排序按数字而非字典序；不可排序列拒绝
        table.set_filter("");
        assert!(!table.toggle_sort(2));
        assert!(!table.toggle_sort(9));
        assert!(table.toggle_sort(1));
        let ids: Vec<_> = table
            .visible_rows()
            .iter()
            .map(|row| row.id.as_str())
            .collect();
        assert_eq!(ids, vec!["c", "b", "a"]);
        assert!(table.toggle_sort(1));
        let ids: Vec<_> = table
            .visible_rows()
            .iter()
            .map(|row| row.id.as_str())
            .collect();
        assert_eq!(ids, vec!["a", "b", "c"]);

        // 虚拟窗口：20px 行高、40px 视口 → 2 行；滚动 20px 从第 1 行开始
        assert_eq!(
            table.virtual_window(),
            UiVirtualWindow {
                start: 0,
                end: 2,
                total: 3
            }
        );
        table.scroll_offset = 20.0;
        assert_eq!(
            table.virtual_window(),
            UiVirtualWindow {
                start: 1,
                end: 3,
                total: 3
            }
        );
        assert_eq!(table.window_rows().len(), 2);
        assert_eq!(table.state(), UiState::Default);

        // 多选
        let mut multi = UiTableModel::new([UiColumn::new("name", "名称", 160.0)])
            .with_rows([UiRow::new("x", ["x"]), UiRow::new("y", ["y"])])
            .multi_select(true);
        assert!(multi.click_row("x"));
        assert!(multi.click_row("y"));
        assert_eq!(multi.selected.len(), 2);
        assert!(multi.click_row("x"));
        assert_eq!(multi.selected.len(), 1);

        // 空态 / 加载态
        table.set_filter("zzz");
        assert_eq!(table.state(), UiState::Empty);
        assert!(table.selected.is_empty(), "过滤掉的行不能保留选中");
        table.loading = true;
        assert_eq!(table.state(), UiState::Loading);
    }

    #[test]
    fn list_and_tree_models_support_selection_filter_virtual_window_and_states() {
        let mut list = UiListModel::new([
            UiListItem::new("one", "Alpha").detail("1"),
            UiListItem::new("two", "Beta").disabled(true),
            UiListItem::new("three", "Alphabet"),
        ])
        .multi_select(true);
        list.viewport_height = 24.0;
        assert_eq!(list.visible_items().len(), 3);
        assert_eq!(list.window_items().len(), 1);
        list.scroll_offset = 24.0;
        assert_eq!(list.window_items()[0].id, "two");
        assert!(!list.click_item("two"));
        assert!(list.click_item("one"));
        assert!(list.click_item("three"));
        list.set_filter("alpha");
        assert_eq!(list.selected.len(), 2);
        list.set_filter("beta");
        assert!(list.selected.is_empty());
        assert_eq!(list.state(), UiState::Default);
        list.set_filter("nope");
        assert_eq!(list.state(), UiState::Empty);
        list.loading = true;
        assert_eq!(list.state(), UiState::Loading);

        let mut tree = UiTreeModel::new([
            UiTreeItem::root("root", "Root"),
            UiTreeItem::child("src", "root", "src"),
            UiTreeItem::child("lib", "src", "lib.rs"),
            UiTreeItem::child("main", "src", "main.rs"),
            UiTreeItem::root("docs", "Docs"),
        ])
        .multi_select(true);
        assert_eq!(tree.visible_rows().len(), 2);
        assert!(tree.toggle_expanded("root"));
        assert!(!tree.toggle_expanded("missing"));
        let rows = tree.visible_rows();
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            vec!["root", "src", "docs"]
        );
        assert_eq!(rows[1].depth, 1);
        // 过滤自动展开命中分支，隐藏无匹配分支
        tree.set_filter("main");
        let rows = tree.visible_rows();
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            vec!["root", "src", "main"]
        );
        assert!(tree.click_row("main"));
        assert_eq!(tree.state(), UiState::Default);
        tree.set_filter("zzz");
        assert_eq!(tree.state(), UiState::Empty);
        assert!(!tree.click_row("zzz"));
        tree.loading = true;
        assert_eq!(tree.state(), UiState::Loading);
    }

    #[test]
    fn models_render_headless_in_all_states() {
        let s = style();
        let _ = Rc::new(1);
        for loading in [false, true] {
            let table = UiTableModel::new([UiColumn::new("c", "列", 100.0)])
                .with_rows([UiRow::new("r", ["值"])])
                .loading(loading);
            let _ = table.render(&s);
            let list = UiListModel::new([UiListItem::new("i", "项")]).loading(loading);
            let _ = list.render(&s);
            let mut tree = UiTreeModel::new([
                UiTreeItem::root("r", "根"),
                UiTreeItem::child("c", "r", "子"),
            ])
            .loading(loading);
            tree.expand("r");
            let _ = tree.render(&s);
        }
        let empty_table = UiTableModel::new([UiColumn::new("c", "列", 100.0)]);
        assert_eq!(empty_table.state(), UiState::Empty);
        let _ = empty_table.render(&s);
        let empty_list = UiListModel::new([]);
        assert_eq!(empty_list.state(), UiState::Empty);
        let _ = empty_list.render(&s);
        let empty_tree = UiTreeModel::new([]);
        assert_eq!(empty_tree.state(), UiState::Empty);
        let _ = empty_tree.render(&s);
    }
}
