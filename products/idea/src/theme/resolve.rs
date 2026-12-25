//! JSON 值 → `IdeTheme` 的纯函数：别名展开、色阶校验、逐键回退都集中在这里（CONVENTIONS §12）。
//! 不碰文件系统，不认识任何 view 类型。

use std::collections::BTreeMap;
use std::fmt;

use keyide_ui::api::kit::component::try_parse_color;
use keyide_ui::api::kit::{Hsla, Pixels, px};

use super::schema::{IdeSection, Theme, ThemeSet, is_note};

/// 内嵌 shadcn 色阶真实存在的档位（`color.rs:473`）。
///
/// 缺这道校验的话，`gray-30` 会被 `ColorName::Gray` 接走，再在 `color.rs:506-510` 静默退回
/// **500 档**——取到一个错的灰而不报任何错，正是这套分层要防住的事故。
const EMBEDDED_SCALES: [i32; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];

pub use keyide_ui::api::design::tokens::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    NoIdeSection(String),
    TokenCycle(String),
    UnknownToken(String),
    BadColor { value: String, reason: String },
    BadNumber { key: String, value: String },
    BadInsets { key: String, value: String },
    MissingKey(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoIdeSection(name) => write!(f, "主题 {name} 没有 ide 段"),
            Error::TokenCycle(chain) => write!(f, "令牌别名链成环: {chain}"),
            Error::UnknownToken(name) => {
                write!(
                    f,
                    "未定义的令牌名 {name}：不在 palette/alias 里，也不是内嵌色阶的合法档位"
                )
            }
            Error::BadColor { value, reason } => write!(f, "颜色值 {value} 无效: {reason}"),
            Error::BadNumber { key, value } => write!(f, "尺寸键 {key} 的值不是数字: {value}"),
            Error::BadInsets { key, value } => write!(
                f,
                "内缩键 {key} 的值必须是四个数 top,left,bottom,right: {value}"
            ),
            Error::MissingKey(key) => write!(f, "主题与默认主题都没有部件键 {key}"),
        }
    }
}

impl std::error::Error for Error {}

/// 令牌的作用域：先本主题，再默认主题。palette 比 alias 更权威，所以分两轮走。
struct Env<'a> {
    sections: [&'a IdeSection; 2],
}

impl<'a> Env<'a> {
    fn token(&self, name: &str) -> Option<&'a String> {
        self.sections
            .iter()
            .find_map(|s| s.palette.get(name))
            .or_else(|| self.sections.iter().find_map(|s| s.alias.get(name)))
    }

    /// 部件键取值：按 maps 的顺序取第一个命中的非注释键。
    fn component<'m>(
        &self,
        maps: &[&'m BTreeMap<String, String>],
        key: &str,
    ) -> Option<&'m String> {
        (!is_note(key))
            .then(|| maps.iter().find_map(|m| m.get(key)))
            .flatten()
    }

    /// 名字 → 颜色，沿别名链往下走，直到落到颜色字面量或内嵌色阶名。
    fn color(&self, name: &str) -> Result<Hsla, Error> {
        let mut chain = vec![name.to_string()];
        let mut current = name.to_string();
        while let Some(next) = self.token(&current) {
            if chain.contains(next) {
                chain.push(next.clone());
                return Err(Error::TokenCycle(chain.join(" -> ")));
            }
            chain.push(next.clone());
            current = next.clone();
        }
        literal(&current)
    }

    fn required<'m>(
        &self,
        maps: &[&'m BTreeMap<String, String>],
        key: &str,
    ) -> Result<&'m String, Error> {
        self.component(maps, key)
            .ok_or_else(|| Error::MissingKey(key.to_string()))
    }

    /// 未缩放的数值。字号偏移这类"在原尺寸上加减"的量要先拿到原值，
    /// 直接走 [`Env::size`] 会把偏移也乘一遍密度。
    fn number(&self, maps: &[&BTreeMap<String, String>], key: &str) -> Result<f32, Error> {
        let raw = self.required(maps, key)?;
        raw.trim().parse().map_err(|_| Error::BadNumber {
            key: key.to_string(),
            value: raw.clone(),
        })
    }

    fn scale(&self) -> f32 {
        self.sections.iter().find_map(|s| s.scale).unwrap_or(1.0)
    }

    fn size(&self, maps: &[&BTreeMap<String, String>], key: &str) -> Result<Pixels, Error> {
        Ok(px(self.number(maps, key)? * self.scale()))
    }

    /// 四个一组的内缩串。少一个数、多一个数、混进非数字都算坏值——平台侧的
    /// `parseInsets` 是直接 `numbers.next().toInt()` 取四个，写错格式在 IDE 里会抛，
    /// 我们没理由静默补零。
    fn insets(&self, maps: &[&BTreeMap<String, String>], key: &str) -> Result<Insets, Error> {
        let raw = self.required(maps, key)?;
        let bad = || Error::BadInsets {
            key: key.to_string(),
            value: raw.clone(),
        };
        let parts: Vec<Option<f32>> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.parse().ok())
            .collect();
        let [top, left, bottom, right]: [Option<f32>; 4] = parts.try_into().map_err(|_| bad())?;
        let scale = self.scale();
        let side = |v: Option<f32>| -> Result<Pixels, Error> { Ok(px(v.ok_or_else(bad)? * scale)) };
        Ok(Insets {
            top: side(top)?,
            left: side(left)?,
            bottom: side(bottom)?,
            right: side(right)?,
        })
    }
}

/// `#rrggbb[aa]` 与裸色名交给 gpui-kit 的公开解析器；带档位的名字先确认档位存在。
fn literal(value: &str) -> Result<Hsla, Error> {
    if let Some(step) = embedded_scale_step(value)
        && !EMBEDDED_SCALES.contains(&step)
    {
        return Err(Error::UnknownToken(value.to_string()));
    }
    try_parse_color(value).map_err(|e| Error::BadColor {
        value: value.to_string(),
        reason: e.to_string(),
    })
}

/// 取出 `neutral-800` / `neutral-800/60` 里的档位；不是这种写法返回 `None`。
fn embedded_scale_step(value: &str) -> Option<i32> {
    if value.starts_with('#') {
        return None;
    }
    value
        .split('/')
        .next()?
        .rsplit_once('-')
        .and_then(|(_, step)| step.parse().ok())
}

/// 颜色部件键：键 → 令牌名 → 颜色，两步合成一步。
fn color_of(env: &Env<'_>, maps: &[&BTreeMap<String, String>], key: &str) -> Result<Hsla, Error> {
    env.color(env.required(maps, key)?)
}

/// 一份 `Parts`。`overlay` 是 `components` 本身，或 `components` 叠上 `alt` 之后的结果。
fn parts(
    section: &IdeSection,
    defaults: &IdeSection,
    overlay: &BTreeMap<String, String>,
) -> Result<Parts, Error> {
    let env = Env {
        sections: [section, defaults],
    };
    let maps = [overlay, &defaults.components];
    Ok(Parts {
        stripe: Stripe {
            width: env.size(&maps, "keyide.stripe.width")?,
            cell_height: env.size(&maps, "keyide.stripe.cell-height")?,
            icon_size: env.size(&maps, "keyide.stripe.icon-size")?,
            separator_width: env.size(&maps, "keyide.stripe.separator-width")?,
            separator_height: env.size(&maps, "keyide.stripe.separator-height")?,
            separator_box_height: env.size(&maps, "keyide.stripe.separator-box-height")?,
            highlight_size: env.size(&maps, "keyide.stripe.highlight-size")?,
            highlight_inset: env.size(&maps, "keyide.stripe.highlight-inset")?,
            highlight_radius: env.size(&maps, "keyide.stripe.highlight-radius")?,
            background: color_of(&env, &maps, "ToolWindow.Stripe.background")?,
            separator: color_of(&env, &maps, "ToolWindow.Stripe.separatorColor")?,
            icon: color_of(&env, &maps, "ToolWindow.Button.foreground")?,
            icon_selected: color_of(&env, &maps, "ToolWindow.Button.selectedForeground")?,
            highlight: color_of(&env, &maps, "ActionButton.pressedBackground")?,
            highlight_hover: color_of(&env, &maps, "ActionButton.hoverBackground")?,
            focused_bg: color_of(&env, &maps, "keyide.stripe.focused-bg")?,
        },
        chrome: Chrome {
            title_bar_height: env.size(&maps, "keyide.chrome.title-bar-height")?,
            status_bar_height: env.size(&maps, "keyide.chrome.status-bar-height")?,
            status_bar_top_border_width: env.size(&maps, "StatusBar.topBorderWidth")?,
            status_bar_background: color_of(&env, &maps, "StatusBar.background")?,
            island_gap: env.size(&maps, "keyide.islands.gap")?,
            island_radius: env.size(&maps, "keyide.islands.radius")?,
        },
        title_bar: TitleBar {
            font_size: px((env.number(&maps, "keyide.ui.font-size")?
                + env.number(&maps, "MainToolbar.fontSizeOffset")?)
                * env.scale()),
            menu_font_size: env.size(&maps, "keyide.title-bar.menu-font-size")?,
            foreground: color_of(&env, &maps, "keyide.title-bar.foreground")?,
            icon: color_of(&env, &maps, "keyide.title-bar.icon")?,
            window_foreground: color_of(&env, &maps, "keyide.title-bar.window-foreground")?,
            run_green: color_of(&env, &maps, "keyide.title-bar.run-green")?,
            running_background: color_of(&env, &maps, "keyide.title-bar.running-background")?,
            stop_background: color_of(&env, &maps, "keyide.title-bar.stop-background")?,
            running_foreground: color_of(&env, &maps, "keyide.title-bar.running-foreground")?,
            hover: color_of(&env, &maps, "TitlePane.Button.hoverBackground")?,
            pressed: color_of(&env, &maps, "MainToolbar.Icon.pressedBackground")?,
            separator: color_of(&env, &maps, "MainToolbar.separatorColor")?,
            background: color_of(&env, &maps, "MainToolbar.background")?,
            gradient_width: env.size(&maps, "RecentProject.MainToolbarGradient.width")?,
            gradient_height: env.size(&maps, "RecentProject.MainToolbarGradient.height")?,
            open_gradient: color_of(&env, &maps, "RecentProject.Color1.MainToolbarGradientStart")?,
            home_gradient: color_of(&env, &maps, "RecentProject.Color9.MainToolbarGradientStart")?,
            open_gradient_left: env.size(&maps, "keyide.title-bar.open-gradient-left")?,
            home_gradient_left: env.size(&maps, "keyide.title-bar.home-gradient-left")?,
            logo_size: env.size(&maps, "keyide.title-bar.logo-size")?,
            logo_inset: env.size(&maps, "keyide.title-bar.logo-inset")?,
            header_gap: env.size(&maps, "keyide.title-bar.header-gap")?,
            button_size: env.size(&maps, "keyide.title-bar.button-size")?,
            icon_small: env.size(&maps, "keyide.title-bar.icon-size-small")?,
            icon_large: env.size(&maps, "keyide.title-bar.icon-size-large")?,
            button_radius: env.size(&maps, "keyide.title-bar.button-radius")?,
            button_gap: env.size(&maps, "keyide.title-bar.button-gap")?,
            toolbar_inset_left: env.size(&maps, "keyide.title-bar.toolbar-inset-left")?,
            toolbar_top_pad: env.size(&maps, "keyide.title-bar.toolbar-top-pad")?,
            combo_padding: env.size(&maps, "keyide.title-bar.combo-padding")?,
            menu_item_padding_x: env.size(&maps, "keyide.title-bar.menu-item-padding-x")?,
            menu_panel_extra: env.size(&maps, "keyide.title-bar.menu-panel-extra")?,
            combo_gap: env.size(&maps, "keyide.title-bar.combo-gap")?,
            combo_icon_gap: env.size(&maps, "keyide.title-bar.combo-icon-gap")?,
            combo_chevron_gap: env.size(&maps, "keyide.title-bar.combo-chevron-gap")?,
            avatar_size: env.size(&maps, "keyide.title-bar.avatar-size")?,
            avatar_radius: env.size(&maps, "keyide.title-bar.avatar-radius")?,
            avatar_font_size: env.size(&maps, "keyide.title-bar.avatar-font-size")?,
            avatar_foreground: color_of(&env, &maps, "keyide.title-bar.avatar-foreground")?,
            avatar_start: color_of(&env, &maps, "RecentProject.Color1.Avatar.Start")?,
            avatar_end: color_of(&env, &maps, "RecentProject.Color1.Avatar.End")?,
            home_icon_gap: env.size(&maps, "keyide.title-bar.home-icon-gap")?,
            window_button_width: env.size(&maps, "keyide.title-bar.window-button-width")?,
            controls_gap: env.size(&maps, "keyide.title-bar.controls-gap")?,
            profile_gap: env.size(&maps, "keyide.title-bar.profile-gap")?,
            run_newchat_gap: env.size(&maps, "keyide.title-bar.run-newchat-gap")?,
            newchat_divider_gap: env.size(&maps, "keyide.title-bar.newchat-divider-gap")?,
            newchat_search_gap: env.size(&maps, "keyide.title-bar.newchat-search-gap")?,
            toolbar_gap: env.size(&maps, "keyide.title-bar.toolbar-gap")?,
            split_height: env.size(&maps, "keyide.title-bar.split-height")?,
            separator_width: env.size(&maps, "keyide.title-bar.separator-width")?,
        },
        header: Header {
            height: env.size(&maps, "ToolWindow.Header.height")?,
            font_size: px((env.number(&maps, "keyide.ui.font-size")?
                + env.number(&maps, "ToolWindow.Header.font.size.offset")?)
                * env.scale()),
            label_insets: env.insets(&maps, "ToolWindow.Header.labelLeftRightInsets")?,
            tab_insets: env.insets(&maps, "ToolWindow.HeaderTab.leftRightInsets")?,
            background: color_of(&env, &maps, "ToolWindow.Header.inactiveBackground")?,
            border: color_of(&env, &maps, "ToolWindow.Header.borderColor")?,
            panel_background: color_of(&env, &maps, "ToolWindow.background")?,
            tab_hover: color_of(&env, &maps, "ToolWindow.HeaderTab.hoverInactiveBackground")?,
            foreground: color_of(&env, &maps, "DefaultTabs.underlinedTabForeground")?,
            tab_height: env.size(&maps, "keyide.header.tab-height")?,
            tab_radius: env.size(&maps, "keyide.header.tab-radius")?,
            tab_gap: env.size(&maps, "keyide.header.tab-gap")?,
            tab_padding: env.size(&maps, "keyide.header.tab-padding")?,
            tab_left: env.size(&maps, "keyide.header.tab-left")?,
            tab_selected_bg: color_of(&env, &maps, "keyide.header.tab-selected-bg")?,
            tab_selected_border: color_of(&env, &maps, "keyide.header.tab-selected-border")?,
            tab_selected_bg_focused: color_of(
                &env,
                &maps,
                "keyide.header.tab-selected-bg-focused",
            )?,
            tab_selected_border_focused: color_of(
                &env,
                &maps,
                "keyide.header.tab-selected-border-focused",
            )?,
        },
        tree: Tree {
            row_height: env.size(&maps, "Tree.rowHeight")?,
            insets: env.insets(&maps, "Tree.border")?,
            indent_step: env.size(&maps, "keyide.tree.indent-step")?,
            icon_offset: env.size(&maps, "keyide.tree.icon-offset")?,
            text_offset: env.size(&maps, "keyide.tree.text-offset")?,
            chevron_size: env.size(&maps, "keyide.tree.chevron-size")?,
            icon_size: env.size(&maps, "keyide.tree.icon-size")?,
            selection_radius: env.size(&maps, "keyide.tree.selection-radius")?,
            foreground: color_of(&env, &maps, "Tree.foreground")?,
            selected_foreground: color_of(&env, &maps, "Tree.selectionForeground")?,
            selected_background: color_of(&env, &maps, "Tree.selectionInactiveBackground")?,
            path_foreground: color_of(&env, &maps, "keyide.tree.path-foreground")?,
            chevron: color_of(&env, &maps, "keyide.tree.chevron")?,
            chevron_selected: color_of(&env, &maps, "keyide.tree.chevron-selected")?,
        },
        editor: Editor {
            tab_strip_height: env.size(&maps, "keyide.editor.tab-strip-height")?,
            chip_height: env.size(&maps, "keyide.editor.chip-height")?,
            chip_margin: env.size(&maps, "keyide.editor.chip-margin")?,
            chip_left: env.size(&maps, "keyide.editor.chip-left")?,
            chip_width: env.size(&maps, "keyide.editor.chip-width")?,
            chip_radius: env.size(&maps, "keyide.editor.chip-radius")?,
            chip_icon_offset: env.size(&maps, "keyide.editor.chip-icon-offset")?,
            chip_text_offset: env.size(&maps, "keyide.editor.chip-text-offset")?,
            chip_icon_size: env.size(&maps, "keyide.editor.chip-icon-size")?,
            line_pitch: env.size(&maps, "keyide.editor.line-pitch")?,
            gutter_width: env.size(&maps, "keyide.editor.gutter-width")?,
            gutter_gap: env.size(&maps, "keyide.editor.gutter-gap")?,
            chip_foreground: color_of(&env, &maps, "keyide.editor.chip-foreground")?,
            caret_row_bg: color_of(&env, &maps, "keyide.editor.caret-row-bg")?,
            gutter_separator: color_of(&env, &maps, "keyide.editor.gutter-separator")?,
            line_number_fg: color_of(&env, &maps, "keyide.editor.line-number-fg")?,
            line_number_fg_current: color_of(&env, &maps, "keyide.editor.line-number-fg-current")?,
            code_text: color_of(&env, &maps, "keyide.editor.code-foreground")?,
            tab_gap: env.size(&maps, "keyide.editor.tab-gap")?,
            tab_action_size: env.size(&maps, "keyide.editor.tab-action-size")?,
            tab_action_gap: env.size(&maps, "keyide.editor.tab-action-gap")?,
            tab_action_trailing: env.size(&maps, "keyide.editor.tab-action-trailing")?,
            dirty_marker: color_of(&env, &maps, "IconBadge.infoBackground")?,
            dirty_dot_size: env.size(&maps, "keyide.editor.dirty-dot-size")?,
            tab_unselected_blend: env.number(&maps, "EditorTabs.unselectedBlend")?,
            tab_unselected_alpha: env.number(&maps, "EditorTabs.unselectedAlpha")?,
            under_tabs_border: color_of(&env, &maps, "EditorTabs.underTabsBorderColor")?,
            chip_bg_active: color_of(&env, &maps, "EditorTabs.underlinedTabBackground")?,
            chip_border_active: color_of(&env, &maps, "EditorTabs.underlinedBorderColor")?,
            chip_bg_inactive: color_of(&env, &maps, "EditorTabs.inactiveUnderlinedTabBackground")?,
            chip_border_inactive: color_of(
                &env,
                &maps,
                "EditorTabs.inactiveUnderlinedTabBorderColor",
            )?,
            chip_hover: color_of(&env, &maps, "EditorTabs.hoverBackground")?,
            empty_hint_font_size: env.size(&maps, "keyide.editor.empty-hint-font-size")?,
            empty_hint_line_pitch: env.size(&maps, "keyide.editor.empty-hint-line-pitch")?,
            empty_hint_gap: env.size(&maps, "keyide.editor.empty-hint-gap")?,
            empty_hint_baseline_lift: env.size(&maps, "keyide.editor.empty-hint-baseline-lift")?,
            empty_hint_label_foreground: color_of(
                &env,
                &maps,
                "keyide.editor.empty-hint-label-foreground",
            )?,
            empty_hint_shortcut_foreground: color_of(
                &env,
                &maps,
                "keyide.editor.empty-hint-shortcut-foreground",
            )?,
            find_bar_bg: color_of(&env, &maps, "keyide.editor.find-bar-bg")?,
            find_bar_border: color_of(&env, &maps, "keyide.editor.find-bar-border")?,
            find_match_mark: color_of(&env, &maps, "keyide.editor.find-match-mark")?,
        },
        drag: DragPreview {
            area_background: color_of(&env, &maps, "keyide.drag.area-background")?,
            rail_separator: color_of(&env, &maps, "keyide.drag.rail-separator")?,
            slot_background: color_of(&env, &maps, "keyide.drag.slot-background")?,
            slot_border: color_of(&env, &maps, "keyide.drag.slot-border")?,
            slot_border_width: env.size(&maps, "keyide.drag.slot-border-width")?,
            slot_dash_length: env.size(&maps, "keyide.drag.slot-dash-length")?,
            slot_dash_gap: env.size(&maps, "keyide.drag.slot-dash-gap")?,
            thumbnail_background: color_of(&env, &maps, "keyide.drag.thumbnail-background")?,
            thumbnail_foreground: color_of(&env, &maps, "keyide.drag.thumbnail-foreground")?,
            thumbnail_opacity: env.number(&maps, "keyide.drag.thumbnail-opacity")?,
            tooltip_background: color_of(&env, &maps, "keyide.drag.tooltip-background")?,
            tooltip_foreground: color_of(&env, &maps, "keyide.drag.tooltip-foreground")?,
            tooltip_font_size: env.size(&maps, "keyide.drag.tooltip-font-size")?,
            tooltip_height: env.size(&maps, "keyide.drag.tooltip-height")?,
            tooltip_width: env.size(&maps, "keyide.drag.tooltip-width")?,
            tooltip_radius: env.size(&maps, "keyide.drag.tooltip-radius")?,
        },
        settings: Settings {
            width: env.size(&maps, "keyide.settings.width")?,
            height: env.size(&maps, "keyide.settings.height")?,
            sidebar_width: env.size(&maps, "keyide.settings.sidebar-width")?,
            radius: env.size(&maps, "keyide.settings.radius")?,
            sidebar_bg: color_of(&env, &maps, "keyide.settings.sidebar-bg")?,
            content_bg: color_of(&env, &maps, "keyide.settings.content-bg")?,
            footer_bg: color_of(&env, &maps, "keyide.settings.footer-bg")?,
            titlebar_bg: color_of(&env, &maps, "keyide.settings.titlebar-bg")?,
            menu_bg: color_of(&env, &maps, "keyide.settings.menu-bg")?,
            menu_border: color_of(&env, &maps, "keyide.settings.menu-border")?,
            menu_secondary: color_of(&env, &maps, "keyide.settings.menu-secondary")?,
            border: color_of(&env, &maps, "keyide.settings.border")?,
            input_bg: color_of(&env, &maps, "keyide.settings.input-bg")?,
            input_border: color_of(&env, &maps, "keyide.settings.input-border")?,
            row_selected_bg: color_of(&env, &maps, "keyide.settings.row-selected-bg")?,
            row_selected_border: color_of(&env, &maps, "keyide.settings.row-selected-border")?,
            row_hover_bg: color_of(&env, &maps, "keyide.settings.row-hover-bg")?,
            accent: color_of(&env, &maps, "keyide.settings.accent")?,
            accent_hover: color_of(&env, &maps, "keyide.settings.accent-hover")?,
            accent_foreground: color_of(&env, &maps, "keyide.settings.accent-foreground")?,
            link: color_of(&env, &maps, "keyide.settings.link")?,
            link_hover: color_of(&env, &maps, "keyide.settings.link-hover")?,
            text: color_of(&env, &maps, "keyide.settings.text")?,
            text_muted: color_of(&env, &maps, "keyide.settings.text-muted")?,
            text_disabled: color_of(&env, &maps, "keyide.settings.text-disabled")?,
            icon: color_of(&env, &maps, "keyide.settings.icon")?,
            scope_icon: color_of(&env, &maps, "keyide.settings.scope-icon")?,
            scrollbar_thumb: color_of(&env, &maps, "keyide.settings.scrollbar-thumb")?,
            text_secondary: color_of(&env, &maps, "keyide.settings.text-secondary")?,
            control_bg: color_of(&env, &maps, "keyide.settings.control-bg")?,
            control_border: color_of(&env, &maps, "keyide.settings.control-border")?,
            checkbox_checked: color_of(&env, &maps, "keyide.settings.checkbox-checked")?,
            control_disabled_bg: color_of(&env, &maps, "keyide.settings.control-disabled-bg")?,
            error: color_of(&env, &maps, "keyide.settings.error")?,
        },
        vcs: Vcs {
            modified: color_of(&env, &maps, "keyide.vcs.modified")?,
            added: color_of(&env, &maps, "keyide.vcs.added")?,
            deleted: color_of(&env, &maps, "keyide.vcs.deleted")?,
            untracked: color_of(&env, &maps, "keyide.vcs.untracked")?,
            renamed: color_of(&env, &maps, "keyide.vcs.renamed")?,
            conflicted: color_of(&env, &maps, "keyide.vcs.conflicted")?,
            added_lines: color_of(&env, &maps, "keyide.vcs.added-lines")?,
            deleted_lines: color_of(&env, &maps, "keyide.vcs.deleted-lines")?,
            modified_lines: color_of(&env, &maps, "keyide.vcs.modified-lines")?,
            diff_separator_bg: color_of(&env, &maps, "keyide.vcs.diff-separator-bg")?,
            commit_editor_bg: color_of(&env, &maps, "keyide.vcs.commit-editor-bg")?,
            diff_inserted_bg: color_of(&env, &maps, "keyide.vcs.diff-inserted-bg")?,
            diff_deleted_bg: color_of(&env, &maps, "keyide.vcs.diff-deleted-bg")?,
            diff_modified_bg: color_of(&env, &maps, "keyide.vcs.diff-modified-bg")?,
            diff_conflict_bg: color_of(&env, &maps, "keyide.vcs.diff-conflict-bg")?,
            diff_content_bg: color_of(&env, &maps, "keyide.vcs.diff-content-bg")?,
            diff_header_bg: color_of(&env, &maps, "keyide.vcs.diff-header-bg")?,
            diff_header_border: color_of(&env, &maps, "keyide.vcs.diff-header-border")?,
        },
    })
}

/// `alt` 段叠在 `components` 段之上，未声明的键保持常态值——与 IntelliJ 的 alt 覆盖同构。
fn alt_overlay(section: &IdeSection) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = section
        .components
        .iter()
        .filter(|(k, _)| !is_note(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    out.extend(
        section
            .alt
            .iter()
            .filter(|(k, _)| !is_note(k))
            .map(|(k, v)| (k.clone(), v.clone())),
    );
    out
}

/// 单份主题 → 常态 + 设置覆盖档两份令牌。`defaults` 是内置主题，负责逐键回退。
pub fn resolve(theme: &Theme, defaults: &IdeSection) -> Result<IdeTheme, Error> {
    let section = theme
        .ide
        .as_ref()
        .ok_or_else(|| Error::NoIdeSection(theme.name.clone()))?;
    let env = Env {
        sections: [section, defaults],
    };
    let syntax_color = |key: &str| -> Result<Hsla, Error> {
        let token = section
            .syntax
            .get(key)
            .or_else(|| defaults.syntax.get(key))
            .ok_or_else(|| Error::MissingKey(format!("syntax.{key}")))?;
        env.color(token)
    };
    let syntax = Syntax {
        keyword: syntax_color("keyword")?,
        string: syntax_color("string")?,
        string_escape: syntax_color("string_escape")?,
        comment: syntax_color("comment")?,
        doc_comment: syntax_color("doc_comment")?,
        number: syntax_color("number")?,
        boolean: syntax_color("boolean")?,
        function: syntax_color("function")?,
        type_name: syntax_color("type")?,
        constant: syntax_color("constant")?,
        variable: syntax_color("variable")?,
        field: syntax_color("field")?,
        operator: syntax_color("operator")?,
        punctuation: syntax_color("punctuation")?,
    };
    Ok(IdeTheme {
        name: theme.name.clone(),
        mode: theme.mode,
        active: parts(section, defaults, &section.components)?,
        alt: parts(section, defaults, &alt_overlay(section))?,
        syntax,
    })
}

/// 整个主题文件里 keyide 能用的主题。没有 `ide` 段的条目属于纯 gpui-kit 主题，跳过。
pub fn build(set: &ThemeSet, defaults: &IdeSection) -> Result<Vec<IdeTheme>, Error> {
    set.themes
        .iter()
        .filter(|t| t.ide.is_some())
        .map(|t| resolve(t, defaults))
        .collect()
}

/// 表里写了却没人读的部件键。非空说明抄了个不生效的值——只在守卫测试里用。
#[cfg(test)]
pub fn unread_keys(theme: &Theme) -> Vec<String> {
    theme
        .ide
        .as_ref()
        .map(|s| {
            s.components
                .keys()
                .filter(|k| {
                    !is_note(k)
                        && !Stripe::KEYS.contains(&k.as_str())
                        && !Chrome::KEYS.contains(&k.as_str())
                        && !TitleBar::KEYS.contains(&k.as_str())
                        && !Header::KEYS.contains(&k.as_str())
                        && !Tree::KEYS.contains(&k.as_str())
                        && !Editor::KEYS.contains(&k.as_str())
                        && !DragPreview::KEYS.contains(&k.as_str())
                        && !Settings::KEYS.contains(&k.as_str())
                        && !Vcs::KEYS.contains(&k.as_str())
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// 语法映射里写了却没人读的 token。只在守卫测试里用。
#[cfg(test)]
pub fn unread_syntax_keys(theme: &Theme) -> Vec<String> {
    theme
        .ide
        .as_ref()
        .map(|s| {
            s.syntax
                .keys()
                .filter(|k| !is_note(k) && !Syntax::KEYS.contains(&k.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// 断言用：把颜色还原成整数比较。HSL↔RGB 往返有位误差，所以按通道 ±1 容差。
/// `hex` 写成 `0xrrggbbaa`，跟主题 JSON 里的颜色字面量同一个顺序，别写反。
pub fn close_to(actual: Hsla, hex: u32) -> bool {
    use keyide_ui::api::kit::Rgba;
    let actual = Rgba::from(actual);
    let byte = |v: f32| (v * 255.0).round() as i32;
    let want = [
        (hex >> 24) & 0xff,
        (hex >> 16) & 0xff,
        (hex >> 8) & 0xff,
        hex & 0xff,
    ];
    [
        byte(actual.r),
        byte(actual.g),
        byte(actual.b),
        byte(actual.a),
    ]
    .iter()
    .zip(want)
    .all(|(got, w)| (got - w as i32).abs() <= 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_ui::api::kit::Rgba;

    fn section(json: &str) -> IdeSection {
        keyide_platform::serde_json::from_str(json).expect("测试夹具必须是合法 ide 段")
    }

    fn theme(ide: &str) -> Theme {
        keyide_platform::serde_json::from_str(&format!(
            r#"{{"name":"T","mode":"dark","ide":{ide}}}"#
        ))
        .expect("测试夹具必须是合法 theme")
    }

    /// 够跑通全部尺寸键与颜色键的最小默认主题。别名链只留测得到的那条，颜色值与内置主题等价。
    fn defaults() -> IdeSection {
        section(
            r##"{
              "scale": 1.0,
              "palette": { "gray-30": "#26282C", "gray-10": "#191A1C", "white": "#FFFFFF", "gray-120": "#C3C5CB", "green-90": "#4E9D6C", "green-80": "#338555", "red-80": "#C54E58" },
              "alias": { "layer-1-bg": "gray-30", "main-window-bg": "layer-1-bg", "icon-default-stroke": "gray-120", "icon-green-stroke": "green-90", "icon-over-accent": "white", "text-default": "white", "toolbar-bg-hovered": "white/9", "toolbar-bg-pressed": "white/16", "toolbar-border": "white/13" },
              "syntax": { "keyword": "white", "string": "white", "string_escape": "white", "comment": "white", "doc_comment": "white", "number": "white", "boolean": "white", "function": "white", "type": "white", "constant": "white", "variable": "white", "field": "white", "operator": "white", "punctuation": "white" },
              "components": {
                "keyide.stripe.width": "41",
                "keyide.stripe.cell-height": "40",
                "keyide.stripe.icon-size": "20",
                "keyide.stripe.separator-width": "24",
                "keyide.stripe.separator-height": "1",
                "keyide.stripe.separator-box-height": "11",
                "keyide.stripe.highlight-size": "30",
                "keyide.stripe.highlight-inset": "5",
                "keyide.stripe.highlight-radius": "6",
                "keyide.stripe.focused-bg": "#3871E1",
                "keyide.chrome.title-bar-height": "40",
                "keyide.chrome.status-bar-height": "32",
                "StatusBar.topBorderWidth": "0",
                "StatusBar.background": "main-window-bg",
                "keyide.islands.gap": "5",
                "keyide.islands.radius": "10",
                "keyide.title-bar.foreground": "text-default",
                "keyide.title-bar.menu-font-size": "12",
                "keyide.title-bar.icon": "icon-default-stroke",
                "keyide.title-bar.window-foreground": "icon-over-accent",
                "keyide.title-bar.run-green": "icon-green-stroke",
                "keyide.title-bar.running-background": "green-80",
                "keyide.title-bar.stop-background": "red-80",
                "keyide.title-bar.running-foreground": "white",
                "TitlePane.Button.hoverBackground": "toolbar-bg-hovered",
                "MainToolbar.Icon.pressedBackground": "toolbar-bg-pressed",
                "MainToolbar.separatorColor": "toolbar-border",
                "MainToolbar.background": "main-window-bg",
                "MainToolbar.fontSizeOffset": "0",
                "RecentProject.MainToolbarGradient.width": "600",
                "RecentProject.MainToolbarGradient.height": "300",
                "RecentProject.Color1.MainToolbarGradientStart": "#664832",
                "RecentProject.Color9.MainToolbarGradientStart": "#48314A",
                "RecentProject.Color1.Avatar.Start": "#E08855",
                "RecentProject.Color1.Avatar.End": "#E9806F",
                "keyide.title-bar.open-gradient-left": "97",
                "keyide.title-bar.home-gradient-left": "96",
                "keyide.title-bar.logo-size": "16",
                "keyide.title-bar.logo-inset": "12",
                "keyide.title-bar.header-gap": "16",
                "keyide.title-bar.button-size": "30",
                "keyide.title-bar.icon-size-small": "16",
                "keyide.title-bar.icon-size-large": "20",
                "keyide.title-bar.button-radius": "8",
                "keyide.title-bar.button-gap": "4",
                "keyide.title-bar.toolbar-inset-left": "14",
                "keyide.title-bar.toolbar-top-pad": "2",
                "keyide.title-bar.combo-padding": "5",
                "keyide.title-bar.menu-item-padding-x": "6",
                "keyide.title-bar.menu-panel-extra": "0",
                "keyide.title-bar.combo-gap": "14",
                "keyide.title-bar.combo-icon-gap": "5",
                "keyide.title-bar.combo-chevron-gap": "2",
                "keyide.title-bar.avatar-size": "20",
                "keyide.title-bar.avatar-radius": "4",
                "keyide.title-bar.avatar-font-size": "13",
                "keyide.title-bar.avatar-foreground": "white",
                "keyide.title-bar.home-icon-gap": "9",
                "keyide.title-bar.window-button-width": "47",
                "keyide.title-bar.controls-gap": "8",
                "keyide.title-bar.profile-gap": "20",
                "keyide.title-bar.run-newchat-gap": "55",
                "keyide.title-bar.newchat-divider-gap": "6",
                "keyide.title-bar.newchat-search-gap": "3",
                "keyide.title-bar.toolbar-gap": "10",
                "keyide.title-bar.split-height": "20",
                "keyide.title-bar.separator-width": "1",
                "ToolWindow.Header.height": "41",
                "keyide.ui.font-size": "13",
                "ToolWindow.Header.font.size.offset": "0",
                "ToolWindow.Header.labelLeftRightInsets": "0,12,0,16",
                "ToolWindow.HeaderTab.leftRightInsets": "0,12,0,12",
                "ToolWindow.Stripe.background": "main-window-bg",
                "ToolWindow.Stripe.separatorColor": "white/13",
                "ToolWindow.Button.foreground": "gray-30",
                "ToolWindow.Button.selectedForeground": "white",
                "ActionButton.pressedBackground": "white/16",
                "ActionButton.hoverBackground": "white/9",
                "ToolWindow.Header.inactiveBackground": "gray-10",
                "ToolWindow.Header.borderColor": "gray-30",
                "ToolWindow.background": "gray-10",
                "ToolWindow.HeaderTab.hoverInactiveBackground": "white/9",
                "DefaultTabs.underlinedTabForeground": "white",
                "keyide.header.tab-height": "28",
                "keyide.header.tab-radius": "6",
                "keyide.header.tab-gap": "4",
                "keyide.header.tab-padding": "6",
                "keyide.header.tab-left": "8",
                "keyide.header.tab-selected-bg": "#26282C",
                "keyide.header.tab-selected-border": "#40434A",
                "keyide.header.tab-selected-bg-focused": "#233558",
                "keyide.header.tab-selected-border-focused": "#2E4D89",
                "Tree.rowHeight": "24",
                "Tree.border": "4,12,4,12",
                "keyide.tree.indent-step": "19",
                "keyide.tree.icon-offset": "21",
                "keyide.tree.text-offset": "40",
                "keyide.tree.chevron-size": "16",
                "keyide.tree.icon-size": "16",
                "keyide.tree.selection-radius": "4",
                "Tree.foreground": "white",
                "Tree.selectionForeground": "white",
                "Tree.selectionInactiveBackground": "gray-30",
                "keyide.tree.path-foreground": "white",
                "keyide.tree.chevron": "white",
                "keyide.tree.chevron-selected": "white",
                "keyide.editor.tab-strip-height": "41",
                "keyide.editor.chip-height": "28",
                "keyide.editor.chip-margin": "6",
                "keyide.editor.chip-left": "5",
                "keyide.editor.chip-width": "94",
                "keyide.editor.chip-radius": "3",
                "keyide.editor.chip-icon-offset": "9",
                "keyide.editor.chip-text-offset": "29",
                "keyide.editor.chip-icon-size": "16",
                "keyide.editor.line-pitch": "22",
                "keyide.editor.gutter-width": "70",
                "keyide.editor.gutter-gap": "28",
                "keyide.editor.chip-foreground": "white",
                "keyide.editor.caret-row-bg": "#1F2024",
                "keyide.editor.gutter-separator": "#323438",
                "keyide.editor.line-number-fg": "#4B5059",
                "keyide.editor.line-number-fg-current": "#9A9FA7",
                "keyide.editor.code-foreground": "#BCBEC4",
                "keyide.editor.tab-gap": "8",
                "keyide.editor.tab-action-size": "16",
                "keyide.editor.tab-action-gap": "4",
                "keyide.editor.tab-action-trailing": "4",
                "keyide.editor.dirty-dot-size": "6",
                "keyide.editor.empty-hint-font-size": "16",
                "keyide.editor.empty-hint-line-pitch": "39",
                "keyide.editor.empty-hint-gap": "8",
                "keyide.editor.empty-hint-baseline-lift": "24",
                "keyide.editor.empty-hint-label-foreground": "#73767C",
                "keyide.editor.empty-hint-shortcut-foreground": "#9FA2A8",
                "keyide.editor.find-bar-bg": "#212326",
                "keyide.editor.find-bar-border": "#26282C",
                "keyide.editor.find-match-mark": "#72D6D6",
                "keyide.drag.area-background": "#366ACF4D",
                "keyide.drag.rail-separator": "#3871E1",
                "keyide.drag.slot-background": "#3671E580",
                "keyide.drag.slot-border": "#3871E1",
                "keyide.drag.slot-border-width": "1",
                "keyide.drag.slot-dash-length": "4",
                "keyide.drag.slot-dash-gap": "4",
                "keyide.drag.thumbnail-background": "#40434A",
                "keyide.drag.thumbnail-foreground": "#C3C5CB",
                "keyide.drag.thumbnail-opacity": "0.85",
                "keyide.drag.tooltip-background": "#33353B",
                "keyide.drag.tooltip-foreground": "#D1D3D9",
                "keyide.drag.tooltip-font-size": "12",
                "keyide.drag.tooltip-height": "34",
                "keyide.drag.tooltip-width": "104",
                "keyide.drag.tooltip-radius": "4",
                "keyide.vcs.modified": "#70AEFF",
                "keyide.vcs.added": "#73BD79",
                "keyide.vcs.deleted": "#6F737A",
                "keyide.vcs.untracked": "#E88F89",
                "keyide.vcs.renamed": "#70AEFF",
                "keyide.vcs.conflicted": "#DE6A66",
                "keyide.vcs.added-lines": "#549159",
                "keyide.vcs.deleted-lines": "#868A91",
                "keyide.vcs.modified-lines": "#375FAD",
                "keyide.vcs.diff-separator-bg": "#2B2D30",
                "keyide.vcs.commit-editor-bg": "#2B2D30",
                "keyide.vcs.diff-inserted-bg": "#294436",
                "keyide.vcs.diff-deleted-bg": "#484A4A",
                "keyide.vcs.diff-modified-bg": "#385570",
                "keyide.vcs.diff-conflict-bg": "#45302B",
                "keyide.vcs.diff-content-bg": "#2B2D30",
                "keyide.vcs.diff-header-bg": "gray-20",
                "keyide.vcs.diff-header-border": "gray-30",
                "IconBadge.infoBackground": "#548AF7",
                "EditorTabs.underTabsBorderColor": "gray-30",
                "EditorTabs.underlinedTabBackground": "#233558",
                "EditorTabs.underlinedBorderColor": "#2E4D89",
                "EditorTabs.inactiveUnderlinedTabBackground": "gray-30",
                "EditorTabs.inactiveUnderlinedTabBorderColor": "#40434A",
                "EditorTabs.hoverBackground": "white/9",
                "EditorTabs.unselectedBlend": "0.7",
                "EditorTabs.unselectedAlpha": "0.75",
                "keyide.settings.width": "884", "keyide.settings.height": "692", "keyide.settings.sidebar-width": "256", "keyide.settings.radius": "8", "keyide.settings.sidebar-bg": "#191A1C", "keyide.settings.content-bg": "#191A1C", "keyide.settings.footer-bg": "#191A1C", "keyide.settings.titlebar-bg": "#191A1C", "keyide.settings.menu-bg": "#26282C", "keyide.settings.menu-border": "#33353B", "keyide.settings.menu-secondary": "#73767C", "keyide.settings.border": "#26282C", "keyide.settings.input-bg": "#191A1C", "keyide.settings.input-border": "#40434A", "keyide.settings.row-selected-bg": "#2A4371", "keyide.settings.row-selected-border": "#2E4D89", "keyide.settings.row-hover-bg": "#FFFFFF10", "keyide.settings.accent": "#3871E1", "keyide.settings.accent-hover": "#538AF9", "keyide.settings.accent-foreground": "#FFFFFF", "keyide.settings.link": "#71A1FE", "keyide.settings.link-hover": "#538AF9", "keyide.settings.text": "#D1D3D9", "keyide.settings.text-muted": "#9FA2A8", "keyide.settings.text-disabled": "#4C4F56", "keyide.settings.icon": "#C3C5CB", "keyide.settings.scope-icon": "#6F737A", "keyide.settings.scrollbar-thumb": "#80808059", "keyide.settings.text-secondary": "#73767C", "keyide.settings.control-bg": "#2B2D30", "keyide.settings.control-border": "#5A5D63", "keyide.settings.checkbox-checked": "#3574F0", "keyide.settings.control-disabled-bg": "#393B40", "keyide.settings.error": "#F57E84"
              }
            }"##,
        )
    }

    const FULL: &str = r##"{
      "scale": 1.0,
      "palette": { "gray-30": "#26282C", "gray-10": "#191A1C", "gray-20": "#212326", "gray-40": "#33353B", "gray-80": "#73767C", "gray-100": "#9FA2A8", "gray-120": "#C3C5CB", "gray-130": "#D1D3D9", "white": "#FFFFFF", "blue-40": "#233558", "blue-60": "#2E4D89", "gray-50": "#40434A", "editor-text": "#BCBEC4", "blue-80": "#3871E1", "green-90": "#4E9D6C", "green-80": "#338555", "red-80": "#C54E58", "transparent-white-20": "#FFFFFF17", "transparent-white-30": "#FFFFFF21", "transparent-white-40": "#FFFFFF29", "gradient-1": "#664832", "gradient-9": "#48314A", "avatar-1-start": "#E08855", "avatar-1-end": "#E9806F" },
      "alias": { "layer-1-bg": "gray-30", "main-window-bg": "layer-1-bg", "main-window-bg-alt": "gray-40", "layer-0-bg": "gray-10", "tool-window-bg": "layer-0-bg", "tool-window-bg-alt": "gray-20", "layer-0-border": "gray-30", "tool-window-border": "layer-0-border", "editor-border-alt": "gray-40", "editor-border": "layer-0-border", "tab-selected-bg-active": "blue-40", "tab-selected-border-active": "blue-60", "tab-selected-bg-inactive": "gray-30", "tab-selected-border-inactive": "gray-50", "accent-brand-bg": "blue-80", "core-bg-transparent-hovered": "transparent-white-20", "tab-bg-hovered": "core-bg-transparent-hovered", "toolbar-bg-hovered": "transparent-white-20", "toolbar-bg-pressed": "transparent-white-40", "toolbar-border": "transparent-white-30", "icon-default-stroke": "gray-120", "icon-green-stroke": "green-90", "icon-over-accent": "white", "text-default": "gray-130", "selection-bg-inactive": "gray-40", "text-secondary": "gray-80", "text-muted": "gray-100" },
      "components": {
        "keyide.stripe.width": "41",
        "keyide.stripe.cell-height": "40",
        "keyide.stripe.icon-size": "20",
        "keyide.stripe.separator-width": "24",
        "keyide.stripe.separator-height": "1",
        "keyide.stripe.separator-box-height": "11",
        "keyide.stripe.highlight-size": "30",
        "keyide.stripe.highlight-inset": "5",
        "keyide.stripe.highlight-radius": "6",
        "keyide.stripe.focused-bg": "blue-80",
        "keyide.chrome.title-bar-height": "40",
        "keyide.chrome.status-bar-height": "32",
        "StatusBar.topBorderWidth": "0",
        "StatusBar.background": "main-window-bg",
        "keyide.islands.gap": "5",
        "keyide.islands.radius": "10",
        "keyide.title-bar.foreground": "text-default",
        "keyide.title-bar.menu-font-size": "12",
        "keyide.title-bar.icon": "icon-default-stroke",
        "keyide.title-bar.window-foreground": "icon-over-accent",
        "keyide.title-bar.run-green": "icon-green-stroke",
        "keyide.title-bar.running-background": "green-80",
        "keyide.title-bar.stop-background": "red-80",
        "keyide.title-bar.running-foreground": "white",
        "TitlePane.Button.hoverBackground": "toolbar-bg-hovered",
        "MainToolbar.Icon.pressedBackground": "toolbar-bg-pressed",
        "MainToolbar.separatorColor": "toolbar-border",
        "MainToolbar.background": "main-window-bg",
        "MainToolbar.fontSizeOffset": "0",
        "RecentProject.MainToolbarGradient.width": "600",
        "RecentProject.MainToolbarGradient.height": "300",
        "RecentProject.Color1.MainToolbarGradientStart": "gradient-1",
        "RecentProject.Color9.MainToolbarGradientStart": "gradient-9",
        "RecentProject.Color1.Avatar.Start": "avatar-1-start",
        "RecentProject.Color1.Avatar.End": "avatar-1-end",
        "keyide.title-bar.open-gradient-left": "97",
        "keyide.title-bar.home-gradient-left": "96",
        "keyide.title-bar.logo-size": "16",
        "keyide.title-bar.logo-inset": "12",
        "keyide.title-bar.header-gap": "16",
        "keyide.title-bar.button-size": "30",
        "keyide.title-bar.icon-size-small": "16",
        "keyide.title-bar.icon-size-large": "20",
        "keyide.title-bar.button-radius": "8",
        "keyide.title-bar.button-gap": "4",
        "keyide.title-bar.toolbar-inset-left": "14",
        "keyide.title-bar.toolbar-top-pad": "2",
        "keyide.title-bar.combo-padding": "5",
        "keyide.title-bar.menu-item-padding-x": "6",
        "keyide.title-bar.menu-panel-extra": "0",
        "keyide.title-bar.combo-gap": "14",
        "keyide.title-bar.combo-icon-gap": "5",
        "keyide.title-bar.combo-chevron-gap": "2",
        "keyide.title-bar.avatar-size": "20",
        "keyide.title-bar.avatar-radius": "4",
        "keyide.title-bar.avatar-font-size": "13",
        "keyide.title-bar.avatar-foreground": "icon-over-accent",
        "keyide.title-bar.home-icon-gap": "9",
        "keyide.title-bar.window-button-width": "47",
        "keyide.title-bar.controls-gap": "8",
        "keyide.title-bar.profile-gap": "20",
        "keyide.title-bar.run-newchat-gap": "55",
        "keyide.title-bar.newchat-divider-gap": "6",
        "keyide.title-bar.newchat-search-gap": "3",
        "keyide.title-bar.toolbar-gap": "10",
        "keyide.title-bar.split-height": "20",
        "keyide.title-bar.separator-width": "1",
        "ToolWindow.Stripe.background": "main-window-bg",
        "ToolWindow.Stripe.separatorColor": "white/13",
        "ToolWindow.Button.foreground": "gray-30",
        "ToolWindow.Button.selectedForeground": "white",
        "ActionButton.pressedBackground": "toolbar-bg-pressed",
        "ActionButton.hoverBackground": "toolbar-bg-hovered",
        "ToolWindow.Header.height": "41",
        "keyide.ui.font-size": "13",
        "ToolWindow.Header.font.size.offset": "0",
        "ToolWindow.Header.labelLeftRightInsets": "0,12,0,16",
        "ToolWindow.HeaderTab.leftRightInsets": "0,12,0,12",
        "ToolWindow.Header.inactiveBackground": "tool-window-bg",
        "ToolWindow.Header.borderColor": "tool-window-border",
        "ToolWindow.background": "tool-window-bg",
        "ToolWindow.HeaderTab.hoverInactiveBackground": "tab-bg-hovered",
        "DefaultTabs.underlinedTabForeground": "text-default",
        "keyide.header.tab-height": "28",
        "keyide.header.tab-radius": "6",
        "keyide.header.tab-gap": "4",
        "keyide.header.tab-padding": "6",
        "keyide.header.tab-left": "8",
        "keyide.header.tab-selected-bg": "tab-selected-bg-inactive",
        "keyide.header.tab-selected-border": "tab-selected-border-inactive",
        "keyide.header.tab-selected-bg-focused": "tab-selected-bg-active",
        "keyide.header.tab-selected-border-focused": "tab-selected-border-active",
        "Tree.rowHeight": "24",
        "Tree.border": "4,12,4,12",
        "keyide.tree.indent-step": "19",
        "keyide.tree.icon-offset": "21",
        "keyide.tree.text-offset": "40",
        "keyide.tree.chevron-size": "16",
        "keyide.tree.icon-size": "16",
        "keyide.tree.selection-radius": "4",
        "Tree.foreground": "text-default",
        "Tree.selectionForeground": "text-default",
        "Tree.selectionInactiveBackground": "selection-bg-inactive",
        "keyide.tree.path-foreground": "text-secondary",
        "keyide.tree.chevron": "#84868C",
        "keyide.tree.chevron-selected": "#A1A5AC",
        "keyide.editor.tab-strip-height": "41",
        "keyide.editor.chip-height": "28",
        "keyide.editor.chip-margin": "6",
        "keyide.editor.chip-left": "5",
        "keyide.editor.chip-width": "94",
        "keyide.editor.chip-radius": "3",
        "keyide.editor.chip-icon-offset": "9",
        "keyide.editor.chip-text-offset": "29",
        "keyide.editor.chip-icon-size": "16",
        "keyide.editor.line-pitch": "22",
        "keyide.editor.gutter-width": "70",
        "keyide.editor.gutter-gap": "28",
        "keyide.editor.gutter-separator": "#323438",
        "keyide.editor.line-number-fg": "#4B5059",
        "keyide.editor.line-number-fg-current": "#9A9FA7",
        "keyide.editor.caret-row-bg": "#1F2024",
        "keyide.editor.code-foreground": "editor-text",
        "keyide.editor.chip-foreground": "text-default",
        "keyide.editor.empty-hint-font-size": "16",
        "keyide.editor.empty-hint-line-pitch": "39",
        "keyide.editor.empty-hint-gap": "8",
        "keyide.editor.empty-hint-baseline-lift": "24",
        "keyide.editor.empty-hint-label-foreground": "text-secondary",
        "keyide.editor.empty-hint-shortcut-foreground": "text-muted",
        "keyide.editor.find-bar-bg": "gray-20",
        "keyide.editor.find-bar-border": "gray-30",
        "keyide.editor.find-match-mark": "#72D6D6",
        "keyide.drag.area-background": "#366ACF4D",
        "keyide.drag.rail-separator": "blue-80",
        "keyide.drag.slot-background": "#3671E580",
        "keyide.drag.slot-border": "blue-80",
        "keyide.drag.slot-border-width": "1",
        "keyide.drag.slot-dash-length": "4",
        "keyide.drag.slot-dash-gap": "4",
        "keyide.drag.thumbnail-background": "gray-50",
        "keyide.drag.thumbnail-foreground": "icon-default-stroke",
        "keyide.drag.thumbnail-opacity": "0.85",
        "keyide.drag.tooltip-background": "gray-40",
        "keyide.drag.tooltip-foreground": "text-default",
        "keyide.drag.tooltip-font-size": "12",
        "keyide.drag.tooltip-height": "34",
        "keyide.drag.tooltip-width": "104",
        "keyide.drag.tooltip-radius": "4",
        "EditorTabs.underTabsBorderColor": "editor-border",
        "EditorTabs.underlinedTabBackground": "tab-selected-bg-active",
        "EditorTabs.underlinedBorderColor": "tab-selected-border-active",
        "EditorTabs.inactiveUnderlinedTabBackground": "tab-selected-bg-inactive",
        "EditorTabs.inactiveUnderlinedTabBorderColor": "tab-selected-border-inactive",
        "EditorTabs.hoverBackground": "tab-bg-hovered",
        "keyide.vcs.modified": "#70AEFF",
        "keyide.vcs.added": "#73BD79",
        "keyide.vcs.deleted": "#6F737A",
        "keyide.vcs.untracked": "#E88F89",
        "keyide.vcs.renamed": "#70AEFF",
        "keyide.vcs.conflicted": "#DE6A66",
        "keyide.vcs.added-lines": "#549159",
        "keyide.vcs.deleted-lines": "#868A91",
        "keyide.vcs.modified-lines": "#375FAD",
        "keyide.vcs.diff-separator-bg": "#2B2D30",
        "keyide.vcs.commit-editor-bg": "#2B2D30",
        "keyide.vcs.diff-inserted-bg": "#294436",
        "keyide.vcs.diff-deleted-bg": "#484A4A",
        "keyide.vcs.diff-modified-bg": "#385570",
        "keyide.vcs.diff-conflict-bg": "#45302B",
        "keyide.vcs.diff-content-bg": "#2B2D30",
        "keyide.vcs.diff-header-bg": "gray-20",
        "keyide.vcs.diff-header-border": "gray-30",
        "keyide.settings.width": "884", "keyide.settings.height": "692", "keyide.settings.sidebar-width": "256", "keyide.settings.radius": "8", "keyide.settings.sidebar-bg": "#191A1C", "keyide.settings.content-bg": "#191A1C", "keyide.settings.footer-bg": "#191A1C", "keyide.settings.titlebar-bg": "#191A1C", "keyide.settings.menu-bg": "#26282C", "keyide.settings.menu-border": "#33353B", "keyide.settings.menu-secondary": "#73767C", "keyide.settings.border": "#26282C", "keyide.settings.input-bg": "#191A1C", "keyide.settings.input-border": "#40434A", "keyide.settings.row-selected-bg": "#2A4371", "keyide.settings.row-selected-border": "#2E4D89", "keyide.settings.row-hover-bg": "#FFFFFF10", "keyide.settings.accent": "#3871E1", "keyide.settings.accent-hover": "#538AF9", "keyide.settings.accent-foreground": "#FFFFFF", "keyide.settings.link": "#71A1FE", "keyide.settings.link-hover": "#538AF9", "keyide.settings.text": "#D1D3D9", "keyide.settings.text-muted": "#9FA2A8", "keyide.settings.text-disabled": "#4C4F56", "keyide.settings.icon": "#C3C5CB", "keyide.settings.scope-icon": "#6F737A", "keyide.settings.scrollbar-thumb": "#80808059", "keyide.settings.text-secondary": "#73767C", "keyide.settings.control-bg": "#2B2D30", "keyide.settings.control-border": "#5A5D63", "keyide.settings.checkbox-checked": "#3574F0", "keyide.settings.control-disabled-bg": "#393B40", "keyide.settings.error": "#F57E84"
      },
      "alt": {
        "ToolWindow.Stripe.background": "main-window-bg-alt"
      }
    }"##;

    #[test]
    fn a_component_key_walks_the_alias_chain_to_its_hex() {
        let t = theme(FULL);
        let resolved = resolve(&t, &defaults()).unwrap();
        assert!(
            close_to(resolved.active.stripe.background, 0x26_28_2c_ff),
            "{:?}",
            Rgba::from(resolved.active.stripe.background)
        );
    }

    #[test]
    fn an_alias_cycle_is_reported_instead_of_looping() {
        // 环要挂在本主题**实际读到**的那条部件键上：部件键先查本主题再查默认主题，
        // 只往默认主题里塞，本主题的同名键会把它顶掉，这条测试就什么都没测到。
        let mut d = defaults();
        d.alias.insert("a".into(), "b".into());
        d.alias.insert("b".into(), "a".into());
        let mut t = theme(FULL);
        t.ide
            .as_mut()
            .unwrap()
            .components
            .insert("ToolWindow.Stripe.background".into(), "a".into());
        let err = resolve(&t, &d).unwrap_err();
        assert!(
            matches!(err, Error::TokenCycle(_)),
            "成环应该报 TokenCycle，实际是 {err}"
        );
    }

    #[test]
    fn an_out_of_range_scale_is_rejected_instead_of_landing_on_the_500_step() {
        // 内置主题用 gray-10..160，gpui-kit 用 shadcn 的 50..950。少了这道校验，
        // `gray-30` 会被 ColorName::Gray 接住，再静默退回 500 档。
        // 两份 palette 都得清掉：令牌查找是本主题优先，只清默认主题挡不住链条提前落地。
        let mut d = defaults();
        d.palette.clear();
        let mut t = theme(FULL);
        let section = t.ide.as_mut().unwrap();
        section.palette.clear();
        section
            .alias
            .insert("main-window-bg".into(), "gray-30".into());
        let err = resolve(&t, &d).unwrap_err();
        assert!(matches!(err, Error::UnknownToken(_)), "实际是 {err}");
    }

    #[test]
    fn a_translucent_value_stays_translucent_instead_of_a_flattened_hex() {
        let t = theme(FULL);
        let stripe = &resolve(&t, &defaults()).unwrap().active.stripe;
        let a = Rgba::from(stripe.separator).a;
        assert!(
            (a - 0.13).abs() < 0.01,
            "white/13 应留约 13% 透明度，实际 {a}"
        );
        // 半透明值不许预先混成实色，否则底色一改叠加就跟不上了。
        assert!(
            Rgba::from(stripe.separator).r > 0.9,
            "{:?}",
            Rgba::from(stripe.separator)
        );
    }

    #[test]
    fn component_sizes_follow_the_themes_density_scale() {
        let json = FULL.replace("\"scale\": 1.0", "\"scale\": 2.0");
        let stripe = &resolve(&theme(&json), &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.width), 82.0);
        assert_eq!(f32::from(stripe.cell_height), 80.0);
    }

    #[test]
    fn a_key_the_theme_omits_falls_back_to_the_default_theme() {
        let json = FULL.replace("\"keyide.stripe.width\": \"41\",", "");
        let t = theme(&json);
        let stripe = &resolve(&t, &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.width), 41.0);
    }

    #[test]
    fn the_alt_section_overrides_only_the_keys_it_declares() {
        let mut t = theme(FULL);
        t.ide
            .as_mut()
            .unwrap()
            .alt
            .insert("ToolWindow.Stripe.background".into(), "gray-10".into());
        let resolved = resolve(&t, &defaults()).unwrap();
        assert!(close_to(resolved.active.stripe.background, 0x26_28_2c_ff));
        assert!(
            close_to(resolved.alt.stripe.background, 0x19_1a_1c_ff),
            "alt 段没生效"
        );
        assert_eq!(
            f32::from(resolved.alt.stripe.width),
            41.0,
            "alt 未声明的键要沿用常态"
        );
    }

    #[test]
    fn the_builtin_theme_lands_on_the_measured_stripe_geometry() {
        // 对拍 PLAN §2.5 第 4 档实测表：改数值必须同时改实测记录。
        let t = theme(FULL);
        let stripe = &resolve(&t, &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.width), 41.0);
        assert_eq!(f32::from(stripe.cell_height), 40.0);
        assert_eq!(f32::from(stripe.icon_size), 20.0);
        assert_eq!(f32::from(stripe.separator_width), 24.0);
        assert_eq!(f32::from(stripe.separator_height), 1.0);
        // 分隔线那一格是插入式的，盒高来自 `StripeButtonSeparator.kt:23` 的首选尺寸。
        assert_eq!(f32::from(stripe.separator_box_height), 11.0);
    }

    #[test]
    fn the_chrome_heights_come_from_the_theme_keys() {
        // 壳层尺寸的唯一来源。gpui-kit 的 `TitleBar`/`StatusBar` 在 render 末尾调
        // `refine_style`，所以调用方给的 `.h()` 盖得住库里的 34 常量与 `py_1()`——
        // 值一旦不从这儿来，就退回"在控件处写字面量"（§11）。
        let resolved = resolve(&theme(FULL), &defaults()).unwrap();
        let chrome = &resolved.active.chrome;
        assert_eq!(f32::from(chrome.title_bar_height), 40.0);
        assert_eq!(f32::from(chrome.status_bar_height), 32.0);
    }

    #[test]
    fn the_title_bar_tokens_resolve_through_platform_keys_and_the_shipped_measurements() {
        // 对拍 PLAN §2.5 第 16 档：几何是实测/平台代码默认，颜色走平台叶子键或
        // ManyIslandsDark 别名链（icon-default-stroke -> gray-120、icon-green-stroke -> green-90）。
        let resolved = resolve(&theme(FULL), &defaults()).unwrap();
        let bar = &resolved.active.title_bar;
        assert_eq!(f32::from(bar.font_size), 13.0);
        assert_eq!(f32::from(bar.menu_font_size), 12.0);
        assert!(close_to(bar.foreground, 0xd1_d3_d9_ff));
        assert!(close_to(bar.icon, 0xc3_c5_cb_ff));
        assert!(close_to(bar.run_green, 0x4e_9d_6c_ff));
        assert!(close_to(bar.hover, 0xff_ff_ff_17));
        assert!(close_to(bar.pressed, 0xff_ff_ff_29));
        assert!(close_to(bar.separator, 0xff_ff_ff_21));
        assert!(close_to(bar.background, 0x26_28_2c_ff));
        assert_eq!(f32::from(bar.gradient_width), 600.0);
        assert_eq!(f32::from(bar.gradient_height), 300.0);
        assert!(close_to(bar.open_gradient, 0x66_48_32_ff));
        assert!(close_to(bar.home_gradient, 0x48_31_4a_ff));
        assert!(close_to(bar.avatar_start, 0xe0_88_55_ff));
        assert!(close_to(bar.avatar_end, 0xe9_80_6f_ff));
        assert_eq!(f32::from(bar.open_gradient_left), 97.0);
        assert_eq!(f32::from(bar.home_gradient_left), 96.0);
        assert_eq!(f32::from(bar.logo_size), 16.0);
        assert_eq!(f32::from(bar.logo_inset), 12.0);
        assert_eq!(f32::from(bar.header_gap), 16.0);
        assert_eq!(f32::from(bar.button_size), 30.0);
        assert_eq!(f32::from(bar.icon_small), 16.0);
        assert_eq!(f32::from(bar.icon_large), 20.0);
        assert_eq!(f32::from(bar.button_radius), 8.0);
        assert_eq!(f32::from(bar.button_gap), 4.0);
        assert_eq!(f32::from(bar.toolbar_inset_left), 14.0);
        assert_eq!(f32::from(bar.toolbar_top_pad), 2.0);
        assert_eq!(f32::from(bar.combo_padding), 5.0);
        assert_eq!(f32::from(bar.menu_item_padding_x), 6.0);
        assert_eq!(f32::from(bar.menu_panel_extra), 0.0);
        assert_eq!(f32::from(bar.combo_gap), 14.0);
        assert_eq!(f32::from(bar.combo_icon_gap), 5.0);
        assert_eq!(f32::from(bar.combo_chevron_gap), 2.0);
        assert_eq!(f32::from(bar.avatar_size), 20.0);
        assert_eq!(f32::from(bar.avatar_radius), 4.0);
        assert_eq!(f32::from(bar.avatar_font_size), 13.0);
        assert!(close_to(bar.avatar_foreground, 0xff_ff_ff_ff));
        assert_eq!(f32::from(bar.home_icon_gap), 9.0);
        assert_eq!(f32::from(bar.window_button_width), 47.0);
        assert_eq!(f32::from(bar.controls_gap), 8.0);
        assert_eq!(f32::from(bar.profile_gap), 20.0);
        assert_eq!(f32::from(bar.run_newchat_gap), 55.0);
        assert_eq!(f32::from(bar.newchat_divider_gap), 6.0);
        assert_eq!(f32::from(bar.newchat_search_gap), 3.0);
        assert_eq!(f32::from(bar.toolbar_gap), 10.0);
        assert_eq!(f32::from(bar.split_height), 20.0);
        assert_eq!(f32::from(bar.separator_width), 1.0);
        // alt 段不覆盖任何 title-bar 键，逐键继承常态。
        assert_eq!(resolved.alt.title_bar, *bar);
    }

    #[test]
    fn a_title_bar_key_omitted_by_the_theme_falls_back_to_the_default_theme() {
        let json = FULL.replace("\"keyide.title-bar.button-size\": \"30\",", "");
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert_eq!(f32::from(resolved.active.title_bar.button_size), 30.0);
    }

    #[test]
    fn the_status_bar_background_follows_the_platform_leaf_key() {
        let json = FULL.replace(
            r#""StatusBar.background": "main-window-bg","#,
            r#""StatusBar.background": "tool-window-bg","#,
        );
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert!(close_to(
            resolved.active.chrome.status_bar_background,
            0x19_1a_1c_ff
        ));
    }

    #[test]
    fn the_status_bar_top_border_follows_the_platform_leaf_key() {
        // 键名不套 `keyide.` 前缀：`StatusBar.topBorderWidth` 在成品主题里就有（ManyIslandsDark
        // 给 0），换个主题这个数就该跟着走。这里故意写 3，验的是"真的从表里读"而不是代码里写死。
        let json = FULL.replace(
            r#""StatusBar.topBorderWidth": "0","#,
            r#""StatusBar.topBorderWidth": "3","#,
        );
        assert!(json != FULL, "夹具里必须带这条键，否则替换是空操作");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert_eq!(
            f32::from(resolved.active.chrome.status_bar_top_border_width),
            3.0
        );
    }

    #[test]
    fn a_key_omitted_by_the_chrome_section_falls_back_to_the_default_theme() {
        let json = FULL.replace("\"keyide.chrome.title-bar-height\": \"40\",", "");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert_eq!(f32::from(resolved.active.chrome.title_bar_height), 40.0);
    }

    #[test]
    fn the_setting_alt_section_overrides_the_chrome_heights_too() {
        // `alt` 段是 "Different tool window background" 的覆盖表，不是窗口失焦态。
        // 当前渲染固定走 active；这里只锁 alt 数据仍完整解析，且未声明的键沿用常态。
        let mut t = theme(FULL);
        t.ide
            .as_mut()
            .unwrap()
            .alt
            .insert("keyide.chrome.title-bar-height".into(), "47".into());
        let resolved = resolve(&t, &defaults()).unwrap();
        assert_eq!(f32::from(resolved.active.chrome.title_bar_height), 40.0);
        assert_eq!(f32::from(resolved.alt.chrome.title_bar_height), 47.0);
        assert_eq!(f32::from(resolved.alt.chrome.status_bar_height), 32.0);
    }

    #[test]
    fn the_selected_block_is_an_inset_rounded_square_not_the_whole_cell() {
        // PLAN §2.5 第 5 档：`SquareStripeButtonLook.paintBackground` 先减 insets 再减
        // `leftStripeIcon.padding = 5,5,5,2`，37×40 的盒落成 30×30 的块；半径 6 是
        // `stripeButtonArc = 12` 当直径用换算来的（CONVENTIONS §12 要求换算写进 `_note`）。
        let stripe = &resolve(&theme(FULL), &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.highlight_size), 30.0);
        assert_eq!(f32::from(stripe.highlight_inset), 5.0);
        assert_eq!(f32::from(stripe.highlight_radius), 6.0);
    }

    #[test]
    fn the_visible_panel_maps_to_the_pressed_state_not_the_accent_one() {
        // 缺口 2 的结案：`getState` 把 `toolWindow.isVisible` 映射成 PUSHED，
        // `selectedBackground`（#3871E1 那个 accent 蓝）只在 `isFocused()` 时用。
        // 所以"面板开着"吃 pressed 值，鼠标悬停吃 hover 值，两个都得是半透明原值。
        let stripe = &resolve(&theme(FULL), &defaults()).unwrap().active.stripe;
        assert!(
            close_to(stripe.highlight, 0xff_ff_ff_29),
            "{:?}",
            Rgba::from(stripe.highlight)
        );
        assert!(
            close_to(stripe.highlight_hover, 0xff_ff_ff_17),
            "{:?}",
            Rgba::from(stripe.highlight_hover)
        );
    }

    #[test]
    fn the_header_band_height_is_the_platform_leaf_key_not_a_measured_guess() {
        // `ToolWindow.Header.height` 是平台真键（`JBUI.CurrentTheme.ToolWindow.headerHeight()`
        // 读它，代码默认 41；成品主题只写过 `.compact` 变体）。故意改成 47 验"真的从表里读"。
        let json = FULL.replace(
            r#""ToolWindow.Header.height": "41","#,
            r#""ToolWindow.Header.height": "47","#,
        );
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let header = &resolve(&theme(&json), &defaults()).unwrap().active.header;
        assert_eq!(f32::from(header.height), 47.);
        // 缺键时逐键回退到默认主题的 41。
        let omitted = FULL.replace(r#""ToolWindow.Header.height": "41","#, "");
        let header = &resolve(&theme(&omitted), &defaults())
            .unwrap()
            .active
            .header;
        assert_eq!(f32::from(header.height), 41.);
    }

    #[test]
    fn an_insets_string_parses_in_awt_order_top_left_bottom_right() {
        // `uiThemeParser.kt:153` 的 `parseInsets` 就是按 `JBInsets(t, l, b, r)` 四个数顺序取的。
        // 顺序写反不报错，只会把"左 12 右 16"画成"左 16 右 12"，所以四个值全给不同的数。
        let json = FULL.replace(
            r#""ToolWindow.Header.labelLeftRightInsets": "0,12,0,16","#,
            r#""ToolWindow.Header.labelLeftRightInsets": "21,22,23,24","#,
        );
        let header = &resolve(&theme(&json), &defaults()).unwrap().active.header;
        assert_eq!(f32::from(header.label_insets.top), 21.);
        assert_eq!(f32::from(header.label_insets.left), 22.);
        assert_eq!(f32::from(header.label_insets.bottom), 23.);
        assert_eq!(f32::from(header.label_insets.right), 24.);
    }

    #[test]
    fn an_insets_string_that_is_not_four_numbers_is_an_error_not_a_silent_zero() {
        // 平台侧写主题键时给的就是四个数（两值形式只存在于 `JBUI.insets(v, h)` 那个**代码默认**里）。
        // 少一个数就该报错，免得抄错格式后静默画出一个没有内缩的头部。
        let json = FULL.replace(
            r#""ToolWindow.Header.labelLeftRightInsets": "0,12,0,16","#,
            r#""ToolWindow.Header.labelLeftRightInsets": "0,12","#,
        );
        let err = resolve(&theme(&json), &defaults()).unwrap_err();
        assert!(
            matches!(err, Error::BadInsets { .. }),
            "两值写法应当报 BadInsets，实际是 {err}"
        );
    }

    #[test]
    fn the_header_font_size_is_the_base_plus_the_themes_own_offset() {
        // 基准字号在主题层取不到（九份成品主题零 `defaultFont`、无 `fonts` 段），只能实测标定；
        // 但 `ToolWindow.Header.font.size.offset` 是成品主题真写过的键（ManyIslandsDark 给 0），
        // 所以两者分开存：换主题时偏移跟着走，不必改代码。
        let json = FULL.replace(
            r#""ToolWindow.Header.font.size.offset": "0","#,
            r#""ToolWindow.Header.font.size.offset": "-1","#,
        );
        let header = &resolve(&theme(&json), &defaults()).unwrap().active.header;
        assert_eq!(f32::from(header.font_size), 12.);
    }

    #[test]
    fn the_tab_hover_keeps_its_translucent_alpha() {
        let header = &resolve(&theme(FULL), &defaults()).unwrap().active.header;
        // hover 必须是半透明原值，不许预先跟面板底色混色（§12）。
        assert!(
            close_to(header.tab_hover, 0xff_ff_ff_17),
            "{:?}",
            Rgba::from(header.tab_hover)
        );
        let a = Rgba::from(header.tab_hover).a;
        assert!(
            (a - 0.09).abs() < 0.01,
            "tab-bg-hovered 应留约 9% 透明度，实际 {a}"
        );
    }

    #[test]
    fn the_setting_alt_section_recolors_the_header_and_the_panel_backgrounds() {
        // ManyIslandsDark 的 ui.alt 段有这三条：`ToolWindow.background`、
        // `ToolWindow.Header.inactiveBackground` 都落到 tool-window-bg-alt = gray-20 = #212326，
        // `ToolWindow.Header.borderColor` 换成 editor-border-alt = gray-40 = #33353B。
        // 这些值由 "Different tool window background" 设置触发，与窗口是否聚焦无关。
        let mut t = theme(FULL);
        let section = t.ide.as_mut().unwrap();
        section
            .alt
            .insert("ToolWindow.background".into(), "tool-window-bg-alt".into());
        section.alt.insert(
            "ToolWindow.Header.inactiveBackground".into(),
            "tool-window-bg-alt".into(),
        );
        section.alt.insert(
            "ToolWindow.Header.borderColor".into(),
            "editor-border-alt".into(),
        );
        let resolved = resolve(&t, &defaults()).unwrap();
        assert!(close_to(resolved.active.header.background, 0x19_1a_1c_ff));
        assert!(close_to(resolved.alt.header.background, 0x21_23_26_ff));
        assert!(close_to(
            resolved.alt.header.panel_background,
            0x21_23_26_ff
        ));
        assert!(close_to(resolved.alt.header.border, 0x33_35_3b_ff));
    }

    #[test]
    fn the_tree_row_geometry_lands_on_the_measured_table() {
        // 对拍 PLAN §2.5 第 15 档几何表：行高 24、内缩 4,12,4,12、步进 19，
        // 以及图标/文字/箭头的三处实测落点偏移。动这些数必须同时动实测记录。
        let tree = &resolve(&theme(FULL), &defaults()).unwrap().active.tree;
        assert_eq!(f32::from(tree.row_height), 24.);
        assert_eq!(
            (
                f32::from(tree.insets.top),
                f32::from(tree.insets.left),
                f32::from(tree.insets.bottom),
                f32::from(tree.insets.right)
            ),
            (4., 12., 4., 12.)
        );
        assert_eq!(f32::from(tree.indent_step), 19.);
        assert_eq!(f32::from(tree.icon_offset), 21.);
        assert_eq!(f32::from(tree.text_offset), 40.);
        assert_eq!(f32::from(tree.chevron_size), 16.);
        assert_eq!(f32::from(tree.icon_size), 16.);
        assert_eq!(f32::from(tree.selection_radius), 4.);
    }

    #[test]
    fn the_tree_colors_resolve_through_the_platform_leaf_keys() {
        // 第 15 档的色链：文字与选中文字走通配 text-default，选中底色走失焦档
        // （参照图那棵树的选中块实测 (51,53,59) = gray-40），灰路径走 text-secondary；
        // 箭头两枚色在主题里零命中，进表的是实测令牌。
        let tree = &resolve(&theme(FULL), &defaults()).unwrap().active.tree;
        assert!(close_to(tree.foreground, 0xd1_d3_d9_ff));
        assert!(close_to(tree.selected_foreground, 0xd1_d3_d9_ff));
        assert!(close_to(tree.selected_background, 0x33_35_3b_ff));
        assert!(close_to(tree.path_foreground, 0x73_76_7c_ff));
        assert!(close_to(tree.chevron, 0x84_86_8c_ff));
        assert!(close_to(tree.chevron_selected, 0xa1_a5_ac_ff));
    }

    #[test]
    fn a_tree_key_omitted_by_the_theme_falls_back_to_the_default_theme() {
        let json = FULL.replace(r#""Tree.rowHeight": "24","#, "");
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let tree = &resolve(&theme(&json), &defaults()).unwrap().active.tree;
        assert_eq!(f32::from(tree.row_height), 24.);
    }

    #[test]
    fn the_tree_row_height_is_read_from_the_table_not_hardcoded() {
        // `Tree.rowHeight` 是平台真叶子键（ManyIslandsDark 给 24、基线 LAF 给 20）。
        // 故意写 28 验"真的从表里读"而不是代码里写死。
        let json = FULL.replace(r#""Tree.rowHeight": "24","#, r#""Tree.rowHeight": "28","#);
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let tree = &resolve(&theme(&json), &defaults()).unwrap().active.tree;
        assert_eq!(f32::from(tree.row_height), 28.);
    }

    #[test]
    fn an_editor_key_omitted_by_the_theme_falls_back_to_the_default_theme() {
        let json = FULL.replace(r#""keyide.editor.line-pitch": "22","#, "");
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let editor = &resolve(&theme(&json), &defaults()).unwrap().active.editor;
        assert_eq!(f32::from(editor.line_pitch), 22.);
    }
}
