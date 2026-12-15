//! 中心编辑区表面：标签条 chip、行号 gutter、代码文本、光标行高亮（切片 8c）。
//!
//! 内容区走 gpui-kit `Editor`（选型 1 路线 B）；标签条按无损实测自绘圆角 chip，
//! 不用库 `TabBar`——库的标签形态对不上"浮起 chip + 1px 描边 + 上下留白"（spec §3）。
//! 几何与颜色全部来自 [`crate::theme::Editor`] 令牌；样例行是参考图 main.rs 的静态照抄，
//! 光标钉在第 9 行（0-based 第 8 行），焦点两态/编辑/多标签都不在本切片（spec §5）。

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Editor as KitEditor, EditorState, GutterStyle, Position};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    Styled as _, Window, div, px,
};

use crate::dock::tree;
use crate::plugin::PanelFacts;
use crate::theme::{self, Editor};

/// 标签条整带。id 挂带体，测试据此断带高与 chip 的相对落点（对拍 spec §7 标签条行）。
pub const STRIP_ID: &str = "editor-tab-strip";
/// 标签条下沿 `EditorTabs.underTabsBorderColor` 那条整宽线（实测 y83 #26282C）。
pub const STRIP_LINE_ID: &str = "editor-strip-bottom-line";
/// 选中文件 chip（失焦态，spec §5 偏差 D4）。
pub const CHIP_ID: &str = "editor-tab-chip";
/// 内容包装层：gutter 分隔线横坐标相对它取（编辑区视口左缘）。
pub const CONTENT_ID: &str = "editor-content";
/// gutter 与代码区之间的 1px 竖线（实测 x560 #323438，主题零命中，测量-only）。
pub const SEPARATOR_ID: &str = "editor-gutter-separator";

/// 描边/发丝线宽 1 像素：沿用 `skin.rs:385 HAIRLINE` 的档位——绘制点单像素线，
/// 主题里没有"宽度键"（CONVENTIONS §11 的既有豁免档）。
const HAIRLINE: Pixels = px(1.);
const CHIP_BORDER: Pixels = px(1.);

/// 光标钉在样例第 9 行（0-based 行 8，空行）——参考图实测 y392..413 的带落点。
pub const CARET_ROW: u32 = 8;

/// 静态样例：无损参考图里编辑区的 main.rs（17 行、两处空行；code-vision 提示行不在内，
/// spec §6 D5）。与当前 `src/main.rs` 有意不同——那是工作树，这是参照照片。
pub const SAMPLE_SOURCE: &str = r#"mod app;
mod assets;
mod chrome;
mod dock;
mod theme;
mod workspace;

use gpui_kit::{AppContext as _, TaskExt as _, application, open_window};

fn main() {
    application().with_assets(assets::AppAssets).run(|cx: &mut App| {
        app::init(cx);
        open_window(app::window_options(), cx, |window, cx| {
            (&mut *cx).new(|cx: &mut Context<Workspace>| workspace::Workspace::new(window, cx))
        }).detach_and_log_err(cx);
    });
}"#;

pub struct EditorPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    /// `PanelFactory` 闭包只有 `&mut App`，而 `EditorState::new` 要 `&mut Window`，
    /// 所以状态推迟到首次 render 建（这是与无状态的占位面板唯一的构造差异）。
    state: Option<Entity<EditorState>>,
}

impl EditorPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            state: None,
        }
    }
}

impl EventEmitter<PanelEvent> for EditorPanel {}

impl Focusable for EditorPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for EditorPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for EditorPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn title_bar(&self, _: &App) -> bool {
        // 编辑区顶掉皮肤层的 41 高面板头带：CLion 的编辑区第一带就是标签条本身
        // （实测 y43..82 底色 #191A1C ≠ 面板头 #26282C）。skin.rs:194 据此跳过标题带。
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false // 带与行距都由本面板自己摆，不吃皮肤层 .pt_2()（同 tree.rs:210 的理由）。
    }
}

impl Render for EditorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = theme::editor(cx);
        // `header` 后面还要用，而 `get_or_insert_with` 闭包要独占 `cx`，同样先克隆脱开借用。
        let header = theme::header(cx).clone();
        let kit = cx.theme().clone();
        let editor = editor.clone(); // 后面两处闭包要按值拿令牌，先克隆脱开 `cx` 借用。
        let state = self.state.get_or_insert_with(|| {
            let value = SharedString::from(SAMPLE_SOURCE);
            let entity = cx.new(|cx| {
                EditorState::new(window, cx)
                    .default_value(value)
                    .line_number(true)
                    // 默认开折叠：折叠 hitbox 会把 gutter 撑宽，实测行号区里没有折叠控件。
                    .folding(false)
            });
            // 光标钉到样例第 9 行；`set_cursor_position` 内部会 focus 编辑器，本切片
            // 不做焦点两态（D4），失焦抓图对拍不受影响。
            entity.update(cx, |state, cx| {
                state.set_cursor_position(Position::new(CARET_ROW, 0), window, cx)
            });
            entity
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(header.panel_background)
            .child(strip(&editor, header.panel_background, header.font_size))
            .child(
                div()
                    .id(CONTENT_ID)
                    .relative()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .test_support()
                    .child(
                        KitEditor::new(state)
                            .readonly(true)
                            .bordered(false)
                            .appearance(false)
                            // 库内置 relative(1.5)×mono 字号先落，调用方样式精修覆盖它
                            // （editor.rs:164-170 的注释承诺）；22 由 Task 3 探针验证。
                            .line_height(editor.line_pitch)
                            .gutter_style(
                                GutterStyle::default()
                                    .with_gap(editor.gutter_gap)
                                    .with_line_number_color(editor.line_number_fg)
                                    .with_active_line_number_color(editor.line_number_fg_current)
                                    .with_line_number_font_family(kit.mono_font_family.clone())
                                    .with_line_number_font_size(kit.mono_font_size),
                            )
                            .size_full(),
                    )
                    .child(separator(&editor)),
            )
    }
}

/// 标签条：41 高（40 行带底 + 1 行下沿线），内含失焦态 chip。
fn strip(editor: &Editor, panel_bg: Hsla, font_size: Pixels) -> impl IntoElement {
    div()
        .id(STRIP_ID)
        .relative()
        .w_full()
        .h(editor.tab_strip_height)
        .pb(HAIRLINE)
        .bg(panel_bg)
        .test_support()
        .child(
            div()
                .id(STRIP_LINE_ID)
                .absolute()
                .left_0()
                .bottom_0()
                .w_full()
                .h(HAIRLINE)
                .bg(editor.under_tabs_border)
                .test_support(),
        )
        .child(chip(editor, font_size))
}

/// 选中文件 chip：94×28 圆角描边，固定失焦态配色（close ✕ 与焦点两态不做，spec §5）。
fn chip(editor: &Editor, font_size: Pixels) -> impl IntoElement {
    div()
        .id(CHIP_ID)
        .absolute()
        .left(editor.chip_left)
        .top(editor.chip_margin)
        .w(editor.chip_width)
        .h(editor.chip_height)
        .rounded(editor.chip_radius)
        .border(CHIP_BORDER)
        .border_color(editor.chip_border_inactive)
        .bg(editor.chip_bg_inactive)
        .test_support()
        .child(
            Icon::default()
                .data(tree::RUST_FILE)
                .with_size(editor.chip_icon_size)
                .text_color(tree::art(tree::RUST_FILE_COLOR))
                .absolute()
                .left(editor.chip_icon_offset)
                .top((editor.chip_height - editor.chip_icon_size) / 2.0),
        )
        .child(
            div()
                .absolute()
                .left(editor.chip_text_offset)
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .text_size(font_size)
                .text_color(editor.chip_foreground)
                .child("main.rs"),
        )
}

/// gutter 右缘分隔竖线：画在内容区 x = gutter_width 列，顶到底。参考图实测线只在代码行
/// 区存在（y84 起），spec §2.1 的"全高"按可视代码视口口径对拍（Task 4 容差 ±2）。
fn separator(editor: &Editor) -> impl IntoElement {
    div()
        .id(SEPARATOR_ID)
        .absolute()
        .left(editor.gutter_width)
        .top_0()
        .bottom_0()
        .w(HAIRLINE)
        .bg(editor.gutter_separator)
        .test_support()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::test_harness::open;
    use crate::plugin::PanelName;
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt;

    #[gpui_kit::test]
    fn the_editor_panel_takes_the_token_strip_band(cx: &mut TestAppContext) {
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, _cx| {
            window.render_frame(_cx);
            let want = f32::from(crate::theme::editor(_cx).tab_strip_height);
            let band = f32::from(window.find(STRIP_ID).bounds().size.height);
            assert_eq!(band, want, "标签条带高该读令牌，而不是复用面板头那档");
            // 面板头带被 title_bar=false 摘掉：编辑区顶上不应再有 panel-header。
            assert!(
                window.try_find(crate::dock::skin::HEADER_ID).is_none(),
                "编辑区还挂着皮肤层的面板头带"
            );
        })
        .unwrap();
    }

    #[test]
    fn the_sample_keeps_seventeen_lines_and_a_blank_caret_row() {
        // 参考图可见代码行共 17 行，光标行（第 9 行）是空行——对拍的绝对 y 不比，
        // 但行序必须对得上（spec §5/§7）。
        assert_eq!(SAMPLE_SOURCE.matches('\n').count(), 16);
        let lines: Vec<&str> = SAMPLE_SOURCE.split('\n').collect();
        assert_eq!(lines.len(), 17);
        assert_eq!(lines[CARET_ROW as usize], "");
    }
}
