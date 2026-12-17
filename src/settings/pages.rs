//! 设置页内容渲染（P6.2）：页头、分组卡片、表单行与内置/插件页面正文。

use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, IconName, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, px, relative,
};

use super::drafts::TextField;
use super::{PageEntry, SettingsView};
use crate::theme::Settings;

impl SettingsView {
    pub(super) fn render_content(
        &self,
        s: &Settings,
        page: Option<&PageEntry>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(page) = page else {
            return div()
                .id("settings-content")
                .test_support()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .text_color(s.text_muted)
                .child("没有匹配的设置页，请调整搜索关键字。")
                .into_any_element();
        };
        let body: AnyElement = match page.id.as_str() {
            "run" => self.run_page(s),
            "debug" => self.debug_page(s),
            "test" => self.test_page(s),
            id if id.starts_with("plugin:") => self.plugin_page(s, page),
            _ => div().into_any_element(),
        };
        div()
            .id("settings-content")
            .test_support()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(header(s, page, cx))
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.))
                    .pb_6()
                    .child(div().flex().flex_col().gap_4().w_full().child(body)),
            )
            .into_any_element()
    }

    fn run_page(&self, s: &Settings) -> AnyElement {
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
            .child(group_card(
                s,
                "活动运行配置",
                Some("编辑当前活动运行配置；保存后立即刷新 RunRuntime 并写入工程设置 run.configurations。"),
                rows,
                footer,
            ))
            .into_any_element()
    }

    fn debug_page(&self, s: &Settings) -> AnyElement {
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

    fn test_page(&self, s: &Settings) -> AnyElement {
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
        let footer = (!self.test.existed)
            .then_some("未配置测试命令时不会启用命令测试 runner；插件通过 TEST_RUNNER_EP 贡献的 runner 仍会被合并发现。");
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(group_card(
                s,
                "测试命令",
                Some("保存后写入工程设置 test.command 并重新发现测试套件；Ctrl+Shift+F10 运行全部测试。"),
                rows,
                footer,
            ))
            .into_any_element()
    }

    fn plugin_page(&self, s: &Settings, page: &PageEntry) -> AnyElement {
        let plugin = page.plugin.unwrap_or("unknown");
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(group_card(
                s,
                &page.title,
                Some("此页面由插件通过 SETTINGS_PAGE_EP 贡献。"),
                vec![
                    paragraph(
                        s,
                        &format!(
                            "插件：{plugin}　页面 id：{}　（元数据由设置页扩展点提供）",
                            page.id.trim_start_matches("plugin:")
                        ),
                    ),
                    paragraph(
                        s,
                        "设置对话框已消费 SETTINGS_PAGE_EP 并展示插件页面列表；当前页面展示扩展点元数据，具体控件由插件后续切片贡献。",
                    ),
                ],
                None,
            ))
            .into_any_element()
    }
}

fn header(s: &Settings, page: &PageEntry, cx: &mut Context<SettingsView>) -> AnyElement {
    div()
        .id("settings-page-header")
        .flex_none()
        .px(px(24.))
        .pt(px(18.))
        .pb(px(12.))
        .flex()
        .items_start()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(s.text_muted)
                        .child(page.section),
                )
                .child(
                    div()
                        .id("settings-title")
                        .aria_label(page.title.clone())
                        .test_support()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(page.title.clone()),
                ),
        )
        .child(
            div()
                .id("settings-close")
                .aria_label("关闭设置")
                .test_support()
                .w(px(28.))
                .h(px(28.))
                .flex_none()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(s.row_hover_bg))
                .on_click(cx.listener(|_, _: &ClickEvent, window: &mut Window, cx| {
                    window.close_dialog(cx);
                }))
                .child(Icon::new(IconName::Close).size(px(16.)).text_color(s.icon)),
        )
        .into_any_element()
}

fn group_card(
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

fn field_row(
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

fn paragraph(s: &Settings, text: &str) -> AnyElement {
    div()
        .text_size(px(12.))
        .line_height(relative(1.55))
        .text_color(s.text_muted)
        .child(text.to_string())
        .into_any_element()
}
