use super::*;
use crate::action::ActionId;
use gpui_kit::AppContext as _;
use gpui_kit::base::IndexPath;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{Entity, TestAppContext};
use keyide_platform::search::SearchAction;

/// 全量装配 + 开一扇只渲染 `Palette` 的测试窗。生产入口是 `Workspace`，这些契约只要
/// "面板在一扇真窗里画过一帧"。
fn open_palette(cx: &mut TestAppContext) -> (Entity<Palette>, &mut gpui_kit::VisualTestContext) {
    cx.update(crate::app::init);
    cx.add_window_view(Palette::new)
}

#[gpui_kit::test]
fn empty_query_lists_every_candidate_with_the_first_hit_on_top(cx: &mut TestAppContext) {
    // 空查询下每条候选至少进"前缀"档（`search::rank` 对空模式恒 >=2），故面板起步就是
    // 全量：29 条的逐条计数见 search.rs 的
    // `candidates_flatten_the_action_search_tree_with_first_wins_dedup`（12·1 钉死）。
    // 首行标题逐字取自 `src/plugins/vcs_github.rs:22` 的 `title`；九条 Activate* 全是
    // Live（weight 0 档排在最前），其标题首字按码点 拉(U+62C9) 最小——提(U+63D0)、
    // 构(U+6784)、目(U+76EE)、终(U+7EC8)、结(U+7ED3)、通(U+901A)、问(U+95EE)、项(U+9879)
    // 都在它后面，所以"拉取请求"排第一。
    let (palette, cx) = open_palette(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            palette.read(cx).matched_count(cx),
            crate::action::search::LIMIT,
            "空查询命中全部候选但面板上限 {} 条",
            crate::action::search::LIMIT
        );
        let first = window.find(IndexPath::new(0).section(0));
        // P8.4：Live 占位工具窗「Python 控制台」以拉丁字母 P 开头，码点小于中文标题，排最前。
        assert_eq!(first.label(), Some("Python 控制台"));
        // None 即未禁用：kit 的快照取的是 accesskit 的 Disabled 位
        // （`test_support.rs:534` 的 `is_disabled().then_some(true)`），不禁用就不写位。
        assert_eq!(first.disabled(), None, "Live 候选整行可点");
    });
}

#[gpui_kit::test]
fn a_stub_candidate_comes_in_disabled(cx: &mut TestAppContext) {
    // "退出"只命中 Exit 一条（其余候选的标题与组名都不含这两字）。期望串逐字取自
    // `src/action/catalog.rs` 的 `("Exit", "退出(X)", MENU_SEARCH)`；Stub 行整行禁用。
    let (palette, cx) = open_palette(cx);
    cx.update(|window, cx| {
        palette.update(cx, |palette, cx| palette.set_query("退出", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(palette.read(cx).matched_count(cx), 1);
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(first.label(), Some("退出(X)"));
        assert_eq!(first.disabled(), Some(true), "Stub 候选整行禁用");
    });
}

#[gpui_kit::test]
fn action_for_hands_out_live_actions_only(cx: &mut TestAppContext) {
    // Kind 契约在面板这侧的读法：Live 发真动作、Stub 发不出，不拿 `Unimplemented`
    // 顶替——那会把"按了没反应"伪装成"执行了一个占位动作"。
    let (palette, cx) = open_palette(cx);
    cx.update(|_, cx| {
        let live = palette
            .read(cx)
            .action_for(&ActionId::new("ActivateTerminalToolWindow"), cx);
        assert!(live.is_some(), "Activate* 是 Live，给得出动作");
        let open = palette.read(cx).action_for(&ActionId::new("OpenFile"), cx);
        assert!(open.is_some(), "OpenFile P2 起是 Live，发 OpenFolderAction");
        let stub = palette.read(cx).action_for(&ActionId::new("Exit"), cx);
        assert!(stub.is_none(), "Stub 不发 Unimplemented");
        let absent = palette
            .read(cx)
            .action_for(&ActionId::new("NoSuchAction"), cx);
        assert!(absent.is_none(), "没登记的 id 更发不出");
    });
}

#[gpui_kit::test]
fn a_query_change_rerenders_the_rows(cx: &mut TestAppContext) {
    // 查询只该改行集："终端"恰好命中一条——`src/plugins/terminal.rs:18` 的 title 逐字
    // 就叫"终端"，其余 28 条的标题与组名都不含该串；"/" 走 IDEA 命令模式，
    // 空命令查询列出全部可用动作（单 contributor 上限 30）。
    let (palette, cx) = open_palette(cx);
    cx.update(|window, cx| {
        palette.update(cx, |palette, cx| palette.set_query("终端", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(palette.read(cx).matched_count(cx), 1);
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(first.label(), Some("终端"));
        // None 即未禁用（kit 快照只记 accesskit 的 Disabled 位，见上一条测试）。
        assert_eq!(first.disabled(), None);
    });
    cx.update(|window, cx| {
        palette.update(cx, |palette, cx| palette.set_query("/", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            palette.read(cx).matched_count(cx),
            crate::action::search::LIMIT,
            "/ 进入命令模式，列出动作"
        );
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(first.label(), Some("Python 控制台"));
    });
}

fn temp_project(tag: &str) -> std::path::PathBuf {
    let base = std::env::temp_dir().join(format!(
        "keyide-palette-everywhere-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("project");
    std::fs::create_dir_all(root.join("src")).expect("建工程目录");
    std::fs::write(
        root.join("src/main.rs"),
        "fn main() {\n    let secret_word = 1;\n    println!(\"{}\", secret_word);\n}\n",
    )
    .expect("写 main.rs");
    std::fs::write(root.join("README.md"), "project notes\n").expect("写 README");
    base
}

#[gpui_kit::test]
fn folder_palette_aggregates_contributors_and_opens_text_symbol_file_and_settings(
    cx: &mut TestAppContext,
) {
    let base = temp_project("activate");
    let root = base.join("project");
    let config = base.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let canonical_root = project.root().expect("工程根").to_path_buf();
    let main_path = canonical_root.join("src/main.rs");
    let (palette, cx) = cx.add_window_view(Palette::new);

    // 文本命中 → OpenFile(line) 打开文件并跳到命中行。
    cx.update(|window, cx| {
        palette.update(cx, |palette, cx| {
            palette.set_query("secret_word", window, cx)
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("secret_word", cx);
        assert!(!hits.is_empty(), "全文搜索应命中 secret_word");
        assert_eq!(
            palette.read(cx).matched_count(cx),
            hits.len(),
            "面板行数等于统一搜索结果数"
        );
        let text_hit = hits
            .into_iter()
            .find(|hit| {
                matches!(
                    &hit.action,
                    PaletteAction::Search(SearchAction::OpenFile { line: Some(_), .. })
                )
            })
            .expect("文本结果带行号动作");
        Palette::activate_hit(text_hit, window, cx);
    });
    cx.run_until_parked();
    let editor = cx.update(|_, cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
    cx.read(|cx| {
        let session = editor.read(cx);
        let tab = session.active_tab().expect("文本结果应打开标签");
        assert_eq!(tab.path(), main_path.as_path());
        let expected_line_start = std::fs::read_to_string(&main_path)
            .expect("读 main.rs")
            .find("    let secret_word")
            .expect("第二行起点");
        assert_eq!(
            tab.editor().read(cx).selected_range().start,
            expected_line_start,
            "文本结果应把光标定位到命中行起点"
        );
    });

    // 符号命中 → OpenFile(range) 选中符号名。
    cx.update(|window, cx| {
        let hits = palette.read(cx).hits("main", cx);
        assert!(
            hits.iter().any(|hit| matches!(
                &hit.action,
                PaletteAction::Search(SearchAction::OpenFile { range: Some(_), .. })
            )),
            "符号类别应返回带选区的打开文件动作"
        );
        assert!(
            hits.iter().any(|hit| matches!(
                &hit.action,
                PaletteAction::Search(SearchAction::OpenFile {
                    line: None,
                    range: None,
                    ..
                })
            )),
            "文件类别应返回打开文件动作"
        );
        let symbol_hit = hits
            .into_iter()
            .find(|hit| {
                matches!(
                    &hit.action,
                    PaletteAction::Search(SearchAction::OpenFile { range: Some(_), .. })
                )
            })
            .expect("符号命中");
        Palette::activate_hit(symbol_hit, window, cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let session = editor.read(cx);
        let tab = session.active_tab().expect("符号标签");
        assert_eq!(tab.path(), main_path.as_path());
        let text = tab.text();
        let selected = tab.editor().read(cx).selected_range();
        assert_eq!(&text[selected.clone()], "main", "符号结果选中符号名");
    });

    // 文件命中 → 打开另一文件。
    cx.update(|window, cx| {
        let hits = palette.read(cx).hits("README", cx);
        let file_hit = hits
            .into_iter()
            .find(|hit| {
                matches!(
                    &hit.action,
                    PaletteAction::Search(SearchAction::OpenFile {
                        line: None,
                        range: None,
                        ..
                    })
                )
            })
            .expect("文件命中");
        Palette::activate_hit(file_hit, window, cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let session = editor.read(cx);
        assert_eq!(
            session.active_tab().expect("文件标签").path(),
            canonical_root.join("README.md")
        );
    });

    // 设置命中 → 打开设置窗口并定位到「终端」页面。
    cx.update(|window, cx| {
        let hits = palette.read(cx).hits("终端", cx);
        let settings_hit = hits
            .into_iter()
            .find(|hit| {
                matches!(
                    &hit.action,
                    PaletteAction::Search(SearchAction::OpenSettings { .. })
                )
            })
            .expect("设置类别命中终端页面");
        Palette::activate_hit(settings_hit, window, cx);
    });
    cx.run_until_parked();
    let mut settings_checked = false;
    for handle in cx.windows() {
        let _ = cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            if window.try_find("settings-window-title").is_some() {
                settings_checked = true;
                assert_eq!(window.find("settings-title").label(), Some("终端"));
            }
        });
    }
    assert!(settings_checked, "设置结果应打开设置窗口并选中页面");
    std::fs::remove_dir_all(&base).ok();
}

struct PaletteSearchPlugin;

impl keyide_platform::plugin::Plugin for PaletteSearchPlugin {
    fn descriptor(&self) -> keyide_platform::plugin::PluginDescriptor {
        keyide_platform::plugin::PluginDescriptor::new(
            "test.palette-search",
            "Palette Search Plugin",
            "1.0",
        )
    }

    fn contribute(&self, host: &mut keyide_platform::plugin::PluginHost<'_>) {
        struct PluginContributor;
        impl keyide_platform::search::SearchEverywhereContributor for PluginContributor {
            fn descriptor(&self) -> keyide_platform::search::SearchContributorDescriptor {
                keyide_platform::search::SearchContributorDescriptor::new(
                    "plugin-category",
                    "插件类别",
                )
            }

            fn search(
                &self,
                request: &keyide_platform::search::SearchRequest<'_>,
            ) -> Vec<keyide_platform::search::SearchResult> {
                if !request.query.to_lowercase().contains("frob") {
                    return Vec::new();
                }
                vec![
                    keyide_platform::search::SearchResult::new("frob", "Frobnicate 插件项")
                        .highlighted_for(request.query),
                ]
            }
        }
        keyide_platform::search::contribute(host, Box::new(PluginContributor));
    }
}

#[gpui_kit::test]
fn folder_palette_shows_plugin_contributed_search_category(cx: &mut TestAppContext) {
    let base = temp_project("plugin-category");
    let root = base.join("project");
    let config = base.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[&PaletteSearchPlugin])
            .expect("装入文件夹工程与插件");
    });
    cx.run_until_parked();
    let (palette, cx) = cx.add_window_view(Palette::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        palette.update(cx, |palette, cx| palette.set_query("frob", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(palette.read(cx).matched_count(cx), 1);
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(first.label(), Some("Frobnicate 插件项"));
        assert_eq!(first.disabled(), None);
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn a_group_name_only_hit_keeps_every_row_visible(cx: &mut TestAppContext) {
    // 组名命中是 `.filterable(false)` 的钉子："窗口"不打中任何标题——九条 Activate* 的
    // 标题与其余 20 条候选的标题都不含该串，只打中组名"窗口(W)"（catalog.rs:238 的
    // WindowMenu 标题）。库的内置过滤按标题 contains 挑行（kit `state.rs:383-391` 的
    // `item_matches` → `matches_lowercase`，:416 开关缺省为 true），开着就会把九条整行
    // 滤掉、`matched_count` 掉到 0——删掉 palette.rs 的 `.filterable(false)` 本条即红。
    // 排序理由同首条测试：九条全在 degree 2 / weight 0 / mode Group 档，文本腿按码点
    // 拉(U+62C9) 最小，所以首行还是"拉取请求"。
    let (palette, cx) = open_palette(cx);
    cx.update(|window, cx| {
        palette.update(cx, |palette, cx| palette.set_query("窗口", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        // 真实目录里除窗口组 16 条外还有 11 条标题含「窗口」的动作（工具窗口/活动工具窗口等）。
        assert_eq!(palette.read(cx).matched_count(cx), 27);
        let found = window.find(IndexPath::new(11).section(0));
        assert_eq!(found.label(), Some("Python 控制台"));
    });
}

#[gpui_kit::test]
fn search_everywhere_tabs_filter_like_idea(cx: &mut TestAppContext) {
    let base = temp_project("idea-tabs");
    let root = base.join("project");
    let config = base.join("config");
    std::fs::write(
        root.join("src/widget.rs"),
        "struct Widget {}\nfn helper() {}\n",
    )
    .unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
    });
    cx.run_until_parked();
    let (palette, cx) = cx.add_window_view(Palette::new);

    cx.update(|window, cx| {
        window.render_frame(cx);
        palette.update(cx, |palette, cx| palette.set_query("Widget", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("Widget", cx);
        assert!(
            hits.iter()
                .any(|hit| hit.title == "Widget" && hit.kind == PaletteHitKind::Class),
            "All tab should include class-like symbols: {hits:?}"
        );
        assert!(
            hits.iter()
                .any(|hit| hit.title == "widget.rs" && hit.kind == PaletteHitKind::File),
            "All tab should include files: {hits:?}"
        );
        window.click("search-everywhere-tab-classes", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(palette.read(cx).tab(), SearchEverywhereTab::Classes);
        let hits = palette.read(cx).hits("Widget", cx);
        assert_eq!(
            hits.iter()
                .map(|hit| (hit.title.as_ref(), hit.kind))
                .collect::<Vec<_>>(),
            vec![("Widget", PaletteHitKind::Class)],
            "Classes tab keeps only class-like symbols"
        );
        palette.update(cx, |palette, cx| palette.set_query("main", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            palette.read(cx).matched_count(cx),
            0,
            "function symbols are not in Classes"
        );
        window.click("search-everywhere-tab-symbols", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("main", cx);
        assert!(
            hits.iter()
                .any(|hit| hit.title == "main" && hit.kind == PaletteHitKind::Symbol),
            "Symbols tab includes functions: {hits:?}"
        );
        assert!(hits.iter().all(|hit| hit.kind == PaletteHitKind::Symbol));
        window.click("search-everywhere-tab-files", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("main", cx);
        assert!(
            hits.iter()
                .any(|hit| hit.title == "main.rs" && hit.kind == PaletteHitKind::File),
            "Files tab includes files: {hits:?}"
        );
        assert!(hits.iter().all(|hit| hit.kind == PaletteHitKind::File));
        window.click("search-everywhere-tab-actions", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        palette.update(cx, |palette, cx| palette.set_query("终端", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("终端", cx);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title.as_ref(), "终端");
        assert_eq!(hits[0].kind, PaletteHitKind::Action);
        window.click("search-everywhere-tab-text", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        palette.update(cx, |palette, cx| {
            palette.set_query("secret_word", window, cx)
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("secret_word", cx);
        assert!(
            hits.iter().all(|hit| hit.kind == PaletteHitKind::Text),
            "Text tab keeps only text hits: {hits:?}"
        );
        assert!(!hits.is_empty(), "text index should find secret_word");
        window.click("search-everywhere-tab-all", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(palette.read(cx).tab(), SearchEverywhereTab::All);
        palette.update(cx, |palette, cx| palette.set_query("/终端", window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("/终端", cx);
        assert_eq!(hits.len(), 1, "slash enters command mode: {hits:?}");
        assert_eq!(hits[0].kind, PaletteHitKind::Action);
        assert_eq!(hits[0].title.as_ref(), "终端");
        let plain = palette.read(cx).hits("终端", cx);
        assert!(
            plain.iter().all(|hit| hit.kind != PaletteHitKind::Action),
            "plain All query must search files/symbols/text/settings, not commands: {plain:?}"
        );
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn search_everywhere_empty_query_shows_recent_files_and_tab_cycles(cx: &mut TestAppContext) {
    let base = temp_project("idea-recent");
    let root = base.join("project");
    let config = base.join("config");
    let alpha = root.join("alpha.txt");
    let beta = root.join("beta.txt");
    std::fs::write(&alpha, "alpha\n").unwrap();
    std::fs::write(&beta, "beta\n").unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
    let (palette, cx) = cx.add_window_view(Palette::new);
    cx.update(|window, cx| {
        editor.update(cx, |session, cx| {
            session
                .open_file(&beta, &vfs, window, cx)
                .expect("open beta");
            session
                .open_file(&alpha, &vfs, window, cx)
                .expect("open alpha");
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let hits = palette.read(cx).hits("", cx);
        assert_eq!(
            hits.iter()
                .map(|hit| hit.title.as_ref())
                .collect::<Vec<_>>(),
            vec!["alpha.txt", "beta.txt"],
            "empty All tab lists recent files newest first"
        );
        assert!(hits.iter().all(|hit| hit.kind == PaletteHitKind::File));
        assert_eq!(hits[0].subtitle.as_ref(), ".");
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(first.label(), Some("alpha.txt"));
        palette.update(cx, |palette, cx| palette.focus(window, cx));
        window.render_frame(cx);
    });
    cx.simulate_keystrokes("tab");
    assert_eq!(
        cx.update(|_, cx| palette.read(cx).tab()),
        SearchEverywhereTab::Classes
    );
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(
        cx.update(|_, cx| palette.read(cx).tab()),
        SearchEverywhereTab::All
    );
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn search_everywhere_include_non_project_finds_open_external_documents(cx: &mut TestAppContext) {
    let base = temp_project("idea-non-project");
    let root = base.join("project");
    let config = base.join("config");
    let external = base.join("outside_special.rs");
    std::fs::write(&external, "fn outside_special() {}\n").unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    project.documents().open(&external).expect("打开外部文档");
    let (palette, cx) = cx.add_window_view(Palette::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        palette.update(cx, |palette, cx| {
            palette.set_query("outside_special", window, cx)
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            palette
                .read(cx)
                .hits("outside_special", cx)
                .iter()
                .all(|hit| hit.title != "outside_special.rs"),
            "external open document must be hidden while non-project is off"
        );
        window.click("search-everywhere-include-non-project", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(palette.read(cx).include_non_project());
        let hits = palette.read(cx).hits("outside_special", cx);
        assert!(
            hits.iter().any(|hit| hit.title == "outside_special.rs"
                && matches!(
                    &hit.action,
                    PaletteAction::Search(SearchAction::OpenFile { path, .. }) if path == &external
                )),
            "include non-project should surface the external open document: {hits:?}"
        );
    });
    std::fs::remove_dir_all(&base).ok();
}
