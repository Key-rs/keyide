//! `SETTINGS_PAGE_EP` 插件设置页表单（SET-2：keyide 自有的运行/调试/测试/语言服务器设置页
//! 已从设置窗口移除，底层数据仍保留在平台 schema，编辑入口后续按 IDEA 归位）。

use keyide_platform::settings_pages::SettingsFieldKind;
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::{
    AnyElement, ClickEvent, Context, IntoElement, ParentElement as _, Styled as _, div,
};
use keyide_ui::api::settings::ui::tree::TreeNode;

use super::IdeaSettingsPages;

impl IdeaSettingsPages {
    pub(super) fn plugin_page(
        &self,
        s: &Settings,
        node: &TreeNode,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use keyide_ui::api::components::{
            FormBuilder, FormRow, FormSection, UiButton, UiCheckBox, UiComboBox, UiComponentStyle,
            UiTextField,
        };
        let plugin = node.plugin.as_deref().unwrap_or("unknown");
        let page_id = node.id.trim_start_matches("plugin:");
        let style = crate::theme::ui_component_style(cx);
        let mut section = FormSection::new(node.title.clone())
            .description(node.description.clone())
            .paragraph(format!(
                "插件：{plugin}　页面 id：{page_id}　（Configurable 由平台设置页契约提供）"
            ));
        let field_count = self.plugin_pages.field_count(page_id);
        if field_count == 0 {
            section = section.paragraph(
                "该设置页未声明字段；页面标题/说明/搜索关键词与校验/重置钩子来自 SETTINGS_PAGE_EP。",
            );
        }
        for index in 0..field_count {
            let Some((field, input, boolean, choice)) =
                self.plugin_pages.field_control(page_id, index)
            else {
                continue;
            };
            let key = field.key.clone();
            let label = field.label.clone();
            let description = (!field.description.is_empty()).then(|| field.description.clone());
            let kind = field.kind;
            let page_id_owned = page_id.to_string();
            let label_for_control = label.clone();
            let key_for_control = key.clone();
            let input = input.cloned();
            let boolean_value = boolean;
            let choice_value = choice.to_string();
            let weak = cx.weak_entity();
            let mut row = FormRow::new(key.clone(), label.clone(), move |style| match kind {
                SettingsFieldKind::Text | SettingsFieldKind::Integer => {
                    if let Some(input) = input.clone() {
                        UiTextField::new(
                            input,
                            format!("{label_for_control}（{key_for_control}）"),
                            style.clone(),
                        )
                        .render()
                    } else {
                        div().child("（缺少输入控件）").into_any_element()
                    }
                }
                SettingsFieldKind::Boolean => {
                    let page_id_click = page_id_owned.clone();
                    let weak = weak.clone();
                    let state_label = if boolean_value {
                        "已启用"
                    } else {
                        "未启用"
                    };
                    UiCheckBox::new(
                        format!("settings-plugin-{page_id_owned}-field-{key_for_control}"),
                        state_label,
                        boolean_value,
                        style.clone(),
                    )
                    .aria_label(format!("{label_for_control}：{state_label}"))
                    .on_toggle(move |_: &ClickEvent, _window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.toggle_plugin_bool(&page_id_click, index, cx);
                        });
                    })
                    .render()
                }
                SettingsFieldKind::Choice(choices) => {
                    let page_id_click = page_id_owned.clone();
                    let weak = weak.clone();
                    UiComboBox::new(
                        format!("settings-plugin-choice-{page_id_owned}-{key_for_control}"),
                        choices.iter().map(|option| option.to_string()),
                        Some(choice_value.clone()),
                        style.clone(),
                    )
                    .on_select(move |choice: String, _window, cx| {
                        let page_id_click = page_id_click.clone();
                        let _ = weak.update(cx, |this, cx| {
                            this.choose_plugin_choice(&page_id_click, index, choice.clone(), cx);
                        });
                    })
                    .render()
                }
            });
            if let Some(description) = description {
                row = row.description(description);
            }
            section = section.row(row);
        }
        let form = FormBuilder::new().section(section);
        let mut page = div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(form.render(&style));
        if self
            .plugin_pages
            .page(page_id)
            .is_some_and(|page| page.reset.is_some())
        {
            let page_id_click = page_id.to_string();
            let reset_style = UiComponentStyle {
                input_background: s.sidebar_bg.into(),
                control_padding_x: 10.0,
                ..style.clone()
            };
            page = page.child(
                UiButton::new(
                    format!("settings-plugin-reset-{page_id}"),
                    "重置",
                    reset_style,
                )
                .aria_label("重置")
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.reset_plugin_page(&page_id_click, window, cx);
                }))
                .render(),
            );
        }
        page.into_any_element()
    }
}
