//! 集中一份键位表（spec §3 键位形态、§6 表初版）。
//!
//! 派发仍走 `cx.bind_keys` 那条既有缝（原 `src/app.rs:92-106`）。显示串不在这里——
//! `PopupMenu` 会沿 key context 自行反查渲染（spec §2 第 2 条）。

use gpui_kit::{App, KeyBinding, ReadGlobal};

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
    ]
}

/// 把表交给 gpui。返回人话而不是吞掉：id 没登记、键串解析不了，都是抄表错位。
pub fn install(cx: &mut App) -> Vec<String> {
    let registry = ActionRegistry::global(cx);
    let mut failures = Vec::new();
    let mut key_bindings = Vec::new();
    for binding in bindings() {
        let Some(entry) = registry.entry(ActionId::new(binding.action)) else {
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
        match KeyBinding::load(binding.keystrokes, make(), None, false, None, cx) {
            Ok(loaded) => key_bindings.push(loaded),
            Err(invalid) => {
                failures.push(format!("键位串解析失败: {invalid}（{}）", binding.action))
            }
        }
    }
    cx.bind_keys(key_bindings);
    failures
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
    fn the_shift_escape_slot_belongs_to_toggle_zoom() {
        // 平台把 shift ESCAPE 给 HideActiveWindow；本片裁定让给已验收的 ToggleZoom。
        let hit: Vec<&'static str> = bindings()
            .iter()
            .filter(|binding| binding.keystrokes == "shift-escape")
            .map(|binding| binding.action)
            .collect();
        assert_eq!(hit, vec!["kit:ToggleZoom"]);
    }

    #[gpui_kit::test]
    fn alt_1_resolves_to_focus_tool_window(cx: &mut TestAppContext) {
        // 表真的进了 keymap：装配完成后按 alt-1 该解析出带 project 名的 FocusToolWindow。
        cx.update(crate::app::init);
        cx.read(|cx| {
            let hits = cx.all_bindings_for_input(&[Keystroke::parse("alt-1").unwrap()]);
            assert!(
                hits.iter().any(|binding| binding
                    .action()
                    .as_any()
                    .is::<crate::dock::FocusToolWindow>()),
                "alt-1 没解析到 FocusToolWindow，命中 {} 条",
                hits.len()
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
            assert!(super::install(cx).is_empty());
            let after = cx
                .all_bindings_for_input(&[Keystroke::parse("escape").unwrap()])
                .len();
            assert!(after >= before, "库绑定被打掉了: {before} → {after}");
        });
    }
}
