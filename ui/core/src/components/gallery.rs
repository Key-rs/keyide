//! 组件状态 gallery 与像素快照差异度量（G-1 视觉回归基建）。
//!
//! - 状态矩阵 fixture：`(component, state, theme)` 三维枚举，headless 渲染；
//! - 快照比较：RGBA 像素缓冲的差异统计（与 `tools/ui_regression.py` 同口径），
//!   供组件状态、主题令牌与实机截图对照复用；不读写文件系统。

use gpui_kit::{AnyElement, IntoElement, ParentElement as _, div};

use super::{
    UiBadge, UiBanner, UiButton, UiCheckBox, UiCollapsibleRow, UiColumn, UiComboBox,
    UiDetailsComponent, UiEmptyState, UiIconButton, UiList, UiListItem, UiListModel, UiProgress,
    UiRadio, UiRow, UiSegmentedButton, UiSlider, UiSpinner, UiSplitButton, UiState, UiTable,
    UiTableModel, UiTabs, UiTone, UiTooltip, UiTree, UiTreeItem, UiTreeModel, UiTreeNode,
};
use super::{UiColorField, UiComponentStyle, UiKeymapRecorder};

/// 主题种类（与平台 `ThemeKind` 同构，避免 gauge crate 之间额外耦合）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GalleryThemeKind {
    Dark,
    Light,
}

impl GalleryThemeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

/// gallery 主题条目：id + 种类 + 由 `UITheme` 解析出的组件样式。
#[derive(Clone, Debug)]
pub struct GalleryTheme {
    pub id: String,
    pub kind: GalleryThemeKind,
    pub style: UiComponentStyle,
}

/// gallery 条目：一个组件在一个状态与主题下的渲染描述。
#[derive(Clone, Debug)]
pub struct GalleryEntry {
    pub component: &'static str,
    pub state: UiState,
    pub theme_id: String,
    pub theme_kind: GalleryThemeKind,
    pub style: UiComponentStyle,
}

impl GalleryEntry {
    /// 条目 key，测试/截图索引使用 `component/state/theme`。
    pub fn key(&self) -> String {
        format!(
            "{}/{}/{}",
            self.component,
            self.state.label(),
            self.theme_kind.label()
        )
    }
}

/// 受 gallery 覆盖的全部组件名（顺序固定）。
pub const GALLERY_COMPONENTS: &[&str] = &[
    "button",
    "checkbox",
    "radio",
    "combobox",
    "tabs",
    "table",
    "list",
    "tree",
    "spinner",
    "slider",
    "segmented",
    "collapsible",
    "details",
    "color_field",
    "keymap_recorder",
    "banner",
    "badge",
    "progress",
    "icon_button",
    "tooltip",
    "split_button",
    "empty_state",
    "table_model",
    "list_model",
    "tree_model",
];

/// 生成 `component × state × theme` 全矩阵。
pub fn gallery_matrix(themes: &[GalleryTheme]) -> Vec<GalleryEntry> {
    let mut entries = Vec::new();
    for theme in themes {
        for component in GALLERY_COMPONENTS {
            for state in UiState::ALL {
                entries.push(GalleryEntry {
                    component,
                    state,
                    theme_id: theme.id.clone(),
                    theme_kind: theme.kind,
                    style: theme.style.clone(),
                });
            }
        }
    }
    entries
}

/// 把某条目渲染为元素（供 headless 渲染测试/story 消费）。
pub fn render_entry(entry: &GalleryEntry) -> AnyElement {
    let style = entry.style.clone();
    let state = entry.state;
    match entry.component {
        "button" => UiButton::new(format!("gallery-button-{}", state.label()), "按钮", style)
            .state(state)
            .render(),
        "checkbox" => UiCheckBox::new(
            format!("gallery-check-{}", state.label()),
            "启用",
            state == UiState::Selected,
            style,
        )
        .state(state)
        .render(),
        "radio" => UiRadio::new(
            format!("gallery-radio-{}", state.label()),
            "选项",
            state == UiState::Selected,
            style,
        )
        .state(state)
        .render(),
        "combobox" => UiComboBox::new(
            format!("gallery-combo-{}", state.label()),
            ["一", "二"],
            Some("二".to_string()),
            style,
        )
        .render(),
        "tabs" => UiTabs::new(
            format!("gallery-tabs-{}", state.label()),
            ["A", "B"],
            1,
            style,
        )
        .render(),
        "table" => UiTable::new(["列"], vec![vec!["值".to_string()]], style).render(),
        "list" => UiList::new(
            format!("gallery-list-{}", state.label()),
            ["行"],
            Some(0),
            style,
        )
        .render(),
        "tree" => UiTree::new(
            format!("gallery-tree-{}", state.label()),
            vec![UiTreeNode {
                label: "节点".to_string(),
                depth: 0,
                expanded: true,
            }],
            style,
        )
        .render(),
        "spinner" => UiSpinner::new(format!("gallery-spin-{}", state.label()), 3, 0, 10, style)
            .state(state)
            .render(),
        "slider" => UiSlider::new(
            format!("gallery-slider-{}", state.label()),
            0.5,
            0.0,
            1.0,
            style,
        )
        .state(state)
        .render(),
        "segmented" => UiSegmentedButton::new(
            format!("gallery-seg-{}", state.label()),
            ["左", "中", "右"],
            Some("中".to_string()),
            style,
        )
        .state(state)
        .render(),
        "collapsible" => UiCollapsibleRow::new(
            format!("gallery-collapsible-{}", state.label()),
            "折叠组",
            state == UiState::Selected,
            style,
        )
        .state(state)
        .content(div().child("内容"))
        .render(),
        "details" => {
            UiDetailsComponent::new(format!("gallery-details-{}", state.label()), "详情", style)
                .hint("展开查看")
                .content(div().child("详情内容"))
                .render()
        }
        "color_field" => UiColorField::new_hex(
            format!("gallery-color-{}", state.label()),
            "颜色",
            "#3871E1",
            style,
        )
        .map(|field| field.state(state).render())
        .unwrap_or_else(|| div().child("invalid").into_any_element()),
        "keymap_recorder" => {
            UiKeymapRecorder::new(format!("gallery-keymap-{}", state.label()), "快捷键", style)
                .with_binding("Ctrl+Shift+K")
                .render()
        }
        "banner" => UiBanner::new("提示信息", UiTone::Info, style).render(),
        "badge" => UiBadge::new("新", UiTone::Info, style).render(),
        "progress" => UiProgress::new(0.5, style)
            .state(state)
            .label("50%")
            .render(),
        "icon_button" => UiIconButton::new(
            format!("gallery-icon-{}", state.label()),
            "x",
            "关闭",
            style,
        )
        .state(state)
        .render(),
        "tooltip" => UiTooltip::new("提示", style).render(),
        "split_button" => UiSplitButton::new(
            UiButton::new(
                format!("gallery-split-{}", state.label()),
                "运行",
                style.clone(),
            )
            .state(state),
            "▾",
        )
        .render(),
        "empty_state" => UiEmptyState::new("暂无数据", style)
            .description("说明")
            .render(),
        "table_model" => UiTableModel::new([
            UiColumn::new("name", "名称", 120.0),
            UiColumn::new("value", "值", 80.0),
        ])
        .with_rows([UiRow::new("row-1", ["alpha", "1"])])
        .loading(state == UiState::Loading)
        .render(&style),
        "list_model" => UiListModel::new([UiListItem::new("item-1", "项目").detail("详情")])
            .loading(state == UiState::Loading)
            .render(&style),
        "tree_model" => {
            let mut model = UiTreeModel::new([
                UiTreeItem::root("root", "根"),
                UiTreeItem::child("child", "root", "子节点"),
            ])
            .loading(state == UiState::Loading);
            model.expand("root");
            model.render(&style)
        }
        other => div()
            .child(format!("unknown gallery component: {other}"))
            .into_any_element(),
    }
}

/// 线性 RGBA 像素缓冲（行优先，每像素 4 字节）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    pub fn new(width: usize, height: usize, rgba: [u8; 4]) -> Self {
        let mut pixels = Vec::with_capacity(width * height * 4);
        for _ in 0..width * height {
            pixels.extend_from_slice(&rgba);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn from_pixels(width: usize, height: usize, pixels: Vec<u8>) -> Option<Self> {
        (pixels.len() == width * height * 4).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn pixel(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = (y * self.width + x) * 4;
        self.pixels
            .get(offset..offset + 4)
            .map(|slice| [slice[0], slice[1], slice[2], slice[3]])
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        if x < self.width && y < self.height {
            let offset = (y * self.width + x) * 4;
            self.pixels[offset..offset + 4].copy_from_slice(&rgba);
        }
    }
}

/// 两幅同尺寸 RGBA 图像的差异统计。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffMetrics {
    pub width: usize,
    pub height: usize,
    pub total_pixels: usize,
    pub differing_pixels: usize,
    pub max_channel_delta: u8,
    pub mean_channel_delta: f32,
}

impl DiffMetrics {
    pub fn diff_ratio(&self) -> f32 {
        if self.total_pixels == 0 {
            0.0
        } else {
            self.differing_pixels as f32 / self.total_pixels as f32
        }
    }
}

/// 比较两幅 RGBA 图像；尺寸不一致返回 `Err`。
pub fn diff_rgba(
    left: &RgbaImage,
    right: &RgbaImage,
    threshold: u8,
) -> Result<DiffMetrics, String> {
    if left.width != right.width || left.height != right.height {
        return Err(format!(
            "尺寸不一致：{}×{} vs {}×{}",
            left.width, left.height, right.width, right.height
        ));
    }
    let total_pixels = left.width * left.height;
    let mut differing_pixels = 0usize;
    let mut max_channel_delta = 0u8;
    let mut sum_delta = 0u64;
    for pixel in 0..total_pixels {
        let offset = pixel * 4;
        let a = &left.pixels[offset..offset + 4];
        let b = &right.pixels[offset..offset + 4];
        let mut pixel_differs = false;
        for channel in 0..4 {
            let delta = a[channel].abs_diff(b[channel]);
            if delta > threshold {
                pixel_differs = true;
            }
            max_channel_delta = max_channel_delta.max(delta);
            sum_delta += delta as u64;
        }
        if pixel_differs {
            differing_pixels += 1;
        }
    }
    let channel_count = (total_pixels * 4).max(1) as f32;
    Ok(DiffMetrics {
        width: left.width,
        height: left.height,
        total_pixels,
        differing_pixels,
        max_channel_delta,
        mean_channel_delta: sum_delta as f32 / channel_count,
    })
}

/// 解析 `#RRGGBB` / `#RRGGBBAA` 为 RGBA（截图取色/测量工具复用）。
pub fn parse_hex_rgba(text: &str) -> Option<[u8; 4]> {
    let raw = text.trim().trim_start_matches('#');
    if raw.len() != 6 && raw.len() != 8 {
        return None;
    }
    if !raw.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let parse = |range: std::ops::Range<usize>| u8::from_str_radix(&raw[range], 16).ok();
    let r = parse(0..2)?;
    let g = parse(2..4)?;
    let b = parse(4..6)?;
    let a = if raw.len() == 8 { parse(6..8)? } else { 255 };
    Some([r, g, b, a])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style_for(kind: GalleryThemeKind) -> UiComponentStyle {
        let base = UiComponentStyle::default();
        match kind {
            GalleryThemeKind::Dark => base,
            GalleryThemeKind::Light => UiComponentStyle {
                text: crate::design::UiColor::from_rgba(gpui_kit::Rgba {
                    r: 0.1,
                    g: 0.1,
                    b: 0.12,
                    a: 1.0,
                }),
                ..base
            },
        }
    }

    fn two_themes() -> Vec<GalleryTheme> {
        vec![
            GalleryTheme {
                id: "dark".to_string(),
                kind: GalleryThemeKind::Dark,
                style: style_for(GalleryThemeKind::Dark),
            },
            GalleryTheme {
                id: "light".to_string(),
                kind: GalleryThemeKind::Light,
                style: style_for(GalleryThemeKind::Light),
            },
        ]
    }

    #[test]
    fn gallery_matrix_covers_every_component_state_and_theme() {
        let themes = two_themes();
        let entries = gallery_matrix(&themes);
        assert_eq!(
            entries.len(),
            GALLERY_COMPONENTS.len() * UiState::ALL.len() * 2
        );
        for component in GALLERY_COMPONENTS {
            for state in UiState::ALL {
                for theme in ["dark", "light"] {
                    let key = format!("{component}/{}/{theme}", state.label());
                    assert!(
                        entries.iter().any(|entry| entry.key() == key),
                        "缺少 gallery 条目 {key}"
                    );
                }
            }
        }
        assert_eq!(entries[0].key().split('/').count(), 3);
    }

    #[test]
    fn gallery_entries_render_headless_for_all_components() {
        let entries: Vec<_> = ["dark", "light"]
            .into_iter()
            .flat_map(|theme| {
                GALLERY_COMPONENTS
                    .iter()
                    .map(move |component| GalleryEntry {
                        component,
                        state: UiState::Default,
                        theme_id: theme.to_string(),
                        theme_kind: if theme == "dark" {
                            GalleryThemeKind::Dark
                        } else {
                            GalleryThemeKind::Light
                        },
                        style: style_for(if theme == "dark" {
                            GalleryThemeKind::Dark
                        } else {
                            GalleryThemeKind::Light
                        }),
                    })
            })
            .collect();
        for entry in &entries {
            let _ = render_entry(entry);
        }
        // 所有九态至少渲染一次（用轻量组件抽样全状态）
        for state in UiState::ALL {
            for component in ["button", "spinner", "slider", "segmented", "collapsible"] {
                let entry = GalleryEntry {
                    component,
                    state,
                    theme_id: "dark".into(),
                    theme_kind: GalleryThemeKind::Dark,
                    style: style_for(GalleryThemeKind::Dark),
                };
                let _ = render_entry(&entry);
            }
        }
    }

    #[test]
    fn rgba_diff_reports_changed_pixels_channels_and_size_mismatch() {
        let a = RgbaImage::new(4, 4, [10, 20, 30, 255]);
        let mut b = a.clone();
        assert_eq!(diff_rgba(&a, &b, 0).expect("同尺寸").differing_pixels, 0);
        b.set_pixel(1, 2, [10, 20, 200, 255]);
        let metrics = diff_rgba(&a, &b, 0).expect("同尺寸");
        assert_eq!(metrics.total_pixels, 16);
        assert_eq!(metrics.differing_pixels, 1);
        assert_eq!(metrics.max_channel_delta, 170);
        assert!((metrics.diff_ratio() - 1.0 / 16.0).abs() < 0.001);
        // 阈值容忍抗锯齿类微小差异
        let mut tolerated = a.clone();
        tolerated.set_pixel(0, 0, [11, 20, 30, 255]);
        assert_eq!(diff_rgba(&a, &tolerated, 2).unwrap().differing_pixels, 0);
        assert_eq!(diff_rgba(&a, &tolerated, 0).unwrap().differing_pixels, 1);
        // 尺寸不一致拒绝比较
        let small = RgbaImage::new(2, 2, [0, 0, 0, 255]);
        assert!(diff_rgba(&a, &small, 0).is_err());
        assert!(RgbaImage::from_pixels(2, 2, vec![0; 4]).is_none());
        assert_eq!(a.pixel(9, 9), None);
        assert_eq!(parse_hex_rgba("#3871E1"), Some([0x38, 0x71, 0xE1, 255]));
        assert_eq!(parse_hex_rgba("3871E180"), Some([0x38, 0x71, 0xE1, 0x80]));
        assert_eq!(parse_hex_rgba("#xyz"), None);
    }
}
