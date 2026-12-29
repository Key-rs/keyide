//! 图标注册表/加载/patcher（UIF-2）：`IconRegistry` / `IconLoader` / `IconPathPatcher` /
//! `SvgColorPatcher` / `AllIcons`。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, Global, Image, ImageFormat};
use keyide_platform::ui::theme::{IconDescriptor, IconSource};

use super::color::UiColor;

struct CurrentIconSnapshot {
    icons: BTreeMap<String, Arc<[u8]>>,
    images: RefCell<BTreeMap<String, Arc<Image>>>,
}

impl Global for CurrentIconSnapshot {}

/// 安装当前图标快照（逻辑图标名 → SVG/图片字节），供通用/插件面板读取。
pub fn install_current_icons(cx: &mut App, icons: BTreeMap<String, Arc<[u8]>>) {
    cx.set_global(CurrentIconSnapshot {
        icons,
        images: RefCell::default(),
    });
}

/// 当前图标快照中某逻辑图标的字节；缺失返回空字节。
pub fn current_icon(cx: &App, key: &str) -> Arc<[u8]> {
    cx.try_global::<CurrentIconSnapshot>()
        .and_then(|state| state.icons.get(key).cloned())
        .unwrap_or_else(|| Arc::from(&b""[..]))
}

/// Keep the source paint (including transparent interiors and accent layers) instead of tinting an alpha mask.
pub(crate) fn current_icon_image(cx: &App, key: &str) -> Option<Arc<Image>> {
    let state = cx.try_global::<CurrentIconSnapshot>()?;
    let mut images = state.images.borrow_mut();
    if let Some(image) = images.get(key) {
        return Some(image.clone());
    }
    let bytes = state.icons.get(key).filter(|bytes| !bytes.is_empty())?;
    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()));
    images.insert(key.to_owned(), image.clone());
    Some(image)
}

/// 文件图标解析回调（产品注入：按路径解析文件类型图标；未安装时回退 `unknown`）。
pub type FileIconProvider = Arc<dyn Fn(&App, &std::path::Path) -> Arc<[u8]>>;

struct FileIconProviderState(Option<FileIconProvider>);

impl Global for FileIconProviderState {}

/// 安装文件类型图标解析器。
pub fn install_file_icon_provider(cx: &mut App, provider: FileIconProvider) {
    cx.set_global(FileIconProviderState(Some(provider)));
}

/// 按路径解析当前主题下的文件图标；未安装 provider 时回退 `unknown`。
pub fn current_file_icon(cx: &App, path: &std::path::Path) -> Arc<[u8]> {
    cx.try_global::<FileIconProviderState>()
        .and_then(|state| state.0.as_ref().map(|provider| provider(cx, path)))
        .unwrap_or_else(|| current_icon(cx, "unknown"))
}

/// 文件图标着色回调（产品注入：某些文件类型按品牌色着色；未安装时不着色）。
pub type FileIconColorProvider =
    Arc<dyn Fn(&App, &std::path::Path) -> Option<gpui_kit::Hsla> + Send + Sync>;

struct FileIconColorProviderState(Option<FileIconColorProvider>);

impl Global for FileIconColorProviderState {}

/// 安装文件图标着色解析器。
pub fn install_file_icon_color_provider(cx: &mut App, provider: FileIconColorProvider) {
    cx.set_global(FileIconColorProviderState(Some(provider)));
}

/// 按路径解析文件图标着色；未安装 provider 时返回 `None`。
pub fn current_file_icon_color(cx: &App, path: &std::path::Path) -> Option<gpui_kit::Hsla> {
    cx.try_global::<FileIconColorProviderState>()
        .and_then(|state| state.0.as_ref().and_then(|provider| provider(cx, path)))
}

/// 逻辑图标路径 patcher（主题/图标包按 id 改写来源）。
pub trait IconPathPatcher {
    fn patch(&self, id: &str, source: &IconSource, dark: bool) -> Option<IconSource>;
}

/// SVG 颜色 patcher（按当前主题前景色替换 SVG 填充/描边）。
pub trait SvgColorPatcher {
    fn patch_svg(&self, svg: &str, color: UiColor) -> String;
}

/// 默认 SVG patcher：把 `currentColor` 替换为给定颜色的十六进制表示。
pub struct CurrentColorPatcher;

impl SvgColorPatcher for CurrentColorPatcher {
    fn patch_svg(&self, svg: &str, color: UiColor) -> String {
        let rgba = color.rgba();
        let hex = format!(
            "#{:02x}{:02x}{:02x}",
            (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        );
        svg.replace("currentColor", &hex)
    }
}

/// 图标主题元数据（逻辑 id/显示名/暗色倾向/描述符全集）；完整校验后可供主题包装载。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IconThemeMetadata {
    pub id: String,
    pub name: String,
    pub dark: bool,
    pub descriptors: BTreeMap<String, IconDescriptor>,
}

impl IconThemeMetadata {
    pub fn new(id: impl Into<String>, name: impl Into<String>, dark: bool) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            dark,
            descriptors: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, descriptor: IconDescriptor) -> Result<(), String> {
        descriptor.validate()?;
        self.descriptors.insert(descriptor.id.clone(), descriptor);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("图标主题 id 不能为空".to_string());
        }
        if self.name.trim().is_empty() {
            return Err("图标主题显示名不能为空".to_string());
        }
        if self.descriptors.is_empty() {
            return Err(format!("图标主题 {} 不包含任何图标", self.id));
        }
        for (id, descriptor) in &self.descriptors {
            if id != &descriptor.id {
                return Err(format!(
                    "图标主题键 {id} 与描述符 id {} 不一致",
                    descriptor.id
                ));
            }
            descriptor.validate()?;
        }
        Ok(())
    }

    /// 与 `IconRegistry` 交叉校验：主题内每个描述符必须已在注册表登记且来源一致。
    pub fn validate_against_registry(&self, registry: &IconRegistry) -> Result<(), String> {
        self.validate()?;
        for (id, descriptor) in &self.descriptors {
            let Some(registered) = registry.descriptor(id) else {
                return Err(format!("图标 {id} 未在图标注册表登记"));
            };
            if registered != descriptor {
                return Err(format!("图标 {id} 与注册表描述符不一致"));
            }
        }
        Ok(())
    }
}

/// 逻辑图标注册表（`IconLoader`/`IconRegistry`/`AllIcons` 的核心）。
#[derive(Default)]
pub struct IconRegistry {
    descriptors: BTreeMap<String, IconDescriptor>,
    patchers: Vec<Rc<dyn IconPathPatcher>>,
    svg_patchers: Vec<Rc<dyn SvgColorPatcher>>,
    revision: u64,
}

impl IconRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, descriptor: IconDescriptor) -> Result<(), String> {
        descriptor.validate()?;
        self.descriptors.insert(descriptor.id.clone(), descriptor);
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    pub fn register_source(
        &mut self,
        id: impl Into<String>,
        source: IconSource,
    ) -> Result<(), String> {
        self.register(IconDescriptor::new(id, source))
    }

    pub fn unregister(&mut self, id: &str) -> bool {
        let removed = self.descriptors.remove(id).is_some();
        if removed {
            self.revision = self.revision.saturating_add(1);
        }
        removed
    }

    pub fn add_patcher(&mut self, patcher: Rc<dyn IconPathPatcher>) -> &mut Self {
        self.patchers.push(patcher);
        self.revision = self.revision.saturating_add(1);
        self
    }

    pub fn add_svg_patcher(&mut self, patcher: Rc<dyn SvgColorPatcher>) -> &mut Self {
        self.svg_patchers.push(patcher);
        self.revision = self.revision.saturating_add(1);
        self
    }

    pub fn descriptor(&self, id: &str) -> Option<&IconDescriptor> {
        self.descriptors.get(id)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.descriptors.contains_key(id)
    }

    pub fn len(&self) -> usize {
        self.descriptors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.descriptors.keys().map(String::as_str)
    }

    /// 解析逻辑图标来源（应用 patcher；深色优先 `dark_variant`）。
    pub fn resolve(&self, id: &str, dark: bool) -> Option<IconSource> {
        let descriptor = self.descriptors.get(id)?;
        let base = if dark {
            descriptor
                .dark_variant
                .as_ref()
                .unwrap_or(&descriptor.source)
        } else {
            &descriptor.source
        };
        let mut source = base.clone();
        for patcher in &self.patchers {
            if let Some(patched) = patcher.patch(id, &source, dark) {
                source = patched;
            }
        }
        Some(source)
    }

    /// 解析并可选地按主题颜色 patch SVG 文本。
    pub fn resolve_svg(&self, id: &str, dark: bool, color: Option<UiColor>) -> Option<String> {
        let source = self.resolve(id, dark)?;
        let IconSource::Bytes(bytes) = source else {
            return None;
        };
        let mut svg = String::from_utf8(bytes).ok()?;
        if let Some(color) = color {
            for patcher in &self.svg_patchers {
                svg = patcher.patch_svg(&svg, color);
            }
        }
        Some(svg)
    }
}

/// 图标加载入口（对应 `IconLoader`；包装注册表 + 常用图标名）。
#[derive(Clone, Default)]
pub struct IconLoader {
    registry: Rc<IconRegistry>,
}

impl IconLoader {
    pub fn new(registry: Rc<IconRegistry>) -> Self {
        Self { registry }
    }

    pub fn registry(&self) -> &IconRegistry {
        &self.registry
    }

    pub fn load(&self, id: &str, dark: bool) -> Option<IconSource> {
        self.registry.resolve(id, dark)
    }

    pub fn load_named(&self, icon: &str, dark: bool) -> Option<IconSource> {
        self.load(icon, dark)
    }

    pub fn load_svg(&self, id: &str, dark: bool, color: Option<UiColor>) -> Option<String> {
        self.registry.resolve_svg(id, dark, color)
    }
}

/// 通用逻辑图标常量（产品图标包按这些 id 提供资产）。
pub struct AllIcons;

impl AllIcons {
    pub const SETTINGS: &'static str = "settings";
    pub const SEARCH: &'static str = "search";
    pub const CLOSE: &'static str = "close";
    pub const RUN: &'static str = "run";
    pub const STOP: &'static str = "stop";
    pub const DEBUG: &'static str = "debug";
    pub const BUILD: &'static str = "build";
    pub const TERMINAL: &'static str = "terminal";
    pub const FOLDER: &'static str = "folder";
    pub const FILE: &'static str = "file";
    pub const NOTIFICATIONS: &'static str = "notifications";
    pub const ERROR: &'static str = "error";
    pub const WARNING: &'static str = "warning";
    pub const INFO: &'static str = "info";
    pub const CHEVRON_RIGHT: &'static str = "chevronRight";
    pub const PROJECT: &'static str = "project";
    pub const STRUCTURE: &'static str = "structure";
    pub const COMMIT: &'static str = "commit";
    pub const DIFF: &'static str = "diff";

    pub const CORE: &'static [&'static str] = &[
        Self::SETTINGS,
        Self::SEARCH,
        Self::CLOSE,
        Self::RUN,
        Self::STOP,
        Self::DEBUG,
        Self::BUILD,
        Self::TERMINAL,
        Self::FOLDER,
        Self::FILE,
        Self::NOTIFICATIONS,
        Self::ERROR,
        Self::WARNING,
        Self::INFO,
        Self::CHEVRON_RIGHT,
        Self::PROJECT,
        Self::STRUCTURE,
        Self::COMMIT,
        Self::DIFF,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    struct PrefixPatcher;
    impl IconPathPatcher for PrefixPatcher {
        fn patch(&self, _id: &str, source: &IconSource, dark: bool) -> Option<IconSource> {
            match source {
                IconSource::Path(path) => Some(IconSource::Path(format!(
                    "{}{path}",
                    if dark { "dark/" } else { "light/" }
                ))),
                _ => None,
            }
        }
    }

    #[test]
    fn registry_resolves_theme_variant_patchers_and_svg_color() {
        let mut registry = IconRegistry::new();
        registry
            .register(
                IconDescriptor::new(AllIcons::SETTINGS, IconSource::path("settings.svg"))
                    .with_dark_variant(IconSource::bytes(b"<svg fill=\"currentColor\"/>".to_vec()))
                    .with_size(16),
            )
            .unwrap();
        registry
            .register_source("plain", IconSource::symbol("plain"))
            .unwrap();
        assert!(
            registry
                .register(IconDescriptor::new("", IconSource::symbol("x")))
                .is_err()
        );
        assert_eq!(registry.len(), 2);
        assert_eq!(
            registry.resolve(AllIcons::SETTINGS, false),
            Some(IconSource::Path("settings.svg".to_string()))
        );
        assert!(matches!(
            registry.resolve(AllIcons::SETTINGS, true),
            Some(IconSource::Bytes(_))
        ));
        registry.add_patcher(Rc::new(PrefixPatcher));
        assert_eq!(
            registry.resolve("plain", false),
            Some(IconSource::Symbol("plain".to_string()))
        );
        registry.add_svg_patcher(Rc::new(CurrentColorPatcher));
        let svg = registry
            .resolve_svg(AllIcons::SETTINGS, true, Some(UiColor::transparent()))
            .expect("svg");
        assert!(svg.contains("#000000"));
        let loader = IconLoader::new(Rc::new(registry));
        assert!(loader.load("missing", false).is_none());
        assert!(loader.load(AllIcons::SETTINGS, true).is_some());
    }

    #[test]
    fn icon_theme_metadata_validates_descriptors_and_registry_consistency() {
        let mut registry = IconRegistry::new();
        let descriptor = IconDescriptor::new("settings", IconSource::path("settings.svg"))
            .with_dark_variant(IconSource::path("settings_dark.svg"))
            .with_size(16);
        registry.register(descriptor.clone()).unwrap();
        let mut metadata = IconThemeMetadata::new("theme", "Icon Theme", true);
        assert!(metadata.validate().is_err(), "空图标主题应校验失败");
        metadata.insert(descriptor).unwrap();
        assert!(metadata.validate().is_ok());
        assert!(metadata.validate_against_registry(&registry).is_ok());
        assert!(
            metadata
                .insert(IconDescriptor::new("", IconSource::path("x.svg")))
                .is_err()
        );
        let mut mismatched = metadata.clone();
        mismatched
            .insert(IconDescriptor::new("extra", IconSource::path("extra.svg")))
            .unwrap();
        assert!(mismatched.validate_against_registry(&registry).is_err());
        let unnamed = IconThemeMetadata::new("id", " ", true);
        assert!(unnamed.validate().is_err());
        let wrong_key = IconThemeMetadata {
            id: "t".into(),
            name: "T".into(),
            dark: false,
            descriptors: BTreeMap::from([(
                "alias".to_string(),
                IconDescriptor::new("real", IconSource::symbol("x")),
            )]),
        };
        assert!(wrong_key.validate().is_err());
    }
}
