use crate::theme::Insets;
use gpui_kit::component::try_parse_color;
use gpui_kit::px;
use keyide_platform::vfs::FileType;
use keyide_product_idea::tree_panel::{
    FOLDER_BODY, FOLDER_BODY_COLOR, FOLDER_OUTLINE, FOLDER_OUTLINE_COLOR, RUST_FILE,
    RUST_FILE_COLOR, file_type_icon,
};
use keyide_ui::api::panels::tree::row_lefts;

#[test]
fn the_folder_layers_share_one_path_geometry() {
    fn path_d(svg: &[u8]) -> Option<&str> {
        let text = std::str::from_utf8(svg).ok()?;
        let start = text.find("d=\"")? + 3;
        let end = start + text[start..].find('"')?;
        Some(&text[start..end])
    }
    let body = path_d(FOLDER_BODY).expect("填充层要有 path");
    let outline = path_d(FOLDER_OUTLINE).expect("描边层要有 path");
    assert_eq!(body, outline);
    let body_text = std::str::from_utf8(FOLDER_BODY).unwrap();
    let outline_text = std::str::from_utf8(FOLDER_OUTLINE).unwrap();
    assert!(!body_text.contains("stroke"));
    assert!(outline_text.contains("stroke=\"currentColor\""));
    assert!(!outline_text.contains("fill=\"#"));
}

#[test]
fn the_folder_layers_match_the_extracted_platform_svg() {
    fn path_d(svg: &[u8]) -> Option<&str> {
        let text = std::str::from_utf8(svg).ok()?;
        let start = text.find("d=\"")? + 3;
        let end = start + text[start..].find('"')?;
        Some(&text[start..end])
    }
    let folder =
        include_bytes!("../../../../crates/keyide-product-idea/assets/icons/folder_dark.svg");
    let body = path_d(FOLDER_BODY).expect("填充层要有 path");
    let outline = path_d(FOLDER_OUTLINE).expect("描边层要有 path");
    let folder_d = path_d(folder).expect("提取文件要有 path");
    assert_eq!(body, folder_d, "填充层 path 与 folder_dark.svg 不一致");
    assert_eq!(outline, folder_d, "描边层 path 与 folder_dark.svg 不一致");
}

#[test]
fn the_asset_colors_are_parseable_hex() {
    for hex in [FOLDER_BODY_COLOR, FOLDER_OUTLINE_COLOR, RUST_FILE_COLOR] {
        assert!(try_parse_color(hex).is_ok(), "{hex} 解析失败");
    }
}

#[test]
fn row_lefts_follow_the_measured_landing_points() {
    let insets = Insets {
        top: px(4.),
        left: px(12.),
        bottom: px(4.),
        right: px(12.),
    };
    let (chevron, icon, text) = row_lefts(&insets, px(19.), px(21.), px(40.), 0);
    assert_eq!(chevron, px(12.));
    assert_eq!(icon, px(33.));
    assert_eq!(text, px(52.));
    let (chevron, icon, text) = row_lefts(&insets, px(19.), px(21.), px(40.), 2);
    assert_eq!(chevron, px(50.));
    assert_eq!(icon, px(71.));
    assert_eq!(text, px(90.));
}

#[test]
fn every_file_type_maps_to_an_extracted_platform_svg() {
    let types = [
        "rust", "c", "cpp", "header", "text", "json", "markdown", "toml", "yaml", "xml", "shell",
        "unknown",
    ];
    let mut seen: Vec<&[u8]> = Vec::new();
    for id in types {
        let file_type = FileType::new(id);
        let svg = file_type_icon(&file_type);
        assert!(
            svg.starts_with(b"<svg") || svg.starts_with(b"<!--"),
            "{id} 不是 SVG"
        );
        assert!(!seen.contains(&svg), "{id} 复用了别的类型图标");
        seen.push(svg);
    }
    assert_eq!(seen.len(), 12);
    // rust 是单色掩模资产；其余类型都含多色或原始色，走 img。
    assert!(
        std::str::from_utf8(RUST_FILE)
            .expect("rust SVG 文本")
            .contains("fill=\"#C77D55\"")
    );
}
