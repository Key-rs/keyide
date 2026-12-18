//! 集中一份键位表（spec §3 键位形态、§6 表初版）。
//!
//! 派发仍走 `cx.bind_keys` 那条既有缝（原 `src/app.rs:92-106`）。显示串不在这里——
//! `PopupMenu` 会沿 key context 自行反查渲染（spec §2 第 2 条）。

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use gpui_kit::{App, Global, KeyBinding, KeyBindingContextPredicate, ReadGlobal, SharedString};
use keyide_platform::Application;
use keyide_platform::keymap::{
    DEFAULT_KEYMAP_SCHEME_ID, DEFAULT_KEYMAP_SCHEME_NAME, KEYMAP_EP, KeymapBinding, KeymapOverride,
    KeymapScheme, normalize_keystrokes,
};

use crate::action::{ActionId, ActionRegistry, Kind};

pub struct Binding {
    /// gpui 串写法（`alt-1` / `alt-f12`），不是平台的 `alt 1` 空格写法。
    pub keystrokes: &'static str,
    /// 目标动作 id；`kit:` 前缀的是库动作（无平台出处）。
    pub action: &'static str,
}

/// 出处：`platform/platform-resources/src/keymaps/$default.xml`。
pub const fn bindings() -> &'static [Binding] {
    &[
        // 已绑、已验收过的三条（原 app.rs:99-105）。快捷键与竖条按钮发同一个动作（CONVENTIONS §2）。
        // 右栏与构建面板的键位对应关系还没钉死，先不绑，见 PLAN §2.5 的缺口登记。
        Binding {
            keystrokes: "alt-1",
            action: "ActivateProjectToolWindow",
        },
        Binding {
            keystrokes: "alt-7",
            action: "ActivateStructureToolWindow",
        },
        Binding {
            keystrokes: "alt-f12",
            action: "ActivateTerminalToolWindow",
        },
        // kit 自家动作，无平台 id，前缀标开（spec §6 最后一行）。
        // 撞键留痕：平台把 control W 给了 `EditorSelectWord`（`$default.xml:831-832`）与
        // `UsageFiltering.WriteAccess`（`:1268-1269`），本项目这格仍留给 `ClosePanel`——改造前即如此，
        // 非本片改动；裁定同 shift-escape，11·6 一并写回 spec §6。
        Binding {
            keystrokes: "ctrl-w",
            action: "kit:ClosePanel",
        },
        // 撞键裁定：平台 `$default.xml` 把 shift ESCAPE 给 `HideActiveWindow`（今天未实现），
        // 本项目让给已按它验收过切片 8 的 `ToggleZoom`；结论 11·6 写回 spec §6。
        Binding {
            keystrokes: "shift-escape",
            action: "kit:ToggleZoom",
        },
        // 命令面板入口（12·2）。出处：`$default.xml:270-272` 的 control shift A 给
        // `GotoAction`；显示串由 `shortcut_text` 算给面板行尾。
        Binding {
            keystrokes: "ctrl-shift-a",
            action: "GotoAction",
        },
        // 全部保存（P2）。出处：`$default.xml:855-857` 把 control S 给 SaveAll。
        Binding {
            keystrokes: "ctrl-s",
            action: "SaveAll",
        },
        // 转到定义（P3）：gpui-kit 编辑器动作，提供者由 LSP 接线。
        Binding {
            keystrokes: "f12",
            action: "GoToDefinition",
        },
        // INF-P1.3c：编辑器 LSP 交互（CLion 默认键位：Shift+F6 / Ctrl+P / Ctrl+Shift+F7）。
        Binding {
            keystrokes: "shift-f6",
            action: "RenameSymbolAction",
        },
        Binding {
            keystrokes: "ctrl-p",
            action: "ShowParameterInfoAction",
        },
        Binding {
            keystrokes: "ctrl-shift-f7",
            action: "HighlightUsagesInFileAction",
        },
        // 运行/停止（P5）：标题栏绿色按钮与 Ctrl+F2 停止共用动作。
        Binding {
            keystrokes: "shift-f10",
            action: "RunActiveConfigAction",
        },
        Binding {
            keystrokes: "ctrl-f2",
            action: "StopActiveRunAction",
        },
        // 调试与单步（P5）。
        Binding {
            keystrokes: "shift-f9",
            action: "DebugActiveAction",
        },
        Binding {
            keystrokes: "ctrl-f8",
            action: "ToggleLineBreakpointAction",
        },
        Binding {
            keystrokes: "f5",
            action: "DebugContinueAction",
        },
        Binding {
            keystrokes: "f8",
            action: "DebugStepOverAction",
        },
        Binding {
            keystrokes: "f7",
            action: "DebugStepInAction",
        },
        Binding {
            keystrokes: "shift-f8",
            action: "DebugStepOutAction",
        },
        // 运行全部测试（P6.1）。
        Binding {
            keystrokes: "ctrl-shift-f10",
            action: "RunTestsAction",
        },
        // 设置（P6.2）：CLion 默认 $default.xml:21 control alt S，指向 Live 的 ShowSettings。
        Binding {
            keystrokes: "ctrl-alt-s",
            action: "ShowSettings",
        },
        // 构建/重新构建（INF-P1.2c）：CLion 构建快捷键；清理入口在命令面板。
        Binding {
            keystrokes: "ctrl-f9",
            action: "BuildProjectAction",
        },
        Binding {
            keystrokes: "ctrl-shift-f9",
            action: "RebuildProjectAction",
        },
    ]
}

/// 把平台默认表装进应用键位服务：默认方案 + `KEYMAP_EP` 插件贡献 + 持久化的用户覆盖/方案。
/// 在插件装载之后调用一次；返回的失败清单由调用方出声。
pub fn install_application_keymap(application: &Application) -> Vec<String> {
    let service = application.keymap();
    let mut failures = Vec::new();
    let base_bindings: Vec<KeymapBinding> = bindings()
        .iter()
        .filter_map(|binding| match normalize_keystrokes(binding.keystrokes) {
            Ok(keystrokes) => Some(KeymapBinding::new(binding.action, keystrokes)),
            Err(error) => {
                failures.push(format!(
                    "默认键位 {} 无效（{}）: {error}",
                    binding.keystrokes, binding.action
                ));
                None
            }
        })
        .collect();
    service.set_base_scheme(
        KeymapScheme::new(DEFAULT_KEYMAP_SCHEME_ID, DEFAULT_KEYMAP_SCHEME_NAME)
            .with_bindings(base_bindings),
    );
    for entry in application.extensions().items(&KEYMAP_EP) {
        if let Err(error) = service.apply_contribution((*entry.value).clone()) {
            failures.push(format!("插件 {} 键位贡献无效: {error}", entry.plugin.0));
        }
    }
    match crate::settings_schema::load_keymap_settings(application) {
        Ok(state) => {
            let overrides: BTreeMap<String, KeymapOverride> = state
                .overrides
                .into_iter()
                .map(|(action, shortcut)| {
                    (
                        action,
                        match shortcut {
                            Some(keystrokes) => KeymapOverride::Bind(keystrokes),
                            None => KeymapOverride::Unbind,
                        },
                    )
                })
                .collect();
            if let Err(error) = service.set_overrides(overrides) {
                failures.push(format!("持久化键位覆盖无效: {error}"));
            }
            if let Some(scheme) = state.scheme
                && let Err(error) = service.set_active_scheme(scheme)
            {
                failures.push(format!("持久化键位方案不可用: {error}"));
            }
        }
        Err(error) => failures.push(format!("读取键位设置失败: {error}")),
    }
    failures
}

/// 从平台键位服务读当前生效绑定；没有内核时退回静态默认表。
pub fn effective_bindings(cx: &App) -> Vec<KeymapBinding> {
    crate::kernel::application(cx)
        .map(|application| application.keymap().effective_bindings())
        .unwrap_or_else(default_bindings)
}

fn default_bindings() -> Vec<KeymapBinding> {
    bindings()
        .iter()
        .map(|binding| KeymapBinding::new(binding.action, binding.keystrokes))
        .collect()
}

/// 运行时已装入 GPUI 的键位表（动作 id → 键串）。用于编辑后追加 NoAction 抑制旧绑定。
#[derive(Default)]
struct AppliedKeymap {
    bindings: HashMap<String, String>,
}

impl Global for AppliedKeymap {}

fn build_key_bindings(
    bindings: &[KeymapBinding],
    cx: &App,
    failures: &mut Vec<String>,
) -> Vec<KeyBinding> {
    let registry = ActionRegistry::global(cx);
    let mut key_bindings = Vec::new();
    for binding in bindings {
        let Some(entry) = registry.entry(ActionId::new(binding.action.clone())) else {
            failures.push(format!(
                "键位 {} 指向未登记的动作 {}",
                binding.keystrokes, binding.action
            ));
            continue;
        };
        let Kind::Live { make, .. } = &entry.kind else {
            failures.push(format!(
                "键位 {} 指向未实现的动作 {}",
                binding.keystrokes, binding.action
            ));
            continue;
        };
        let predicate = match &binding.context {
            Some(context) => match KeyBindingContextPredicate::parse(context) {
                Ok(predicate) => Some(Rc::new(predicate)),
                Err(error) => {
                    failures.push(format!(
                        "键位 {} 的上下文无效（{}）: {error}",
                        binding.keystrokes, binding.action
                    ));
                    continue;
                }
            },
            None => None,
        };
        match KeyBinding::load(&binding.keystrokes, make(), predicate, false, None, cx) {
            Ok(loaded) => key_bindings.push(loaded),
            Err(invalid) => {
                failures.push(format!("键位串解析失败: {invalid}（{}）", binding.action))
            }
        }
    }
    key_bindings
}

/// 把生效键位表交给 gpui；首次全量绑定，之后只在变化时追加 NoAction(旧键) + 全部生效绑定。
/// 返回人话而不是吞掉：id 没登记、键串解析不了，都是抄表错位。
///
/// 前置：`action::install(cx)` 已跑过。调用顺序见 `src/app.rs`。
pub fn install(cx: &mut App) -> Vec<String> {
    let effective = effective_bindings(cx);
    let mut failures = Vec::new();
    let key_bindings = build_key_bindings(&effective, cx, &mut failures);
    let snapshot: HashMap<String, String> = effective
        .iter()
        .map(|binding| (binding.action.clone(), binding.keystrokes.clone()))
        .collect();
    let previous = cx
        .try_global::<AppliedKeymap>()
        .map(|state| state.bindings.clone());
    if previous.as_ref() == Some(&snapshot) {
        return failures;
    }
    let mut to_bind = Vec::new();
    if let Some(previous) = previous {
        // 旧键串先垫 NoAction 顶掉先前装入的同键绑定；随后本批全部生效绑定压回来。
        for (action, old_keystrokes) in &previous {
            if snapshot.get(action) != Some(old_keystrokes) {
                match KeyBinding::load(
                    old_keystrokes,
                    Box::new(gpui_kit::NoAction),
                    None,
                    false,
                    None,
                    cx,
                ) {
                    Ok(loaded) => to_bind.push(loaded),
                    Err(error) => failures.push(format!(
                        "解绑旧键位 {old_keystrokes}（{action}）失败: {error}"
                    )),
                }
            }
        }
    }
    to_bind.extend(key_bindings);
    cx.set_global(AppliedKeymap { bindings: snapshot });
    cx.bind_keys(to_bind);
    failures
}

/// 面板行尾的快捷键提示（spec §7 的快捷键列）：读本表**首条**匹配行，把 gpui 键串逐词
/// 翻成显示串——`ctrl-shift-a` → `Ctrl+Shift+A`。显示逻辑只有这一份；菜单栏那侧是 kit
/// 自己反查 gpui 绑定（`Kbd::global_binding_for_action`），与本函数互不相干。没进表的
/// 动作给 `None`，行上就不出提示。不走 `Keystroke::parse`：它会折成修饰键位，词序没了，
/// 还得另定一份位序——表串本身就是规范词序。
#[cfg(test)]
pub fn shortcut_text(action: &str) -> Option<SharedString> {
    let binding = bindings().iter().find(|binding| binding.action == action)?;
    Some(format_keystrokes(binding.keystrokes))
}

/// 当前生效键位的显示串；供命令面板/设置页消费用户改绑后的结果。
pub fn shortcut_text_in(cx: &App, action: &str) -> Option<SharedString> {
    effective_bindings(cx)
        .into_iter()
        .find(|binding| binding.action == action)
        .map(|binding| format_keystrokes(&binding.keystrokes))
}

/// 把 gpui 键串转显示串（`ctrl-shift-a` → `Ctrl+Shift+A`）。
pub fn format_keystrokes(keystrokes: &str) -> SharedString {
    keystrokes
        .split_whitespace()
        .map(|chord| chord.split('-').map(key_word).collect::<Vec<_>>().join("+"))
        .collect::<Vec<_>>()
        .join(" ")
        .into()
}

/// 逐词翻译。修饰键照 gpui 键串的写法翻大写，几个平台缩写词按 kit 的显示约定走
/// （`escape` → `Esc`），其余键词只把首字母抬大写（`f12` → `F12`、`a` → `A`）。
fn key_word(word: &str) -> String {
    match word {
        "ctrl" | "control" => "Ctrl".into(),
        "alt" | "option" => "Alt".into(),
        "shift" => "Shift".into(),
        "meta" => "Meta".into(),
        "escape" => "Esc".into(),
        "space" => "Space".into(),
        "tab" => "Tab".into(),
        "enter" => "Enter".into(),
        other => {
            let mut chars = other.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + chars.as_str()
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionId, ActionRegistry, Kind};
    use gpui_kit::{Keystroke, ReadGlobal, TestAppContext};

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
                        .map(|focus| focus.0 .0)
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
                let hits =
                    cx.all_bindings_for_input(&[Keystroke::parse(binding.keystrokes).unwrap()]);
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
                let hits =
                    cx.all_bindings_for_input(&[Keystroke::parse(binding.keystrokes).unwrap()]);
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
        let base =
            std::env::temp_dir().join(format!("keyide-keymap-rebind-{}", std::process::id()));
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
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin])
                .expect("装配工程");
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
            let application = crate::kernel::application(cx).expect("内核").clone();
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
}
