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

/// 列表弹层（对应 IntelliJ `ListPopup`）。
#[derive(Clone, Default)]
pub struct ListPopup {
    items: Vec<ListPopupItem>,
    selected: Option<usize>,
    on_chosen: Option<ChosenHandler>,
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
}
