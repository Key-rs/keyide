//! 编辑器配色方案（UIF-2 元数据/管理；与 UI 主题独立，UIF-4 接入编辑器渲染）。

use std::collections::BTreeMap;

use super::color::UiColor;

/// 文本属性 key（对应 `TextAttributesKey`）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextAttributesKey(String);

impl TextAttributesKey {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 文本属性（前景/背景/粗体/斜体/下划线）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextAttributes {
    pub foreground: Option<UiColor>,
    pub background: Option<UiColor>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl TextAttributes {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_foreground(mut self, color: UiColor) -> Self {
        self.foreground = Some(color);
        self
    }

    pub fn with_background(mut self, color: UiColor) -> Self {
        self.background = Some(color);
        self
    }

    pub fn with_bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn with_italic(mut self) -> Self {
        self.italic = true;
        self
    }
}

/// 编辑器配色方案（独立于 UI 主题）。
#[derive(Clone, Debug, PartialEq)]
pub struct EditorColorsScheme {
    pub id: String,
    pub name: String,
    pub attributes: BTreeMap<TextAttributesKey, TextAttributes>,
}

impl EditorColorsScheme {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            attributes: BTreeMap::new(),
        }
    }

    pub fn with_attribute(mut self, key: TextAttributesKey, attributes: TextAttributes) -> Self {
        self.attributes.insert(key, attributes);
        self
    }

    pub fn attribute(&self, key: &TextAttributesKey) -> Option<TextAttributes> {
        self.attributes.get(key).copied()
    }
}

/// 编辑器配色管理器（独立于 UI 主题的切换/查询）。
#[derive(Clone)]
pub struct EditorColorsManager {
    schemes: BTreeMap<String, EditorColorsScheme>,
    active: Option<String>,
}

impl Default for EditorColorsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorColorsManager {
    pub fn new() -> Self {
        Self {
            schemes: BTreeMap::new(),
            active: None,
        }
    }

    pub fn add_scheme(&mut self, scheme: EditorColorsScheme) -> bool {
        let id = scheme.id.clone();
        if self.schemes.contains_key(&id) {
            return false;
        }
        self.schemes.insert(id.clone(), scheme);
        if self.active.is_none() {
            self.active = Some(id);
        }
        true
    }

    pub fn set_active(&mut self, id: &str) -> bool {
        if self.schemes.contains_key(id) {
            self.active = Some(id.to_string());
            true
        } else {
            false
        }
    }

    pub fn active(&self) -> Option<&EditorColorsScheme> {
        self.active.as_ref().and_then(|id| self.schemes.get(id))
    }

    pub fn scheme(&self, id: &str) -> Option<&EditorColorsScheme> {
        self.schemes.get(id)
    }

    pub fn attribute(&self, key: &TextAttributesKey) -> Option<TextAttributes> {
        self.active()?.attribute(key)
    }

    pub fn available(&self) -> Vec<&str> {
        self.schemes.keys().map(String::as_str).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_scheme_is_independent_from_ui_theme_and_switches() {
        let keyword = TextAttributesKey::new("keyword");
        let scheme = EditorColorsScheme::new("dark", "Dark").with_attribute(
            keyword.clone(),
            TextAttributes::new()
                .with_foreground(UiColor::transparent())
                .with_bold(),
        );
        let mut manager = EditorColorsManager::new();
        assert!(manager.add_scheme(scheme));
        assert!(!manager.add_scheme(EditorColorsScheme::new("dark", "Dark")));
        assert_eq!(
            manager.active().map(|scheme| scheme.id.as_str()),
            Some("dark")
        );
        let attribute = manager.attribute(&keyword).expect("属性");
        assert!(attribute.bold);
        assert!(attribute.foreground.is_some());
        assert!(!manager.set_active("light"));
    }
}
