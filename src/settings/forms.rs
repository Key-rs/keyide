//! 已接通的设置页表单（P7.1，自 P6.2 `pages.rs` 拆出）：运行配置 / 调试适配器 /
//! 测试命令三个可编辑页与 `SETTINGS_PAGE_EP` 插件页，以及表单卡片组件。

use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, px, relative,
};
use keyide_platform::settings::SettingScope;
use keyide_platform::settings_pages::SettingsFieldKind;

use super::SettingsView;
use super::drafts::TextField;
use super::tree::TreeNode;
use crate::theme::Settings;

impl SettingsView {
    pub(super) fn run_page(&self, s: &Settings) -> AnyElement {
        let rows = vec![
            field_row(
                s,
                "名称",
                Some("显示在运行配置选择与 Run 面板标题中的配置名"),
                input_control(&self.run.name, "运行配置名称", s),
            ),
            field_row(
                s,
                "程序",
                Some("可执行文件或命令（写入 run.configurations 的 program）"),
                input_control(&self.run.program, "运行程序", s),
            ),
            field_row(
                s,
                "参数",
                Some("以空格分隔；支持单/双引号包裹含空格的参数"),
                input_control(&self.run.args, "运行参数", s),
            ),
            field_row(
                s,
                "工作目录",
                Some("留空时使用工程根目录"),
                input_control(&self.run.workdir, "工作目录", s),
            ),
        ];
        let footer = (!self.run.existed).then_some(
            "当前工程没有运行配置：填写名称与程序后点击应用/确定会创建 id=run 的新配置。",
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(group_card(
                s,
                "活动运行配置",
                Some("编辑当前活动运行配置；保存后立即刷新 RunRuntime 并写入工程设置 run.configurations。"),
                rows,
                footer,
            ))
            .into_any_element()
    }

    pub(super) fn debug_page(&self, s: &Settings) -> AnyElement {
        let rows = vec![
            field_row(
                s,
                "命令",
                Some("调试适配器可执行文件（默认 gdb）"),
                input_control(&self.debug.command, "调试适配器命令", s),
            ),
            field_row(
                s,
                "参数",
                Some("启动适配器的参数，例如 --interpreter=dap"),
                input_control(&self.debug.args, "调试适配器参数", s),
            ),
            field_row(
                s,
                "环境变量",
                Some("多个键值对用分号分隔，例如 KEY=VALUE; KEY2=VALUE2"),
                input_control(&self.debug.env, "调试适配器环境变量", s),
            ),
        ];
        div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(group_card(
                s,
                "DAP 适配器",
                Some("工程设置 debug.adapter；保存后写入工程设置并重置当前调试会话。"),
                rows,
                None,
            ))
            .child(group_card(
                s,
                "DAP 会话说明",
                None,
                vec![paragraph(
                    s,
                    "产品默认使用 gdb --interpreter=dap，通过标准输入输出与适配器交换 DAP 消息。环境变量 KEYIDE_DAP_SERVER 设置时仅覆盖命令；断点行号持久化在工程设置 debug.breakpoints。",
                )],
                None,
            ))
            .into_any_element()
    }

    pub(super) fn test_page(&self, s: &Settings) -> AnyElement {
        let rows = vec![
            field_row(
                s,
                "名称",
                Some("测试命令显示名，也是 Run 控制台中的测试标题"),
                input_control(&self.test.name, "测试命令名称", s),
            ),
            field_row(
                s,
                "程序",
                Some("例如 python / cargo；真实启动该命令执行测试"),
                input_control(&self.test.program, "测试命令程序", s),
            ),
            field_row(
                s,
                "参数",
                Some("以空格分隔，例如 -m unittest -v"),
                input_control(&self.test.args, "测试命令参数", s),
            ),
            field_row(
                s,
                "工作目录",
                Some("留空时使用工程根目录"),
                input_control(&self.test.workdir, "测试命令工作目录", s),
            ),
        ];
        let footer = (!self.test.existed).then_some(
            "未配置测试命令时不会启用命令测试 runner；插件通过 TEST_RUNNER_EP 贡献的 runner 仍会被合并发现。",
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(group_card(
                s,
                "测试命令",
                Some("保存后写入工程设置 test.command 并重新发现测试套件；Ctrl+Shift+F10 运行全部测试。"),
                rows,
                footer,
            ))
            .into_any_element()
    }

    pub(super) fn language_servers_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let scope = self.language_servers.scope;
        let scope_rows = vec![field_row(
            s,
            "配置层级",
            Some(
                "应用级作为全局默认；工程级覆盖同名字段，未设置的字段继续继承应用级/描述符默认值。环境变量 KEYIDE_LANGUAGE_SERVER_<ID> 仍可覆盖命令。",
            ),
            div()
                .flex()
                .gap_2()
                .child(scope_tab(
                    s,
                    "settings-language-scope-application",
                    "应用级",
                    scope == SettingScope::Application,
                    SettingScope::Application,
                    cx,
                ))
                .child(scope_tab(
                    s,
                    "settings-language-scope-project",
                    "工程级",
                    scope == SettingScope::Project,
                    SettingScope::Project,
                    cx,
                ))
                .into_any_element(),
        )];

        let mut page = div()
            .id("settings-language-servers")
            .test_support()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(group_card(
                s,
                "语言服务器作用域",
                Some("language.servers typed schema：command / args / env / enabled 可分层覆盖。"),
                scope_rows,
                None,
            ));

        for entry in &self.language_servers.entries {
            let fields = entry.fields(scope);
            let health = self
                .language_runtime
                .as_ref()
                .and_then(|runtime| runtime.read(cx).server_health(&entry.id));
            let health_text = match &health {
                Some(health) => format!(
                    "{} · 命令 {} · 失败 {} 次 · 重试 {} 次",
                    health.state_label(),
                    health.command,
                    health.failures,
                    health.retries
                ),
                None => "未启动（打开对应语言文件后按需启动）".to_string(),
            };
            let logs_text = health
                .as_ref()
                .map(|health| {
                    if health.logs.is_empty() {
                        "暂无日志".to_string()
                    } else {
                        health
                            .logs
                            .iter()
                            .rev()
                            .take(4)
                            .rev()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .unwrap_or_else(|| "暂无日志".to_string());
            let toggle_id = entry.id.clone();
            let enabled_text = if fields.enabled {
                "☑ 已启用"
            } else {
                "☐ 已禁用"
            };
            let toggle = div()
                .id(SharedString::from(format!(
                    "settings-language-enabled-{}",
                    entry.id
                )))
                .aria_label(enabled_text)
                .test_support()
                .h(px(28.))
                .px_3()
                .rounded(px(6.))
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(12.))
                .text_color(s.text)
                .border_1()
                .border_color(s.input_border)
                .bg(s.input_bg)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.toggle_language_server_enabled(&toggle_id, cx);
                }))
                .child(enabled_text.to_string())
                .into_any_element();
            let restart_id = entry.id.clone();
            let can_restart = self.language_runtime.is_some() && health.is_some();
            let restart = div()
                .id(SharedString::from(format!(
                    "settings-language-restart-{}",
                    entry.id
                )))
                .aria_label("重启")
                .test_support()
                .h(px(28.))
                .px_3()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .text_color(s.text)
                .border_1()
                .border_color(s.input_border)
                .when(can_restart, |this| {
                    this.cursor_pointer().on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.restart_language_server(&restart_id, cx);
                        },
                    ))
                })
                .when(!can_restart, |this| this.opacity(0.45))
                .child("重启")
                .into_any_element();
            let health_block = div()
                .id(SharedString::from(format!(
                    "settings-language-health-{}",
                    entry.id
                )))
                .aria_label(health_text.clone())
                .test_support()
                .text_size(px(12.))
                .line_height(relative(1.45))
                .text_color(s.text_muted)
                .child(health_text)
                .into_any_element();
            let logs_block = div()
                .id(SharedString::from(format!(
                    "settings-language-logs-{}",
                    entry.id
                )))
                .aria_label(logs_text.clone())
                .test_support()
                .text_size(px(11.))
                .line_height(relative(1.45))
                .text_color(s.text_muted)
                .child(logs_text)
                .into_any_element();
            let rows = vec![
                field_row(s, "启用", None, toggle),
                field_row(
                    s,
                    "命令",
                    Some(&format!(
                        "描述符默认：{}；清空/等于默认值表示继承描述符",
                        entry.default_config.command
                    )),
                    input_control(
                        &fields.command,
                        &format!("语言服务器 {} 命令", entry.title),
                        s,
                    ),
                ),
                field_row(
                    s,
                    "参数",
                    Some("以空格分隔；留空或等于描述符默认值时继承默认参数"),
                    input_control(&fields.args, &format!("语言服务器 {} 参数", entry.title), s),
                ),
                field_row(
                    s,
                    "环境变量",
                    Some("KEY=VALUE; KEY2=VALUE2，仅本层覆盖，按键与低层合并"),
                    input_control(
                        &fields.env,
                        &format!("语言服务器 {} 环境变量", entry.title),
                        s,
                    ),
                ),
                field_row(
                    s,
                    "健康状态",
                    Some("健康快照与最近日志来自当前工程运行中的语言服务；可手动重启单个服务器。"),
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(health_block)
                        .child(logs_block)
                        .child(restart)
                        .into_any_element(),
                ),
            ];
            let card_description = format!(
                "关联语言：{}；编辑当前作用域下的服务器覆盖，健康/日志始终反映实时运行状态。",
                entry.language_id
            );
            page = page.child(group_card(
                s,
                &format!("{}（{}）", entry.title, entry.id),
                Some(card_description.as_str()),
                rows,
                None,
            ));
        }
        page.into_any_element()
    }

    pub(super) fn plugin_page(
        &self,
        s: &Settings,
        node: &TreeNode,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let plugin = node.plugin.as_deref().unwrap_or("unknown");
        let page_id = node.id.trim_start_matches("plugin:");
        let mut rows: Vec<AnyElement> = vec![paragraph(
            s,
            &format!("插件：{plugin}　页面 id：{page_id}　（Configurable 由平台设置页契约提供）"),
        )];
        let field_count = self.plugin_pages.field_count(page_id);
        if field_count == 0 {
            rows.push(paragraph(
                s,
                "该设置页未声明字段；页面标题/说明/搜索关键词与校验/重置钩子来自 SETTINGS_PAGE_EP。",
            ));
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
            let control: AnyElement = match field.kind {
                SettingsFieldKind::Text | SettingsFieldKind::Integer => {
                    if let Some(input) = input {
                        Input::new(input)
                            .aria_label(format!("{label}（{key}）"))
                            .focus_bordered(false)
                            .w_full()
                            .text_size(px(13.))
                            .bg(s.input_bg)
                            .border_color(s.input_border)
                            .text_color(s.text)
                            .rounded(px(6.))
                            .into_any_element()
                    } else {
                        paragraph(s, "（缺少输入控件）")
                    }
                }
                SettingsFieldKind::Boolean => {
                    let page_id_click = page_id.to_string();
                    let state_label = if boolean { "已启用" } else { "未启用" };
                    div()
                        .id(SharedString::from(format!(
                            "settings-plugin-{page_id}-field-{key}"
                        )))
                        .aria_label(format!("{label}：{state_label}"))
                        .test_support()
                        .h(px(24.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if boolean { s.link } else { s.border })
                        .bg(if boolean { s.content_bg } else { s.input_bg })
                        .text_size(px(12.))
                        .text_color(s.text)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.toggle_plugin_bool(&page_id_click, index, cx);
                        }))
                        .child(state_label)
                        .into_any_element()
                }
                SettingsFieldKind::Choice(choices) => {
                    let mut group = div().flex().items_center().gap_1().flex_wrap();
                    for option in choices {
                        let selected = *option == choice;
                        let page_id_click = page_id.to_string();
                        let choice_value = (*option).to_string();
                        group = group.child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-plugin-choice-{page_id}-{key}-{option}"
                                )))
                                .aria_label(*option)
                                .test_support()
                                .h(px(24.))
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if selected { s.link } else { s.border })
                                .bg(if selected { s.content_bg } else { s.input_bg })
                                .text_size(px(12.))
                                .text_color(s.text)
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.choose_plugin_choice(
                                        &page_id_click,
                                        index,
                                        choice_value.clone(),
                                        cx,
                                    );
                                }))
                                .child(*option),
                        );
                    }
                    group.into_any_element()
                }
            };
            rows.push(field_row(s, &label, description.as_deref(), control));
        }
        let mut page = div().flex().flex_col().gap_4().w_full().child(group_card(
            s,
            &node.title,
            Some(node.description.as_str()),
            rows,
            None,
        ));
        if self
            .plugin_pages
            .page(page_id)
            .is_some_and(|page| page.reset.is_some())
        {
            let page_id_click = page_id.to_string();
            page = page.child(
                div()
                    .id(SharedString::from(format!(
                        "settings-plugin-reset-{page_id}"
                    )))
                    .aria_label("重置")
                    .test_support()
                    .h(px(24.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.border)
                    .bg(s.sidebar_bg)
                    .text_size(px(12.))
                    .text_color(s.text)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.reset_plugin_page(&page_id_click, window, cx);
                    }))
                    .child("重置"),
            );
        }
        page.into_any_element()
    }
}

pub(super) fn group_card(
    s: &Settings,
    title: &str,
    description: Option<&str>,
    rows: Vec<AnyElement>,
    footer: Option<&str>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .p_4()
        .rounded(px(8.))
        .bg(s.sidebar_bg)
        .border_1()
        .border_color(s.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(title.to_string()),
                )
                .when_some(description, |this, text| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .line_height(relative(1.45))
                            .text_color(s.text_muted)
                            .child(text.to_string()),
                    )
                }),
        )
        .children(rows)
        .when_some(footer, |this, text| {
            this.child(
                div()
                    .text_size(px(12.))
                    .line_height(relative(1.45))
                    .text_color(s.text_muted)
                    .child(text.to_string()),
            )
        })
        .into_any_element()
}

pub(super) fn field_row(
    s: &Settings,
    label: &str,
    description: Option<&str>,
    control: AnyElement,
) -> AnyElement {
    div()
        .flex()
        .w_full()
        .items_start()
        .justify_between()
        .gap_6()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(s.text)
                        .child(label.to_string()),
                )
                .when_some(description, |this, text| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .line_height(relative(1.45))
                            .text_color(s.text_muted)
                            .child(text.to_string()),
                    )
                }),
        )
        .child(div().w(px(360.)).flex_none().child(control))
        .into_any_element()
}

fn scope_tab(
    s: &Settings,
    id: &str,
    label: &str,
    selected: bool,
    scope: SettingScope,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    div()
        .id(SharedString::from(id.to_string()))
        .aria_label(label.to_string())
        .test_support()
        .h(px(28.))
        .px_3()
        .rounded(px(6.))
        .flex()
        .items_center()
        .text_size(px(12.))
        .text_color(if selected {
            s.accent_foreground
        } else {
            s.text
        })
        .bg(if selected {
            s.accent
        } else {
            gpui_kit::Hsla::transparent_black()
        })
        .border_1()
        .border_color(if selected { s.accent } else { s.input_border })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.set_language_servers_scope(scope, cx);
        }))
        .child(label.to_string())
        .into_any_element()
}

fn input_control(field: &TextField, label: &str, s: &Settings) -> AnyElement {
    Input::new(&field.input)
        .aria_label(label.to_string())
        .focus_bordered(false)
        .w_full()
        .text_size(px(13.))
        .bg(s.input_bg)
        .border_color(s.input_border)
        .text_color(s.text)
        .rounded(px(6.))
        .into_any_element()
}

pub(super) fn paragraph(s: &Settings, text: &str) -> AnyElement {
    div()
        .text_size(px(12.))
        .line_height(relative(1.55))
        .text_color(s.text_muted)
        .child(text.to_string())
        .into_any_element()
}
