//! 字段描述用于统一配置页扩展点的声明式表单，不依赖 UI 实现。

/// schema 驱动表单的字段形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsFieldKind {
    Text,
    Boolean,
    Integer,
    Choice(&'static [&'static str]),
}

/// 插件设置页中的一个可编辑字段；`key` 必须是已注册的 `SettingKey`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsField {
    pub key: String,
    pub label: String,
    pub description: String,
    pub kind: SettingsFieldKind,
}

impl SettingsField {
    pub fn new(key: impl Into<String>, label: impl Into<String>, kind: SettingsFieldKind) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            description: String::new(),
            kind,
        }
    }

    pub fn text(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, SettingsFieldKind::Text)
    }

    pub fn boolean(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, SettingsFieldKind::Boolean)
    }

    pub fn integer(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, SettingsFieldKind::Integer)
    }

    pub fn choice(
        key: impl Into<String>,
        label: impl Into<String>,
        choices: &'static [&'static str],
    ) -> Self {
        Self::new(key, label, SettingsFieldKind::Choice(choices))
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}
