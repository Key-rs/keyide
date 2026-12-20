//! 快捷键/助记符工具（G-3）：动作文本助记符提取、录制结果校验、动作快捷键与
//! 键位方案（`KeymapService`）之间的冲突检测。

use std::collections::{BTreeMap, BTreeSet};

use keyide_platform::keymap::{KeymapService, normalize_keystrokes};
use keyide_platform::ui::action::ShortcutSet;

/// 冲突来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutConflictOrigin {
    /// 多个动作声明了同一键串。
    Actions,
    /// 动作快捷键与当前键位方案绑定冲突。
    Keymap,
}

/// 一条快捷键冲突。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutConflict {
    /// 归一化键串（`ctrl-shift-k`）。
    pub keystrokes: String,
    /// 涉及的动作 id（排序去重，>=2）。
    pub actions: Vec<String>,
    pub origin: ShortcutConflictOrigin,
}

/// 从动作文本提取助记符：`保存(&S)` / `保存(S)` / `退出（X）` → 对应字母。
/// 无括号单字符后缀返回 `None`。
pub fn extract_mnemonic(text: &str) -> Option<char> {
    let trimmed = text.trim_end();
    let (open_index, open_len, close_len) = if trimmed.ends_with(')') {
        (trimmed.rfind('(')?, '('.len_utf8(), ')'.len_utf8())
    } else if trimmed.ends_with('）') {
        (trimmed.rfind('（')?, '（'.len_utf8(), '）'.len_utf8())
    } else {
        return None;
    };
    let inner = &trimmed[open_index + open_len..trimmed.len() - close_len];
    let inner = inner.strip_prefix('&').unwrap_or(inner);
    let mut chars = inner.chars();
    let ch = chars.next()?;
    if chars.next().is_some() || !ch.is_alphanumeric() {
        return None;
    }
    Some(ch.to_ascii_uppercase())
}

/// 去掉文本尾部助记符标记（`保存(&S)` → `保存`）；无标记时原样返回。
pub fn strip_mnemonic(text: &str) -> String {
    if extract_mnemonic(text).is_none() {
        return text.to_string();
    }
    let trimmed = text.trim_end();
    let open = trimmed
        .rfind('(')
        .or_else(|| trimmed.rfind('（'))
        .unwrap_or(trimmed.len());
    trimmed[..open].trim_end().to_string()
}

/// 校验并归一化单段/多段键串（`Ctrl+Shift+K` → `ctrl-shift-k`）。
pub fn normalize_shortcut(chord: &str) -> Result<String, String> {
    normalize_keystrokes(chord).map_err(|error| error.to_string())
}

/// 录制控件结果 → `ShortcutSet`（逐段校验并保留用户可读写法）。
pub fn shortcut_set_from_recording(binding: &str) -> Result<ShortcutSet, String> {
    let trimmed = binding.trim();
    if trimmed.is_empty() {
        return Err("快捷键不能为空".to_string());
    }
    for chord in trimmed.split_whitespace() {
        normalize_keystrokes(chord).map_err(|error| error.to_string())?;
    }
    Ok(ShortcutSet::new(trimmed.split_whitespace()))
}

/// 检测动作快捷键之间的冲突，以及与键位方案有效绑定的冲突。
/// 返回按归一化键串排序的冲突列表（`actions` 至少 2 项）。
pub fn find_shortcut_conflicts(
    shortcuts: &[(String, ShortcutSet)],
    keymap: Option<&KeymapService>,
) -> Vec<ShortcutConflict> {
    let mut entries: BTreeMap<String, (BTreeSet<String>, ShortcutConflictOrigin)> = BTreeMap::new();
    for (action, set) in shortcuts {
        for chord in set.normalized_keystrokes() {
            let entry = entries
                .entry(chord)
                .or_insert_with(|| (BTreeSet::new(), ShortcutConflictOrigin::Actions));
            entry.0.insert(action.clone());
        }
    }
    let mut result = Vec::new();
    for (keystrokes, (actions, _)) in &entries {
        if actions.len() >= 2 {
            result.push(ShortcutConflict {
                keystrokes: keystrokes.clone(),
                actions: actions.iter().cloned().collect(),
                origin: ShortcutConflictOrigin::Actions,
            });
        }
    }
    if let Some(service) = keymap {
        let mut keymap_conflicts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let bindings = service.effective_bindings();
        for (action, set) in shortcuts {
            for chord in &set.keystrokes {
                let Ok(normalized) = normalize_keystrokes(chord) else {
                    continue;
                };
                for binding in &bindings {
                    let binding_chord = normalize_keystrokes(&binding.keystrokes)
                        .unwrap_or_else(|_| binding.keystrokes.to_lowercase());
                    if binding_chord == normalized
                        && binding.action != *action
                        && binding.context.as_deref().is_none()
                    {
                        let set = keymap_conflicts.entry(binding_chord).or_default();
                        set.insert(action.clone());
                        set.insert(binding.action.clone());
                    }
                }
            }
        }
        for (keystrokes, actions) in keymap_conflicts {
            if actions.len() < 2 {
                continue;
            }
            let merged_actions: Vec<String> = actions.into_iter().collect();
            if let Some(existing) = result
                .iter_mut()
                .find(|conflict| conflict.keystrokes == keystrokes)
            {
                let mut merged: BTreeSet<String> = existing.actions.iter().cloned().collect();
                merged.extend(merged_actions);
                existing.actions = merged.into_iter().collect();
                existing.origin = ShortcutConflictOrigin::Keymap;
            } else {
                result.push(ShortcutConflict {
                    keystrokes,
                    actions: merged_actions,
                    origin: ShortcutConflictOrigin::Keymap,
                });
            }
        }
    }
    result.sort_by(|a, b| a.keystrokes.cmp(&b.keystrokes));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::keymap::KeymapBinding;

    #[test]
    fn mnemonic_extraction_handles_ascii_fullwidth_and_ampersand() {
        assert_eq!(extract_mnemonic("保存(&S)"), Some('S'));
        assert_eq!(extract_mnemonic("保存(S)"), Some('S'));
        assert_eq!(extract_mnemonic("退出（x）"), Some('X'));
        assert_eq!(extract_mnemonic("打开文件"), None);
        assert_eq!(extract_mnemonic("打开(File)"), None);
        assert_eq!(extract_mnemonic("打开()"), None);
        assert_eq!(strip_mnemonic("保存(&S)"), "保存");
        assert_eq!(strip_mnemonic("退出(X)"), "退出");
        assert_eq!(strip_mnemonic("打开文件"), "打开文件");
    }

    #[test]
    fn recording_result_validates_and_normalizes_shortcuts() {
        assert_eq!(
            normalize_shortcut("Ctrl+Shift+K").as_deref(),
            Ok("ctrl-shift-k")
        );
        assert!(normalize_shortcut("Ctrl+").is_err());
        assert!(shortcut_set_from_recording("   ").is_err());
        assert!(shortcut_set_from_recording("Ctrl+").is_err());
        let set = shortcut_set_from_recording("Ctrl+Shift+K Ctrl+Alt+L").expect("合法录制结果");
        assert_eq!(set.keystrokes.len(), 2);
        assert_eq!(
            set.normalized_keystrokes(),
            vec!["ctrl-shift-k".to_string(), "ctrl-alt-l".to_string()]
        );
    }

    #[test]
    fn conflicts_detect_duplicate_action_shortcuts_and_keymap_clashes() {
        let keymap = KeymapService::new();
        keymap.add_base_bindings([KeymapBinding::new("Base.Save", "Ctrl+S")]);
        assert!(keymap.conflicts().is_empty());
        let shortcuts = vec![
            ("Editor.Save".to_string(), ShortcutSet::single("Ctrl+S")),
            ("Other".to_string(), ShortcutSet::single("Ctrl+K")),
            ("Dup".to_string(), ShortcutSet::single("ctrl+k")),
        ];
        let conflicts = find_shortcut_conflicts(&shortcuts, Some(&keymap));
        assert_eq!(conflicts.len(), 2, "{conflicts:?}");
        let save = conflicts
            .iter()
            .find(|conflict| conflict.keystrokes == "ctrl-s")
            .expect("与 Base.Save 冲突");
        assert_eq!(save.origin, ShortcutConflictOrigin::Keymap);
        assert_eq!(
            save.actions,
            vec!["Base.Save".to_string(), "Editor.Save".to_string()]
        );
        let ctrl_k = conflicts
            .iter()
            .find(|conflict| conflict.keystrokes == "ctrl-k")
            .expect("动作间冲突");
        assert_eq!(ctrl_k.origin, ShortcutConflictOrigin::Actions);
        assert_eq!(ctrl_k.actions, vec!["Dup".to_string(), "Other".to_string()]);
        // 无键位方案时仅报告动作间冲突
        let action_only = find_shortcut_conflicts(&shortcuts, None);
        assert_eq!(action_only.len(), 1);
        assert_eq!(action_only[0].keystrokes, "ctrl-k");
        // 无冲突
        let clean = vec![("A".to_string(), ShortcutSet::single("Ctrl+1"))];
        assert!(find_shortcut_conflicts(&clean, Some(&keymap)).is_empty());
    }
}
