//! IDEA 兼容的语言状态：持久化在 `<config>/options/ide.general.xml` 的
//! `LocalizationStateService` 组件中。

use std::path::Path;

use super::LocaleTag;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalizationState {
    /// 用户选择的语言；下次启动生效。
    pub selected_locale: LocaleTag,
    /// 当前运行实例实际加载的语言；切换语言时直到重启前保持不变。
    pub last_selected_locale: LocaleTag,
    /// 需要重启；仅内存状态，不写入 `ide.general.xml`。
    pub restart_required: bool,
}

impl LocalizationState {
    pub fn ide_general_path(config_dir: &Path) -> std::path::PathBuf {
        config_dir.join("options").join("ide.general.xml")
    }

    /// 读取状态。`None` 表示还没有持久化状态（全新配置）。
    pub fn load(config_dir: &Path) -> Option<Self> {
        let path = Self::ide_general_path(config_dir);
        let xml = std::fs::read_to_string(path).ok()?;
        let component = component_slice(&xml)?;
        let selected = option_value(component, "selectedLocale")
            .map(|value| LocaleTag::parse(&value))
            .filter(|locale| !locale.as_str().is_empty());
        let last = option_value(component, "lastSelectedLocale")
            .map(|value| LocaleTag::parse(&value))
            .filter(|locale| !locale.as_str().is_empty());
        let selected = selected?;
        Some(Self {
            last_selected_locale: last.unwrap_or_else(|| selected.clone()),
            selected_locale: selected,
            restart_required: false,
        })
    }

    pub fn save(&self, config_dir: &Path) -> Result<(), String> {
        let path = Self::ide_general_path(config_dir);
        let options = path.parent().ok_or("无效的 ide.general.xml 路径")?;
        std::fs::create_dir_all(options).map_err(|error| format!("创建配置目录失败: {error}"))?;
        let mut xml = match std::fs::read_to_string(&path) {
            Ok(xml) => xml,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                "<application>\n</application>\n".to_string()
            }
            Err(error) => return Err(format!("读取 ide.general.xml 失败: {error}")),
        };
        let selected = self.selected_locale.idea_name();
        let last = self.last_selected_locale.idea_name();
        let component_start = xml.find("<component name=\"LocalizationStateService\"");
        if let Some(start) = component_start {
            let Some(relative_end) = xml[start..].find("</component>") else {
                return Err("ide.general.xml 中 LocalizationStateService 组件未闭合".to_string());
            };
            let end = start + relative_end;
            let mut component = xml[start..end].to_string();
            component = replace_or_insert_option(
                &component,
                "selectedLocale",
                &format!("<option name=\"selectedLocale\" value=\"{selected}\" />"),
            );
            component = replace_or_insert_option(
                &component,
                "lastSelectedLocale",
                &format!("<option name=\"lastSelectedLocale\" value=\"{last}\" />"),
            );
            xml.replace_range(start..end, &component);
        } else {
            let Some(end) = xml.rfind("</application>") else {
                return Err("ide.general.xml 缺少 </application>".to_string());
            };
            let component = format!(
                "  <component name=\"LocalizationStateService\">\n    <option name=\"selectedLocale\" value=\"{selected}\" />\n    <option name=\"lastSelectedLocale\" value=\"{last}\" />\n  </component>\n"
            );
            xml.insert_str(end, &component);
        }
        std::fs::write(&path, xml).map_err(|error| format!("写入 ide.general.xml 失败: {error}"))
    }
}

fn component_slice(xml: &str) -> Option<&str> {
    let start = xml.find("<component name=\"LocalizationStateService\"")?;
    let end = start + xml[start..].find("</component>")?;
    Some(&xml[start..end])
}

fn option_value(component: &str, name: &str) -> Option<String> {
    let needle = format!("<option name=\"{name}\"");
    let start = component.find(&needle)?;
    let tail = &component[start + needle.len()..];
    let value_start = tail.find("value=\"")? + "value=\"".len();
    let value_end = value_start + tail[value_start..].find('"')?;
    Some(tail[value_start..value_end].to_string())
}

fn replace_or_insert_option(component: &str, name: &str, replacement: &str) -> String {
    let needle = format!("<option name=\"{name}\"");
    if let Some(start) = component.find(&needle) {
        let tail = &component[start..];
        if let Some(length) = tail.find("/>").map(|offset| offset + 2) {
            let mut updated = component.to_string();
            updated.replace_range(start..start + length, replacement);
            return updated;
        }
    }
    if let Some(end) = component.rfind("</component>") {
        let mut updated = component.to_string();
        updated.insert_str(end, &format!("    {replacement}\n"));
        return updated;
    }
    component.to_string()
}

/// 读取系统 UI 语言；测试可注入 override。
pub fn detect_system_locale(override_locale: Option<&str>) -> LocaleTag {
    if let Some(locale) = override_locale {
        return LocaleTag::parse(locale);
    }
    std::env::var("KEYIDE_SYSTEM_LOCALE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(sys_locale::get_locale)
        .map(|locale| LocaleTag::parse(&locale))
        .unwrap_or_else(LocaleTag::en)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "keyide-localization-state-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saves_and_preserves_other_components() {
        let dir = temp_dir("save");
        let options = dir.join("options");
        std::fs::create_dir_all(&options).unwrap();
        std::fs::write(
            options.join("ide.general.xml"),
            "<application><component name=\"Other\"><option name=\"keep\" value=\"yes\" /></component></application>",
        )
        .unwrap();
        let state = LocalizationState {
            selected_locale: LocaleTag::parse("zh-CN"),
            last_selected_locale: LocaleTag::en(),
            restart_required: true,
        };
        state.save(&dir).unwrap();
        let xml = std::fs::read_to_string(options.join("ide.general.xml")).unwrap();
        assert!(xml.contains("name=\"keep\" value=\"yes\""));
        assert!(xml.contains("name=\"selectedLocale\" value=\"zh-CN\""));
        assert!(xml.contains("name=\"lastSelectedLocale\" value=\"en\""));
        let loaded = LocalizationState::load(&dir).unwrap();
        assert_eq!(loaded.selected_locale.as_str(), "zh-CN");
        assert_eq!(loaded.last_selected_locale.as_str(), "en");
        assert!(!loaded.restart_required);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn default_state_is_english() {
        assert_eq!(LocalizationState::default().selected_locale.as_str(), "en");
        assert_eq!(
            LocalizationState::default().last_selected_locale.as_str(),
            "en"
        );
    }
}
