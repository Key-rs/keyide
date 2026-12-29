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

use super::kernel::{ActionId, ActionRegistry, Kind};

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
        Binding {
            keystrokes: "ctrl-shift-f",
            action: "FindInPath",
        },
        Binding {
            keystrokes: "ctrl-shift-r",
            action: "ReplaceInPath",
        },
        // 转到定义（P3）：gpui-kit 编辑器动作，提供者由 LSP 接线。
        Binding {
            keystrokes: "f12",
            action: "GoToDefinition",
        },
        // INF-P1.3c：编辑器 LSP 交互（IDEA 默认键位：Shift+F6 / Ctrl+P / Ctrl+Shift+F7）。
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
        // 设置（P6.2）：IDEA 默认 $default.xml:21 control alt S，指向 Live 的 ShowSettings。
        Binding {
            keystrokes: "ctrl-alt-s",
            action: "ShowSettings",
        },
        // 构建/重新构建（INF-P1.2c）：IDEA 构建快捷键；清理入口在命令面板。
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
    failures.extend(apply_saved_keymap_settings(application));
    failures
}

fn settings_overrides(
    overrides: &BTreeMap<String, Option<String>>,
) -> BTreeMap<String, KeymapOverride> {
    overrides
        .iter()
        .map(|(action, shortcut)| {
            (
                action.clone(),
                match shortcut {
                    Some(keystrokes) => KeymapOverride::Bind(keystrokes.clone()),
                    None => KeymapOverride::Unbind,
                },
            )
        })
        .collect()
}

/// 把持久化的键位设置同步到 `KeymapService`：用户可变方案（含各自覆盖）、顶层用户覆盖与活动方案。
/// 供启动装载与设置页 Apply 复用；返回可读的失败清单。
pub fn apply_saved_keymap_settings(application: &Application) -> Vec<String> {
    let service = application.keymap();
    let mut failures = Vec::new();
    match crate::settings::schema::load_keymap_settings(application) {
        Ok(state) => {
            let mut schemes = Vec::with_capacity(state.user_schemes.len());
            let mut scheme_overrides = BTreeMap::new();
            for scheme in &state.user_schemes {
                let mut entry = KeymapScheme::new(scheme.name.clone(), scheme.name.clone());
                if let Some(parent) = &scheme.parent {
                    entry = entry.with_parent(parent.clone());
                }
                schemes.push(entry);
                scheme_overrides.insert(scheme.name.clone(), settings_overrides(&scheme.overrides));
            }
            if let Err(error) = service.sync_user_schemes(schemes, scheme_overrides) {
                failures.push(format!("持久化用户键位方案无效: {error}"));
            }
            if let Err(error) = service.set_overrides(settings_overrides(&state.overrides)) {
                failures.push(format!("持久化键位覆盖无效: {error}"));
            }
            let active = state
                .scheme
                .unwrap_or_else(|| DEFAULT_KEYMAP_SCHEME_ID.to_string());
            if let Err(error) = service.set_active_scheme(active) {
                failures.push(format!("持久化键位方案不可用: {error}"));
            }
        }
        Err(error) => failures.push(format!("读取键位设置失败: {error}")),
    }
    failures
}

/// 从平台键位服务读当前生效绑定；没有内核时退回静态默认表。
pub fn effective_bindings(cx: &App) -> Vec<KeymapBinding> {
    crate::host::host_application(cx)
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
