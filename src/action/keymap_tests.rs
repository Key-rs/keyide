use super::*;
use crate::action::{ActionId, ActionRegistry, Kind};
use gpui_kit::{KeyBinding, Keystroke, ReadGlobal, TestAppContext};

#[gpui_kit::test]
fn every_binding_points_at_a_registered_live_entry(cx: &mut TestAppContext) {
    // 悬空键位 = 按下去什么也没有。spec §2 第 6 条：不许留悬空。
    // 走完整 `crate::app::init` 而不是单调 `action::install`：切片 11·4 起这三条
    // Activate* 条目由面板注册表现算，只有全装配才和真机一致。
    cx.update(crate::app::init);
    cx.read(|cx| {
        let registry = ActionRegistry::global(cx);
        for binding in bindings() {
            let entry = registry
                .entry(ActionId::new(binding.action))
                .unwrap_or_else(|| {
                    panic!(
                        "键位 {} 指向未登记的动作 {}",
                        binding.keystrokes, binding.action
                    )
                });
            assert!(
                matches!(entry.kind, Kind::Live { .. }),
                "键位 {} 指向 Stub: {}",
                binding.keystrokes,
                binding.action
            );
        }
    });
}

#[test]
fn the_table_is_exactly_those_twenty_three_slots() {
    // 这条钉的是**表本身**：二十三行键串到动作 id 的映射逐字比一遍。
    // 用例 1（`every_binding_points_at_a_registered_live_entry`）只遍历"表里每条都登记且是 Live"，
    // 表缩水成五行、或某行指错动作 id 而那个 id 恰好也活着，它都照样绿——这里补上。
    let got: Vec<(&str, &str)> = bindings()
        .iter()
        .map(|binding| (binding.keystrokes, binding.action))
        .collect();
    assert_eq!(
        got,
        [
            ("alt-1", "ActivateProjectToolWindow"),
            ("alt-7", "ActivateStructureToolWindow"),
            ("alt-f12", "ActivateTerminalToolWindow"),
            ("ctrl-w", "kit:ClosePanel"),
            ("shift-escape", "kit:ToggleZoom"),
            ("ctrl-shift-a", "GotoAction"),
            ("ctrl-s", "SaveAll"),
            ("f12", "GoToDefinition"),
            ("shift-f6", "RenameSymbolAction"),
            ("ctrl-p", "ShowParameterInfoAction"),
            ("ctrl-shift-f7", "HighlightUsagesInFileAction"),
            ("shift-f10", "RunActiveConfigAction"),
            ("ctrl-f2", "StopActiveRunAction"),
            ("shift-f9", "DebugActiveAction"),
            ("ctrl-f8", "ToggleLineBreakpointAction"),
            ("f5", "DebugContinueAction"),
            ("f8", "DebugStepOverAction"),
            ("f7", "DebugStepInAction"),
            ("shift-f8", "DebugStepOutAction"),
            ("ctrl-shift-f10", "RunTestsAction"),
            ("ctrl-alt-s", "ShowSettings"),
            ("ctrl-f9", "BuildProjectAction"),
            ("ctrl-shift-f9", "RebuildProjectAction"),
        ],
    );
}

#[test]
fn the_shift_escape_slot_belongs_to_toggle_zoom() {
    // 平台把 shift ESCAPE 给 HideActiveWindow；本片裁定让给已验收的 ToggleZoom。
    let hit: Vec<&'static str> = bindings()
        .iter()
        .filter(|binding| binding.keystrokes == "shift-escape")
        .map(|binding| binding.action)
        .collect();
    assert_eq!(hit, vec!["kit:ToggleZoom"]);
}

#[test]
fn shortcut_text_reads_the_first_matching_row() {
    // 期望串逐字从上面 bindings() 的表里数：alt-1（表 :22-25）、alt-f12（:30-33）、
    // ctrl-w（:38-41）、shift-escape（:44-47，键词 escape 按 kit 的显示约定翻 Esc）、
    // ctrl-shift-a（本轮新行）。没进表的动作给 None。
    assert_eq!(
        shortcut_text("ActivateProjectToolWindow"),
        Some("Alt+1".into())
    );
    assert_eq!(
        shortcut_text("ActivateTerminalToolWindow"),
        Some("Alt+F12".into())
    );
    assert_eq!(shortcut_text("kit:ClosePanel"), Some("Ctrl+W".into()));
    assert_eq!(shortcut_text("kit:ToggleZoom"), Some("Shift+Esc".into()));
    assert_eq!(shortcut_text("GotoAction"), Some("Ctrl+Shift+A".into()));
    assert_eq!(shortcut_text("SaveAll"), Some("Ctrl+S".into()));
    assert_eq!(shortcut_text("GoToDefinition"), Some("F12".into()));
    assert_eq!(shortcut_text("RenameSymbolAction"), Some("Shift+F6".into()));
    assert_eq!(
        shortcut_text("ShowParameterInfoAction"),
        Some("Ctrl+P".into())
    );
    assert_eq!(
        shortcut_text("HighlightUsagesInFileAction"),
        Some("Ctrl+Shift+F7".into())
    );
    assert_eq!(shortcut_text("NoSuchAction"), None, "没绑键的动作不出提示");
}

#[gpui_kit::test]
fn alt_1_resolves_to_focus_tool_window(cx: &mut TestAppContext) {
    // 表真的进了 keymap：装配完成后按 alt-1 该解析出带 project 名的 FocusToolWindow。
    // 只比类型不够（`is::<FocusToolWindow>()`）：把 alt-1 指到 ActivateStructureToolWindow，
    // 命中的仍是 FocusToolWindow 类型，画面变成"按项目键聚焦结构"而用例照绿，故 downcast 读载荷。
    cx.update(crate::app::init);
    cx.read(|cx| {
        let hits = cx.all_bindings_for_input(&[Keystroke::parse("alt-1").unwrap()]);
        let names: Vec<&'static str> = hits
            .iter()
            .filter_map(|binding| {
                binding
                    .action()
                    .as_any()
                    .downcast_ref::<crate::dock::FocusToolWindow>()
                    .map(|focus| focus.0.0)
            })
            .collect();
        assert_eq!(
            names,
            vec!["project"],
            "alt-1 命中 {} 条、其中 FocusToolWindow 的面板名是 {names:?}，期望恰为 [\"project\"]",
            hits.len()
        );
    });
}

#[gpui_kit::test]
fn shift_escape_reaches_the_keymap_without_swallowing_bare_escape(cx: &mut TestAppContext) {
    // 用例 2 只证明**表里那行字符串写对了**；真机能不能匹配上还要看 mapper，故这里补命中层：
    // `shift-escape` 的命中里必有 `ToggleZoom`——这一腿有牙齿（把表里那行的动作换掉它就红）。
    // 单独成例而不并入用例 2：后者是纯 `#[test]`，读不到装配后的 keymap；也不并入用例 4，
    // 那条只管"库绑定没被清"，职责不同。
    //
    // 后半那条裸 `escape` 断言要说清它**不是**什么：它是冒烟检查，挡不住 Windows 折键回归。
    // `all_bindings_for_input` 只经 `match_keystrokes` → `Keystroke::should_match` 过滤，
    // 而后者最后一句（`src/platform/keystroke.rs:112`，函数体 `:82-113`）要求
    // `target.inner.modifiers == self.modifiers`，且这个方法明确忽略 key context
    // （`src/keymap.rs:136` 的文档原话："without checking context"；两处均注册表 gpui-0.3.0）。
    // 于是一条 `shift-escape` 绑定无论平台怎么折键都不可能出现在裸 `escape` 的查询结果里——
    // 这一腿结构性不可失败。真要覆盖折键，得派发一个渲染出来的按键事件、看落到哪个动作，
    // 那是切片 12 连窗口一起做的事。
    cx.update(crate::app::init);
    cx.read(|cx| {
        let shifted = cx.all_bindings_for_input(&[Keystroke::parse("shift-escape").unwrap()]);
        let zoomed: usize = shifted
            .iter()
            .filter(|binding| {
                binding
                    .action()
                    .as_any()
                    .is::<gpui_kit::component::dock::ToggleZoom>()
            })
            .count();
        assert!(
            zoomed > 0,
            "shift-escape 没解析到 ToggleZoom，命中 {} 条",
            shifted.len()
        );
        let bare = cx.all_bindings_for_input(&[Keystroke::parse("escape").unwrap()]);
        assert!(
            !bare.iter().any(|binding| binding
                .action()
                .as_any()
                .is::<gpui_kit::component::dock::ToggleZoom>()),
            "裸 escape 的 {} 条命中里混进了 ToggleZoom（结构性不可能，见上面那段：\
                 这里只是冒烟检查，不是折键回归的闸门）",
            bare.len()
        );
    });
}

#[gpui_kit::test]
fn the_table_leaves_library_bindings_alone(cx: &mut TestAppContext) {
    // 明令禁止 `cx.clear_key_bindings()`：kit 在 App 层绑了 escape/left/right
    // （`crates/component/src/menu/app_menu_bar.rs:19-25`）与 input/dialog 一大批。
    // 哨兵用 escape：装配后有，再上一次本片表之后一条不少（只做增量）。
    cx.update(crate::app::init);
    cx.update(|cx| {
        let before = cx
            .all_bindings_for_input(&[Keystroke::parse("escape").unwrap()])
            .len();
        assert!(before > 0, "gpui_kit::init 之后 escape 绑定本就该在");
        // 这第二次 `install` 只在本测试内追加重复绑定（gpui 的 `add_bindings` 只 push，
        // 不去重不覆盖），生产路径 `src/app.rs:96` 全程只调一次；表里没有裸 escape，计数不受影响。
        assert!(super::install(cx).is_empty());
        let after = cx
            .all_bindings_for_input(&[Keystroke::parse("escape").unwrap()])
            .len();
        // 用等式而不是 `>=`：将来某行若落在裸 escape 上，`after > before` 也会被 `>=` 放行。
        assert_eq!(after, before, "库绑定被打掉或多加了: {before} → {after}");
    });
}

#[gpui_kit::test]
fn no_row_in_the_table_carries_a_context_predicate(cx: &mut TestAppContext) {
    // 表初版（spec §6）把五条都定成"全局键位"，而 `install` 里第三格 `context_predicate`
    // 写死 `None`（`keymap.rs:81`）。这件事今天没有任何断言守着：变异探针 P26 单跑实测——
    // 给那一格塞进一个真 predicate 之后**全仓 156 条一条不红**。库有旋钮可断，故这里补上。
    // 为什么值得钉：kit 的快捷键列自己反查显示串，走的是空 context 栈
    // （`Kbd::global_binding_for_action` → `KeyContext::default()`），一旦某行带上 context，
    // 菜单栏就会静默丢掉那一格的快捷键显示，画面看不出装配错在哪。
    // 对齐口径：`hits` 里也含 kit 自家绑定（同名动作可能有多条），按 `dyn Action::name()`
    // 与注册表里 `make()` 产出的动作名对上，筛出"自家那批"再逐行断言。
    cx.update(crate::app::init);
    cx.read(|cx| {
        let registry = ActionRegistry::global(cx);
        for binding in bindings() {
            let entry = registry
                .entry(ActionId::new(binding.action))
                .unwrap_or_else(|| panic!("表里的 {} 没登记", binding.action));
            let made = match &entry.kind {
                Kind::Live { make, .. } => make(),
                Kind::Stub => panic!("{} 不是 Live，拿不到动作名", binding.action),
            };
            let hits = cx.all_bindings_for_input(&[Keystroke::parse(binding.keystrokes).unwrap()]);
            let ours: Vec<&KeyBinding> = hits
                .iter()
                .filter(|hit| hit.action().name() == made.name())
                .collect();
            assert!(
                !ours.is_empty(),
                "键位 {} 的命中里没有一条发的是本行的动作 {}（{:?}）",
                binding.keystrokes,
                binding.action,
                made.name()
            );
            assert!(
                ours.iter().any(|hit| hit.predicate().is_none()),
                "键位 {} 指向 {} 的自家绑定全都带 context predicate——\
                     菜单栏的快捷键列会静默丢掉这一格",
                binding.keystrokes,
                binding.action
            );
        }
    });
}

#[gpui_kit::test]
fn every_row_in_the_table_reaches_the_keymap(cx: &mut TestAppContext) {
    // 整表快照钉的是"表写了什么"；"表有没有整条交给 gpui"还得看命中层。
    // 今天只有 alt-1 / shift-escape 两格有断言，静默少绑一行没人管（11·3 复审 n1，控制者已复现）。
    cx.update(crate::app::init);
    cx.read(|cx| {
        for binding in bindings() {
            let hits = cx.all_bindings_for_input(&[Keystroke::parse(binding.keystrokes).unwrap()]);
            assert!(
                !hits.is_empty(),
                "键位 {} 没进 keymap：install 是不是漏了这行",
                binding.keystrokes
            );
        }
    });
}

struct RebindPlugin {
    calls: std::rc::Rc<std::cell::Cell<u32>>,
}

impl keyide_platform::plugin::Plugin for RebindPlugin {
    fn descriptor(&self) -> keyide_platform::plugin::PluginDescriptor {
        keyide_platform::plugin::PluginDescriptor::new("rebind-plugin", "Rebind", "1.0")
    }

    fn contribute(&self, host: &mut keyide_platform::plugin::PluginHost<'_>) {
        let calls = self.calls.clone();
        crate::action::contribute_plugin_action(
            host,
            keyide_platform::commands::CommandContribution::new(
                "Ui.Rebind",
                "插件重绑",
                &[crate::action::Place::ActionSearch],
                move |_| calls.set(calls.get() + 1),
            ),
        );
        keyide_platform::keymap::contribute(
            host,
            keyide_platform::keymap::KeymapContribution::bindings(
                keyide_platform::keymap::DEFAULT_KEYMAP_SCHEME_ID,
                vec![keyide_platform::keymap::KeymapBinding::new(
                    "Ui.Rebind",
                    "ctrl-alt-r",
                )],
            ),
        );
    }
}

#[gpui_kit::test]
fn user_override_rebinds_the_live_gpui_keymap_and_unbinds_the_old_key(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, AppContext as _, px, size};
    let base = std::env::temp_dir().join(format!("keyide-keymap-rebind-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let plugin = RebindPlugin {
        calls: calls.clone(),
    };
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin]).expect("装配工程");
    });
    cx.run_until_parked();
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            slot = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(handle, "ctrl-alt-r");
    cx.run_until_parked();
    assert_eq!(calls.get(), 1, "插件经 KEYMAP_EP 绑定的默认键应可派发");

    cx.update(|cx| {
        let application = keyide_ui::host::current_application(cx)
            .expect("内核")
            .clone();
        application
            .keymap()
            .set_override(
                "Ui.Rebind",
                Some(keyide_platform::keymap::KeymapOverride::Bind(
                    "alt-r".into(),
                )),
            )
            .unwrap();
        let failures = super::install(cx);
        assert!(failures.is_empty(), "{failures:?}");
    });
    cx.read(|cx| {
        assert_eq!(
            shortcut_text_in(cx, "Ui.Rebind"),
            Some("Alt+R".into()),
            "用户覆盖后的显示串应跟随生效键位"
        );
    });
    cx.simulate_keystrokes(handle, "ctrl-alt-r");
    cx.run_until_parked();
    assert_eq!(calls.get(), 1, "旧键必须被 NoAction 抑制");
    cx.simulate_keystrokes(handle, "alt-r");
    cx.run_until_parked();
    assert_eq!(calls.get(), 2, "新键应触发同一插件动作");
    let _ = slot;
    let _ = base;
}
