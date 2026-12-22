//! 弹出层/列表/气泡（UIF-2）：`JBPopupFactory` / `ListPopup` / `PopupChooserBuilder` /
//! `Balloon` / `BalloonBuilder`。

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use crate::components::{UiBanner, UiComponentStyle, UiPanel, UiTone};

/// 列表弹层条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPopupItem {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub disabled: bool,
    pub checked: bool,
}

impl ListPopupItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            icon: None,
            disabled: false,
            checked: false,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

type ChosenHandler = Rc<dyn Fn(&str)>;

/// 弹出层种类（对应 `JBPopupFactory` 的列表/选择器/表格/树/可搜索/多选）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PopupKind {
    List,
    Chooser,
    Table,
    Tree,
    Searchable,
    MultiSelect,
}

/// 锚点矩形（逻辑像素；通常是被点击控件/焦点组件边界）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupAnchor {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PopupAnchor {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }
}

/// 弹出层相对锚点的落点方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupSide {
    Below,
    Above,
}

/// 解析后的弹层位置（已做上下翻转与水平夹取）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupPlacement {
    pub x: f32,
    pub y: f32,
    pub side: PopupSide,
}

impl PopupPlacement {
    /// 锚定解析：优先下方，空间不足翻转到上方；水平对齐锚点左缘并夹取到窗口内。
    /// `size` / `bounds` 为 (宽, 高)。
    pub fn resolve(anchor: PopupAnchor, size: (f32, f32), bounds: (f32, f32)) -> Self {
        let (popup_w, popup_h) = (size.0.max(0.0), size.1.max(0.0));
        let max_x = (bounds.0 - popup_w).max(0.0);
        let x = anchor.x.min(max_x).clamp(0.0, max_x);
        let below_y = anchor.y + anchor.height;
        let fits_below = below_y + popup_h <= bounds.1;
        let above_y = anchor.y - popup_h;
        let fits_above = above_y >= 0.0;
        let (y, side) = if fits_below {
            (below_y, PopupSide::Below)
        } else if fits_above {
            (above_y, PopupSide::Above)
        } else {
            // 上下都放不下：贴底限高（调用方按 bounds.1 - y 限制滚动高度）
            (
                below_y.min((bounds.1 - popup_h).max(0.0)).max(0.0),
                PopupSide::Below,
            )
        };
        Self { x, y, side }
    }

    /// 可用高度上限（用于限高滚动）。
    pub fn max_height(&self, bounds_height: f32) -> f32 {
        (bounds_height - self.y).max(0.0)
    }
}

/// 已打开的弹层条目。
#[derive(Clone, Debug, PartialEq)]
pub struct PopupEntry {
    pub id: String,
    pub kind: PopupKind,
    pub modal: bool,
    pub sticky: bool,
    pub anchor_id: Option<String>,
    pub placement: PopupPlacement,
}

impl PopupEntry {
    pub fn new(id: impl Into<String>, kind: PopupKind, placement: PopupPlacement) -> Self {
        Self {
            id: id.into(),
            kind,
            modal: false,
            sticky: false,
            anchor_id: None,
            placement,
        }
    }

    pub fn modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }

    pub fn sticky(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }

    pub fn anchored_to(mut self, anchor_id: impl Into<String>) -> Self {
        self.anchor_id = Some(anchor_id.into());
        self
    }
}

/// 弹层堆叠/调度器：栈式打开、外点关闭、模态弹层输入拦截。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PopupStack {
    entries: Vec<PopupEntry>,
}

impl PopupStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// 打开弹层（同 id 已存在时先关闭旧层，保持栈内 id 唯一）。
    pub fn open(&mut self, entry: PopupEntry) {
        self.entries.retain(|existing| existing.id != entry.id);
        self.entries.push(entry);
    }

    pub fn close(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() != before
    }

    pub fn close_all(&mut self) -> usize {
        let count = self.entries.len();
        self.entries.clear();
        count
    }

    pub fn depth(&self) -> usize {
        self.entries.len()
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.entries.iter().any(|entry| entry.id == id)
    }

    pub fn top(&self) -> Option<&PopupEntry> {
        self.entries.last()
    }

    pub fn entries(&self) -> &[PopupEntry] {
        &self.entries
    }

    /// 指向某组件的弹层数量（组件销毁/重绘时清理锚定弹层）。
    pub fn anchored_to(&self, anchor_id: &str) -> Vec<&PopupEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.anchor_id.as_deref() == Some(anchor_id))
            .collect()
    }

    pub fn topmost_modal(&self) -> Option<&PopupEntry> {
        self.entries.iter().rev().find(|entry| entry.modal)
    }

    /// 输入是否应路由到 `target` 弹层（`None` 表示主窗口）：顶层模态弹层阻塞其它目标。
    pub fn allows_input(&self, target: Option<&str>) -> bool {
        match self.topmost_modal() {
            None => true,
            Some(modal) => target == Some(modal.id.as_str()),
        }
    }

    /// 外部点击：关闭所有不包含点击位置的弹层（sticky 除外），返回被关闭的 id。
    /// `clicked_inside` 为被点击弹层 id（`None` 表示点击主窗口/外部）。
    pub fn dismiss_on_outside_click(&mut self, clicked_inside: Option<&str>) -> Vec<String> {
        let mut closed = Vec::new();
        self.entries.retain(|entry| {
            if Some(entry.id.as_str()) == clicked_inside || entry.sticky {
                true
            } else {
                closed.push(entry.id.clone());
                false
            }
        });
        closed
    }
}

/// 列表弹层（对应 IntelliJ `ListPopup`）。
#[derive(Clone, Default)]
pub struct ListPopup {
    items: Vec<ListPopupItem>,
    selected: Option<usize>,
    on_chosen: Option<ChosenHandler>,
    filter: String,
    searchable: bool,
    multi_select: bool,
}

impl ListPopup {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_items(mut self, items: impl IntoIterator<Item = ListPopupItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    pub fn with_selected(mut self, index: usize) -> Self {
        self.selected = Some(index);
        self
    }

    pub fn on_chosen(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.on_chosen = Some(Rc::new(handler));
        self
    }

    pub fn searchable(mut self, searchable: bool) -> Self {
        self.searchable = searchable;
        self
    }

    pub fn multi_select(mut self, multi_select: bool) -> Self {
        self.multi_select = multi_select;
        self
    }

    pub fn is_searchable(&self) -> bool {
        self.searchable
    }

    pub fn is_multi_select(&self) -> bool {
        self.multi_select
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// 更新过滤词；命中项按 label/id/description 大小写不敏感匹配。
    pub fn set_filter(&mut self, filter: impl Into<String>) {
        self.filter = filter.into();
        if let Some(selected) = self.selected
            && !self.visible_indices().contains(&selected)
        {
            self.selected = None;
        }
    }

    pub fn visible_indices(&self) -> Vec<usize> {
        let needle = self.filter.trim().to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                needle.is_empty()
                    || item.label.to_lowercase().contains(&needle)
                    || item.id.to_lowercase().contains(&needle)
                    || item
                        .description
                        .as_deref()
                        .is_some_and(|text| text.to_lowercase().contains(&needle))
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// 键盘导航：在可见且启用的条目间移动（Delta 为正向下/负向上），跳过禁用项。
    pub fn move_selection(&mut self, delta: isize) -> Option<usize> {
        let usable: Vec<usize> = self
            .visible_indices()
            .into_iter()
            .filter(|index| !self.items[*index].disabled)
            .collect();
        if usable.is_empty() {
            self.selected = None;
            return None;
        }
        let position = self
            .selected
            .and_then(|selected| usable.iter().position(|index| *index == selected));
        let next_position = match position {
            Some(current) => {
                let next = current as isize + delta.signum();
                next.clamp(0, usable.len() as isize - 1) as usize
            }
            None if delta < 0 => usable.len() - 1,
            None => 0,
        };
        self.selected = Some(usable[next_position]);
        self.selected
    }

    /// Enter/点击确认当前选中项（多选时切换 checked）；禁用/无选中返回 `None`。
    pub fn activate_selected(&mut self) -> Option<&str> {
        let index = self.selected?;
        let visible = self.visible_indices();
        if !visible.contains(&index) {
            return None;
        }
        if self.items.get(index)?.disabled {
            return None;
        }
        if self.multi_select {
            let id = {
                let item = &mut self.items[index];
                item.checked = !item.checked;
                item.id.clone()
            };
            if let Some(handler) = &self.on_chosen {
                handler(&id);
            }
            return Some(&self.items[index].id);
        }
        self.choose(index)
    }

    pub fn items(&self) -> &[ListPopupItem] {
        &self.items
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn choose(&mut self, index: usize) -> Option<&str> {
        let item = self.items.get(index)?;
        if item.disabled {
            return None;
        }
        let id = item.id.clone();
        self.selected = Some(index);
        if let Some(handler) = &self.on_chosen {
            handler(&id);
        }
        Some(&self.items[index].id)
    }

    pub fn choose_id(&mut self, id: &str) -> Option<&str> {
        let index = self.items.iter().position(|item| item.id == id)?;
        self.choose(index)
    }

    pub fn render(&self, style: &UiComponentStyle) -> AnyElement {
        let mut list = div().flex().flex_col().gap_1().w_full();
        for (index, item) in self.items.iter().enumerate() {
            let selected = self.selected == Some(index);
            let mut row = div()
                .id(SharedString::from(format!("list-popup-{}", item.id)))
                .aria_label(item.label.clone())
                .test_support()
                .flex()
                .items_center()
                .gap_2()
                .px(px(8.0))
                .h(px(style.control_height))
                .rounded(px(style.radius))
                .text_size(px(style.small_font_size))
                .text_color(style.text.hsla())
                .when(selected, |this| this.bg(style.selected_background.hsla()))
                .when(item.disabled, |this| {
                    this.text_color(style.text_muted.hsla())
                })
                .child(item.label.clone());
            if let Some(description) = &item.description {
                row = row.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(style.text_muted.hsla())
                        .child(description.clone()),
                );
            }
            if item.checked {
                row = row.child(div().text_color(style.accent.hsla()).child("✓"));
            }
            list = list.child(row);
        }
        list.into_any_element()
    }
}

/// 弹出选择器构建器（对应 `PopupChooserBuilder`）。
pub struct PopupChooserBuilder {
    title: String,
    popup: ListPopup,
}

impl PopupChooserBuilder {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            popup: ListPopup::new(),
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn add_items(mut self, items: impl IntoIterator<Item = ListPopupItem>) -> Self {
        let mut existing = std::mem::take(&mut self.popup.items);
        existing.extend(items);
        self.popup = self.popup.with_items(existing);
        self
    }

    pub fn add_item(mut self, item: ListPopupItem) -> Self {
        self.popup.items.push(item);
        self
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.popup = self.popup.with_selected(index);
        self
    }

    pub fn on_chosen(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.popup = self.popup.on_chosen(handler);
        self
    }

    pub fn build(self) -> ListPopup {
        self.popup
    }
}

/// 气泡通知（对应 `Balloon`）。
#[derive(Clone)]
pub struct Balloon {
    pub title: String,
    pub content: String,
    pub tone: UiTone,
    pub actions: Vec<String>,
    pub style: UiComponentStyle,
}

impl Balloon {
    pub fn builder(title: impl Into<String>, content: impl Into<String>) -> BalloonBuilder {
        BalloonBuilder::new(title, content)
    }

    pub fn render(&self) -> AnyElement {
        let mut panel = UiPanel::new(self.style.clone())
            .title(self.title.clone())
            .child(UiBanner::new(self.content.clone(), self.tone, self.style.clone()).render());
        for action in &self.actions {
            panel = panel.footer(action.clone());
        }
        panel.render()
    }
}

/// 气泡构建器（对应 `BalloonBuilder`）。
pub struct BalloonBuilder {
    balloon: Balloon,
}

impl BalloonBuilder {
    pub fn new(title: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            balloon: Balloon {
                title: title.into(),
                content: content.into(),
                tone: UiTone::Info,
                actions: Vec::new(),
                style: UiComponentStyle::default(),
            },
        }
    }

    pub fn tone(mut self, tone: UiTone) -> Self {
        self.balloon.tone = tone;
        self
    }

    pub fn style(mut self, style: UiComponentStyle) -> Self {
        self.balloon.style = style;
        self
    }

    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.balloon.actions.push(label.into());
        self
    }

    pub fn build(self) -> Balloon {
        self.balloon
    }
}

/// 弹层工厂（对应 `JBPopupFactory`）。
#[derive(Clone, Default)]
pub struct JBPopupFactory;

impl JBPopupFactory {
    pub fn new() -> Self {
        Self
    }

    pub fn create_list_popup(&self, items: impl IntoIterator<Item = ListPopupItem>) -> ListPopup {
        ListPopup::new().with_items(items)
    }

    pub fn create_popup_chooser(&self, title: impl Into<String>) -> PopupChooserBuilder {
        PopupChooserBuilder::new(title)
    }

    pub fn create_balloon(
        &self,
        title: impl Into<String>,
        content: impl Into<String>,
    ) -> BalloonBuilder {
        BalloonBuilder::new(title, content)
    }
}

/// 兼容别名。
pub type PopupFactory = JBPopupFactory;

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn list_popup_chooses_enabled_items_and_skips_disabled() {
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&chosen);
        let mut popup = JBPopupFactory::new()
            .create_list_popup([
                ListPopupItem::new("a", "甲"),
                ListPopupItem::new("b", "乙").disabled(true),
                ListPopupItem::new("c", "丙").checked(true),
            ])
            .on_chosen(move |id| log.borrow_mut().push(id.to_string()));
        assert_eq!(popup.choose(0), Some("a"));
        assert_eq!(popup.choose(1), None, "禁用项不可选");
        assert_eq!(popup.selected(), Some(0));
        assert_eq!(popup.choose_id("c"), Some("c"));
        assert_eq!(*chosen.borrow(), vec!["a".to_string(), "c".to_string()]);
        assert_eq!(popup.items().len(), 3);
    }

    #[test]
    fn popup_chooser_builder_collects_title_items_and_balloon() {
        let chosen = Rc::new(RefCell::new(None));
        let log = Rc::clone(&chosen);
        let popup = PopupChooserBuilder::new("选择器")
            .add_item(ListPopupItem::new("x", "X"))
            .add_items([ListPopupItem::new("y", "Y")])
            .selected(1)
            .on_chosen(move |id| *log.borrow_mut() = Some(id.to_string()))
            .build();
        assert_eq!(popup.items().len(), 2);
        let mut popup = popup;
        popup.choose_id("y");
        assert_eq!(chosen.borrow().as_deref(), Some("y"));

        let balloon = Balloon::builder("标题", "内容")
            .tone(UiTone::Warning)
            .action("查看")
            .build();
        assert_eq!(balloon.title, "标题");
        assert_eq!(balloon.actions, vec!["查看".to_string()]);
        let style = UiComponentStyle::default();
        let _ = popup.render(&style);
        let _ = balloon.render();
    }

    #[test]
    fn popup_placement_flips_above_and_clamps_horizontally() {
        // 下方放得下：保持 Below
        let below = PopupPlacement::resolve(
            PopupAnchor::new(100.0, 100.0, 80.0, 24.0),
            (200.0, 120.0),
            (800.0, 600.0),
        );
        assert_eq!(below.side, PopupSide::Below);
        assert_eq!((below.x, below.y), (100.0, 124.0));
        assert_eq!(below.max_height(600.0), 476.0);
        // 下方空间不足、上方足够：翻转到 Above
        let above = PopupPlacement::resolve(
            PopupAnchor::new(100.0, 520.0, 80.0, 24.0),
            (200.0, 120.0),
            (800.0, 600.0),
        );
        assert_eq!(above.side, PopupSide::Above);
        assert_eq!((above.x, above.y), (100.0, 400.0));
        // 靠右锚点：水平夹取到窗口内
        let clipped = PopupPlacement::resolve(
            PopupAnchor::new(700.0, 100.0, 80.0, 24.0),
            (200.0, 100.0),
            (800.0, 600.0),
        );
        assert_eq!(clipped.x, 600.0);
        // 上下都放不下：贴底限高（y 不大于 bounds.height - popup_h）
        let tight = PopupPlacement::resolve(
            PopupAnchor::new(0.0, 300.0, 80.0, 24.0),
            (200.0, 400.0),
            (800.0, 600.0),
        );
        assert_eq!(tight.side, PopupSide::Below);
        assert!(tight.y + 400.0 <= 600.0 + 0.001);
        assert!(tight.max_height(600.0) >= 400.0);
    }

    #[test]
    fn list_popup_search_keyboard_navigation_and_multi_select() {
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&chosen);
        let mut popup = ListPopup::new()
            .with_items([
                ListPopupItem::new("a", "Alpha").with_description("first"),
                ListPopupItem::new("b", "Beta").disabled(true),
                ListPopupItem::new("c", "Gamma").with_description("alpha-like"),
                ListPopupItem::new("d", "Delta"),
            ])
            .searchable(true)
            .multi_select(true)
            .on_chosen(move |id| log.borrow_mut().push(id.to_string()));
        assert!(popup.is_searchable() && popup.is_multi_select());
        popup.set_filter("alpha");
        assert_eq!(popup.filter(), "alpha");
        assert_eq!(popup.visible_indices(), vec![0, 2]);
        // 键盘导航跳过禁用项（b 不在可见集，仍验证从首项向下移动）
        assert_eq!(popup.move_selection(1), Some(0));
        assert_eq!(popup.move_selection(1), Some(2));
        assert_eq!(popup.move_selection(1), Some(2), "到底不越界");
        assert_eq!(popup.move_selection(-1), Some(0));
        // 多选激活切换 checked 并通知
        assert_eq!(
            popup.activate_selected().map(str::to_string),
            Some("a".into())
        );
        assert!(popup.items()[0].checked);
        assert_eq!(*chosen.borrow(), vec!["a".to_string()]);
        assert_eq!(
            popup.activate_selected().map(str::to_string),
            Some("a".into())
        );
        assert!(!popup.items()[0].checked);
        // 过滤掉当前选中后清空选中
        popup.set_filter("delta");
        assert_eq!(popup.visible_indices(), vec![3]);
        assert_eq!(popup.selected(), None);
        popup.set_filter("zzz");
        assert!(popup.visible_indices().is_empty());
        assert_eq!(popup.move_selection(1), None);
        // 禁用项不可被 choose
        assert!(popup.choose(1).is_none());
        let _ = popup.render(&UiComponentStyle::default());
    }

    #[test]
    fn popup_stack_stacks_modals_anchors_outside_click_and_input_routing() {
        let mut stack = PopupStack::new();
        let placement = PopupPlacement::resolve(
            PopupAnchor::new(10.0, 10.0, 40.0, 20.0),
            (100.0, 80.0),
            (800.0, 600.0),
        );
        stack.open(PopupEntry::new("menu", PopupKind::List, placement).anchored_to("toolbar"));
        stack.open(
            PopupEntry::new("picker", PopupKind::Chooser, placement)
                .modal(true)
                .anchored_to("button"),
        );
        assert_eq!(stack.depth(), 2);
        assert_eq!(stack.top().unwrap().id, "picker");
        assert_eq!(stack.topmost_modal().unwrap().id, "picker");
        assert!(!stack.allows_input(None), "模态弹层阻塞主窗口");
        assert!(!stack.allows_input(Some("menu")));
        assert!(stack.allows_input(Some("picker")));
        assert_eq!(stack.anchored_to("button").len(), 1);
        // 同 id 重开不重复
        stack.open(PopupEntry::new("menu", PopupKind::List, placement));
        assert_eq!(stack.depth(), 2);

        // 外点关闭：点击 picker 内只保留 picker，关闭 menu
        let closed = stack.dismiss_on_outside_click(Some("picker"));
        assert_eq!(closed, vec!["menu".to_string()]);
        assert!(!stack.is_open("menu"));
        assert!(stack.is_open("picker"));
        // 点击外部关闭非 sticky 弹层
        stack.open(PopupEntry::new("tooltip", PopupKind::Searchable, placement).sticky(true));
        let closed = stack.dismiss_on_outside_click(None);
        assert_eq!(closed, vec!["picker".to_string()]);
        assert!(stack.is_open("tooltip"));
        assert!(stack.allows_input(None));
        assert!(stack.close("tooltip"));
        assert!(!stack.close("tooltip"));
        stack.open(PopupEntry::new("a", PopupKind::Tree, placement));
        stack.open(PopupEntry::new("b", PopupKind::Table, placement));
        assert_eq!(stack.close_all(), 2);
        assert_eq!(stack.depth(), 0);
    }
}
