//! 中心编辑区表面：标签条 chip、行号 gutter、代码文本、光标行高亮（切片 8c）。
//!
//! 内容区走 gpui-kit `Editor`（选型 1 路线 B）；标签条按无损实测自绘圆角 chip，
//! 不用库 `TabBar`——库的标签形态对不上"浮起 chip + 1px 描边 + 上下留白"（spec §3）。
//! 几何与颜色全部来自 [`crate::theme::Editor`] 令牌；样例行取自参考图 main.rs 的静态
//! 抄录（底部两行按裁定合写一行，见 [`SAMPLE_SOURCE`] 注释）。光标钉在第 9 行
//! （0-based 第 8 行）靠的是机制而不是 readonly：落点走无焦点的 `set_selected_range`，
//! 指针被内容区的 occlude 遮罩挡在 `Input` 之外，编辑器被 Tab 抢到的焦点当场弹回
//! （见 render 的一次性建状态）；readonly 只拒文本编辑，挡不住焦点/选区/光标移动。
//! 焦点两态/编辑/多标签都不在本切片（spec §5）。

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
#[cfg(test)]
use gpui_kit::component::input::Position;
use gpui_kit::component::input::{Editor as KitEditor, EditorState, GutterStyle};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    Styled as _, Subscription, Window, div, px,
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

/// [`SAMPLE_SOURCE`] 第 [`CARET_ROW`] 行行首的字节偏移。无焦点落点
/// （`EditorState::set_selected_range`）吃的是 UTF-8 偏移，不是行列。
fn caret_offset() -> usize {
    SAMPLE_SOURCE
        .split_inclusive('\n')
        .take(CARET_ROW as usize)
        .map(str::len)
        .sum()
}

/// 静态样例：无损参考图里编辑区的 main.rs（17 行、两处空行；code-vision 提示行不在内，
/// spec §6 D5）。不是逐字节照抄：参考样例行 15 的 `})` 与 `.detach_and_log_err(cx);`
/// 按裁定合写为一行，凑成 17 行契约（索引 8 的光标行是空行），比对抓图时别当缺行。
/// 与当前 `src/main.rs` 有意不同——那是工作树，这是参照照片。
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
    /// 焦点守卫的订阅，随面板存活：编辑器句柄一旦被聚焦就弹回面板句柄。
    /// 丢了订阅等于解锁，所以必须挂在面板上而不是就地丢弃。
    _focus_guard: Option<Subscription>,
}

impl EditorPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            state: None,
            _focus_guard: None,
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
        // `header` 后面还要用，而 `get_or_insert_with` 闭包要独占 `cx`，先克隆脱开借用。
        let header = theme::header(cx).clone();
        let kit = cx.theme().clone();
        let editor = theme::editor(cx).clone(); // 后面闭包要按值拿令牌，克隆脱开 `cx` 借用。
        let state = self.state.get_or_insert_with(|| {
            let value = SharedString::from(SAMPLE_SOURCE);
            let entity = cx.new(|cx| {
                EditorState::new(window, cx)
                    .default_value(value)
                    .line_number(true)
                    // 默认开折叠：折叠 hitbox 会把 gutter 撑宽，实测行号区里没有折叠控件。
                    .folding(false)
            });
            // 光标钉到样例第 9 行，且必须走无焦点路径：`set_cursor_position` 会顺带
            // focus 编辑器并起闪动光标（gpui-kit state.rs:1864-1881），而 readonly 只
            // 拒文本编辑，不挡焦点/选区/光标移动（state.rs:1613-1619）。这里改走
            // `set_selected_range`（空区间折叠成光标）→ `move_to`（movement.rs:66-90
            // 不 focus）。光标行带未聚焦也照画（mode.rs:90：
            // `active_line_only_when_focused` 默认 false）。
            entity.update(cx, |state, cx| {
                let offset = caret_offset();
                state.set_selected_range(offset..offset, cx)
            });
            // Tab 兜锁：库把编辑器句柄建成 tab_stop(true)（state.rs:1032），Root 又绑
            // 了 Tab→focus_next（root.rs:43-44 与 :270-275），键盘遍历能把焦点送进
            // 编辑器。`on_focus_in`（gpui window.rs:6503）在落点帧尾把焦点弹回面板
            // 句柄——dock 本来也以面板句柄为焦点落点（dock_area.rs:820/917）。
            // 不用 `.disabled(true)`：那会把编辑区配色打到 0.5 透明度
            // （element.rs:4959-4965），对拍直接毁掉。
            let panel_focus = self.focus_handle.clone();
            let editor_focus = entity.read(cx).focus_handle(cx);
            self._focus_guard = Some(window.on_focus_in(&editor_focus, cx, move |window, cx| {
                panel_focus.focus(window, cx);
            }));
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
                            // （gpui-kit/crates/component/src/input/editor.rs:164-170 的
                            // 注释承诺）；22 由 Task 3 探针验证。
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
                    .child(separator(&editor))
                    // 指针锁：绝对定位的 occlude 遮罩压在编辑器之上（库自身同款手法：
                    // nav_stack.rs:525 / resizable/mod.rs:1672）。遮罩命中框是
                    // BlockMouse（gpui div.rs 的 occlude → hit_test 截断），按下/拖拽
                    // 到不了 `Input` 的 on_mouse_down（state.rs:2988 起按下即 focus），
                    // 光标与选区因此钉死；遮罩不画任何东西，像素不受影响。
                    .child(div().absolute().inset_0().occlude()),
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
    use gpui_kit::{Rgba, size};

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

    #[gpui_kit::test]
    fn the_editor_chip_lands_on_the_measured_box(cx: &mut TestAppContext) {
        // 实测环 x503..596 × y49..76 = 94×28，距带左缘 5、距带上缘 6（spec §2.1）。
        // 带 1px 描边后外框仍是 94×28（Taffy 边框含在尺寸里）——若断出 96，说明这条假设不成立，
        // 用 w(chip_width - 2*CHIP_BORDER) 修正写法并在此注释记一笔，令牌值不动。
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let tokens = crate::theme::editor(cx).clone();
            let band = window.find(STRIP_ID).bounds();
            let chip = window.find(CHIP_ID).bounds();
            assert_eq!(f32::from(chip.size.width), f32::from(tokens.chip_width));
            assert_eq!(f32::from(chip.size.height), f32::from(tokens.chip_height));
            assert_eq!(
                f32::from(chip.origin.x - band.origin.x),
                f32::from(tokens.chip_left)
            );
            assert_eq!(
                f32::from(chip.origin.y - band.origin.y),
                f32::from(tokens.chip_margin)
            );
            // 闭合式：上下留白 6+6 + chip 28 + 下沿线 1 = 带高 41（1 是 HAIRLINE 的行数）。
            assert_eq!(
                f32::from(tokens.chip_margin) * 2.0 + f32::from(tokens.chip_height) + 1.0,
                f32::from(tokens.tab_strip_height)
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_gutter_separator_marks_the_token_column(cx: &mut TestAppContext) {
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let want = f32::from(crate::theme::editor(cx).gutter_width);
            let content = window.find(CONTENT_ID).bounds();
            let line = window.find(SEPARATOR_ID).bounds();
            assert_eq!(f32::from(line.origin.x - content.origin.x), want);
            assert_eq!(f32::from(line.size.width), 1.0);
            assert_eq!(f32::from(line.size.height), f32::from(content.size.height));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_editor_line_pitch_lands_on_the_token(cx: &mut TestAppContext) {
        // 不走 dock 夹具：`update_window` 的闭包首参是 `AnyView`（test_context.rs:94），
        // 拿不到带类型的 EditorPanel，所以照 skin.rs 夹具捕获 area 的同一手法，
        // 用宿主根视图把面板实体捕获出来再读布局探针。
        cx.update(crate::app::init);
        struct Host(Entity<EditorPanel>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }
        let facts = PanelFacts {
            name: PanelName("editor"),
            title: "编辑区",
            hint: "",
            closable: false,
        };
        let mut panel = None;
        let window = cx.open_window(size(px(900.), px(600.)), |_, cx| {
            let this = cx.new(|cx| EditorPanel::new(facts, cx));
            panel = Some(this.clone());
            Host(this)
        });
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
        })
        .unwrap();
        let pitch = cx.read(|app| {
            panel
                .expect("窗口建好后实体必须已捕获")
                .read(app)
                .state
                .clone()
                .expect("render 后 EditorState 必须已建")
                .read(app)
                .line_height()
        });
        assert_eq!(pitch.map(f32::from), Some(22.0), "行距必须落在实测 22 上");
    }

    #[gpui_kit::test]
    fn the_caret_row_survives_clicks_and_keys(cx: &mut TestAppContext) {
        // spec §5 把光标行钉死在样例第 9 行。库的 readonly 只拒文本编辑，
        // 焦点/选区/光标移动照走（state.rs:1613-1619；on_mouse_down:2988 起按下即
        // focus），所以这里走真实输入通道验证锁定：无头窗口里点击内容区、
        // 让焦点被抢进编辑器、再打方向键，光标行与焦点都必须纹丝不动。
        cx.update(crate::app::init);
        struct Host(Entity<EditorPanel>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }
        let facts = PanelFacts {
            name: PanelName("editor"),
            title: "编辑区",
            hint: "",
            closable: false,
        };
        let mut panel = None;
        let window_handle = cx.open_window(size(px(900.), px(600.)), |_, cx| {
            let this = cx.new(|cx| EditorPanel::new(facts, cx));
            panel = Some(this.clone());
            Host(this)
        });
        let handle = window_handle.into();
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        let state = cx
            .read(|app| {
                panel
                    .expect("窗口建好后实体必须已捕获")
                    .read(app)
                    .state
                    .clone()
            })
            .expect("render 后 EditorState 必须已建");
        // 焦点事件只在窗口 active 时派发（gpui window.rs:4322-4328 的路径门控），
        // 无头窗口默认 inactive；照库自身测试手法激活再跑（element.rs:7264 先例）。
        cx.update_window(handle, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let pinned = || Position {
                line: CARET_ROW,
                character: 0,
            };
            // 首帧契约：光标钉在第 9 行行首，且编辑器不持焦点（落点必须是无焦点路径，
            // 否则闪动光标与焦点态在失焦抓图里就是污染）。
            assert_eq!(state.read(cx).cursor_position(), pinned());
            assert!(
                !state.read(cx).focus_handle(cx).is_focused(window),
                "首帧不许把焦点抢进编辑器"
            );
            // 1) 内容区中心按下：occlude 遮罩挡下指针，落点与焦点都不许动。
            window.click(CONTENT_ID, cx);
            assert_eq!(
                state.read(cx).cursor_position(),
                pinned(),
                "点击内容区不许挪光标行"
            );
            assert!(
                !state.read(cx).focus_handle(cx).is_focused(window),
                "点击内容区不许聚焦编辑器"
            );
            // 2) 焦点被 Tab 遍历一类路径送进编辑器：守卫必须当场弹回，编辑器留不住焦点。
            //    直接 focus 编辑器句柄即遍历落点的等效终态（on_focus_in 不看来源）。
            state.update(cx, |state, cx| state.focus(window, cx));
            window.render_frame(cx);
            assert!(
                !state.read(cx).focus_handle(cx).is_focused(window),
                "编辑器不能持有焦点（Tab 落点必须被弹回）"
            );
            // 3) 方向键：焦点不在编辑器里就进不了输入通道，光标行必须还在第 9 行。
            window.press("down", cx);
            assert_eq!(
                state.read(cx).cursor_position(),
                pinned(),
                "方向键不许挪光标行"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_editor_surface_is_injected_into_the_highlight_theme(cx: &mut TestAppContext) {
        // open_in 走 app::init，apply_editor_surface 已经跑过；直接查全局主题快照。
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let tokens = crate::theme::editor(cx);
            let style = &gpui_kit::component::Theme::global(cx).highlight_theme.style;
            assert_eq!(
                Rgba::from(style.editor_active_line.expect("光标行色未注入")),
                Rgba::from(tokens.caret_row_bg)
            );
            assert_eq!(
                Rgba::from(style.editor_background.expect("编辑区底色未注入")),
                Rgba::from(crate::theme::header(cx).panel_background)
            );
            assert_eq!(
                Rgba::from(style.editor_foreground.expect("代码前景未注入")),
                Rgba::from(tokens.code_text)
            );
            assert_eq!(
                Rgba::from(style.editor_gutter_background.expect("行号区底色未注入")),
                Rgba::from(crate::theme::header(cx).panel_background)
            );
        })
        .unwrap();
    }
}
