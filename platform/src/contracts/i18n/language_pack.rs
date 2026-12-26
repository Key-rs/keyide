//! 纯数据语言包插件：读取 IDEA `plugin.xml` 的 `languageBundle` 声明与
//! `messages/*.properties` 资源，不启动进程、不加载可执行代码。

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use super::LocaleTag;
use super::properties::{decode_properties, parse_properties};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanguagePackSource {
    Jar(PathBuf),
    Directory(PathBuf),
}

impl LanguagePackSource {
    pub fn path(&self) -> &Path {
        match self {
            Self::Jar(path) | Self::Directory(path) => path,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguagePackDescriptor {
    pub id: String,
    pub locale: LocaleTag,
    pub display_name: String,
    pub name: String,
    pub version: String,
    pub min_ide_version: Option<String>,
    pub max_ide_version: Option<String>,
    pub source: LanguagePackSource,
    pub bundled: bool,
    pub enabled: bool,
}

impl LanguagePackDescriptor {
    pub fn is_chinese(&self) -> bool {
        self.locale.language() == "zh"
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguagePackError {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for LanguagePackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for LanguagePackError {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanguagePackDiscovery {
    pub packs: Vec<LanguagePackDescriptor>,
    pub errors: Vec<LanguagePackError>,
}

/// 扫描内置与用户安装的语言包插件目录。
///
/// 目录形态遵循 IDEA：`<root>/<plugin-id>/lib/<plugin>.jar` 或 `<root>/<plugin-id>/META-INF/plugin.xml`。
pub fn discover_language_packs(
    bundled_root: &Path,
    user_root: Option<&Path>,
    disabled_ids: &[String],
) -> LanguagePackDiscovery {
    let mut discovery = LanguagePackDiscovery::default();
    let mut roots = vec![(bundled_root.to_path_buf(), true)];
    if let Some(user_root) = user_root {
        roots.push((user_root.to_path_buf(), false));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (root, bundled) in roots {
        if !root.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut plugin_dirs: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir() || path.extension().is_some_and(|ext| ext == "jar"))
            .collect();
        plugin_dirs.sort();
        for entry in plugin_dirs {
            let source = if entry.is_file() {
                Some(LanguagePackSource::Jar(entry.clone()))
            } else {
                find_plugin_jar(&entry)
                    .map(LanguagePackSource::Jar)
                    .or_else(|| {
                        let manifest = entry.join("META-INF/plugin.xml");
                        manifest
                            .exists()
                            .then(|| LanguagePackSource::Directory(entry.clone()))
                    })
            };
            let Some(source) = source else {
                continue;
            };
            match read_pack_descriptor(&source, bundled, entry.file_name().and_then(|n| n.to_str()))
            {
                Ok(Some(mut descriptor)) => {
                    if !seen.insert(descriptor.id.clone()) {
                        discovery.errors.push(LanguagePackError {
                            path: entry,
                            message: format!("语言包插件 id 重复: {}", descriptor.id),
                        });
                        continue;
                    }
                    descriptor.enabled = !disabled_ids.contains(&descriptor.id);
                    discovery.packs.push(descriptor);
                }
                Ok(None) => {}
                Err(error) => discovery.errors.push(error),
            }
        }
    }
    discovery
}

fn find_plugin_jar(plugin_dir: &Path) -> Option<PathBuf> {
    let lib = plugin_dir.join("lib");
    let mut jars: Vec<PathBuf> = std::fs::read_dir(lib)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "jar"))
        .collect();
    jars.sort();
    jars.into_iter().next()
}

fn read_pack_descriptor(
    source: &LanguagePackSource,
    bundled: bool,
    fallback_id: Option<&str>,
) -> Result<Option<LanguagePackDescriptor>, LanguagePackError> {
    let path = source.path();
    let xml = match source {
        LanguagePackSource::Directory(root) => {
            let manifest = [root.join("META-INF/plugin.xml"), root.join("plugin.xml")]
                .into_iter()
                .find(|candidate| candidate.exists())
                .ok_or_else(|| LanguagePackError {
                    path: path.to_path_buf(),
                    message: "目录语言包缺少 META-INF/plugin.xml".to_string(),
                })?;
            std::fs::read_to_string(&manifest).map_err(|error| LanguagePackError {
                path: manifest,
                message: error.to_string(),
            })?
        }
        LanguagePackSource::Jar(jar) => read_jar_text(jar, &["META-INF/plugin.xml", "plugin.xml"])
            .ok_or_else(|| LanguagePackError {
                path: path.to_path_buf(),
                message: "语言包 JAR 缺少 META-INF/plugin.xml".to_string(),
            })?,
    };
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(&xml);
    let document = roxmltree::Document::parse(xml).map_err(|error| LanguagePackError {
        path: path.to_path_buf(),
        message: format!("plugin.xml 解析失败: {error}"),
    })?;
    let root = document.root_element();
    let child_text = |name: &str| -> Option<String> {
        root.children()
            .find(|node| node.is_element() && node.tag_name().name() == name)
            .and_then(|node| node.text())
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let Some(bundle) = document
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "languageBundle")
    else {
        return Ok(None);
    };
    let Some(locale) = bundle.attribute("locale") else {
        return Err(LanguagePackError {
            path: path.to_path_buf(),
            message: "languageBundle 缺少 locale 属性".to_string(),
        });
    };
    let locale = LocaleTag::parse(locale);
    if locale.as_str().is_empty() {
        return Err(LanguagePackError {
            path: path.to_path_buf(),
            message: "languageBundle 的 locale 为空".to_string(),
        });
    }
    let name = child_text("name")
        .or_else(|| bundle.attribute("displayName").map(str::to_string))
        .unwrap_or_else(|| locale.as_str().to_string());
    let display_name = bundle
        .attribute("displayName")
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| name.clone());
    let id = child_text("id")
        .or_else(|| fallback_id.map(str::to_string))
        .unwrap_or_else(|| format!("language-pack-{}", locale.as_str()));
    let build_range = root.children().find(|node| {
        node.is_element()
            && (node.attribute("since-build").is_some() || node.attribute("until-build").is_some())
    });
    Ok(Some(LanguagePackDescriptor {
        id,
        locale,
        display_name,
        name,
        version: child_text("version").unwrap_or_else(|| "unknown".to_string()),
        min_ide_version: build_range
            .and_then(|node| node.attribute("since-build"))
            .map(str::to_string),
        max_ide_version: build_range
            .and_then(|node| node.attribute("until-build"))
            .map(str::to_string),
        source: source.clone(),
        bundled,
        enabled: true,
    }))
}

fn read_jar_text(jar: &Path, names: &[&str]) -> Option<String> {
    let file = File::open(jar).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    for name in names {
        if let Ok(mut entry) = archive.by_name(name) {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).ok()?;
            return Some(decode_properties(&bytes));
        }
    }
    None
}

/// 读取语言包中某个 bundle 的本地化内容。按 IDEA 的查找顺序返回第一个命中的文件。
pub fn read_pack_bundle(
    pack: &LanguagePackDescriptor,
    locale: &LocaleTag,
    bundle: &str,
) -> Option<BTreeMap<String, String>> {
    let stem = bundle.strip_prefix("messages.").unwrap_or(bundle);
    let language = locale.language();
    let region = locale.region().unwrap_or("");
    let mut candidates = vec![format!("messages/{stem}.properties")];
    if !region.is_empty() {
        candidates.push(format!(
            "localization/{language}/{region}/messages/{stem}.properties"
        ));
        candidates.push(format!("messages/{stem}_{language}_{region}.properties"));
    }
    candidates.push(format!(
        "localization/{language}/messages/{stem}.properties"
    ));
    candidates.push(format!("messages/{stem}_{language}.properties"));
    match &pack.source {
        LanguagePackSource::Directory(root) => {
            for candidate in candidates {
                let path = root.join(&candidate);
                if path.is_file()
                    && let Ok(bytes) = std::fs::read(&path)
                {
                    return Some(parse_properties(&decode_properties(&bytes)));
                }
            }
            None
        }
        LanguagePackSource::Jar(jar) => {
            let file = File::open(jar).ok()?;
            let mut archive = zip::ZipArchive::new(file).ok()?;
            for candidate in candidates {
                if let Ok(mut entry) = archive.by_name(&candidate) {
                    let mut bytes = Vec::new();
                    if entry.read_to_end(&mut bytes).is_ok() {
                        return Some(parse_properties(&decode_properties(&bytes)));
                    }
                }
            }
            None
        }
    }
}

/// 把本地 `.jar`/`.zip` 语言包安装到 `<config>/plugins/<id>/lib/`。
/// 只复制并校验数据文件，不执行其中任何代码；安装后需要重启才会进入语言选择。
pub fn install_language_pack(
    config_dir: &Path,
    archive: &Path,
) -> Result<LanguagePackDescriptor, LanguagePackError> {
    if !archive.is_file() {
        return Err(LanguagePackError {
            path: archive.to_path_buf(),
            message: "语言包文件不存在".to_string(),
        });
    }
    let source = LanguagePackSource::Jar(archive.to_path_buf());
    let mut descriptor =
        read_pack_descriptor(&source, false, None)?.ok_or_else(|| LanguagePackError {
            path: archive.to_path_buf(),
            message: "文件不是包含 languageBundle 的语言包".to_string(),
        })?;
    let safe_id: String = descriptor
        .id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if safe_id.is_empty() || safe_id.contains("..") {
        return Err(LanguagePackError {
            path: archive.to_path_buf(),
            message: "语言包插件 id 无效".to_string(),
        });
    }
    let file_name = archive.file_name().ok_or_else(|| LanguagePackError {
        path: archive.to_path_buf(),
        message: "语言包文件名无效".to_string(),
    })?;
    let destination = config_dir
        .join("plugins")
        .join(&safe_id)
        .join("lib")
        .join(file_name);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| LanguagePackError {
            path: parent.to_path_buf(),
            message: format!("创建语言包目录失败: {error}"),
        })?;
    }
    std::fs::copy(archive, &destination).map_err(|error| LanguagePackError {
        path: destination.clone(),
        message: format!("复制语言包失败: {error}"),
    })?;
    descriptor.source = LanguagePackSource::Jar(destination);
    descriptor.bundled = false;
    descriptor.enabled = true;
    Ok(descriptor)
}

/// 读取指定资源路径（供测试与安装校验使用）。
pub fn read_pack_resource(pack: &LanguagePackDescriptor, relative: &str) -> Option<Vec<u8>> {
    let relative = relative.replace('\\', "/");
    if relative.starts_with('/') || relative.split('/').any(|part| part == "..") {
        return None;
    }
    match &pack.source {
        LanguagePackSource::Directory(root) => std::fs::read(root.join(relative)).ok(),
        LanguagePackSource::Jar(jar) => {
            let file = File::open(jar).ok()?;
            let mut archive = zip::ZipArchive::new(file).ok()?;
            let mut entry = archive.by_name(&relative).ok()?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).ok()?;
            Some(bytes)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_language_pack_copies_jar_into_user_plugins_and_validates() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("i18n/plugins/localization-zh/lib/localization-zh.jar");
        let root = std::env::temp_dir().join(format!(
            "keyide-language-pack-install-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let descriptor = install_language_pack(&root, &source).expect("安装官方语言包");
        assert_eq!(descriptor.id, "com.intellij.zh");
        assert_eq!(descriptor.locale.as_str(), "zh-CN");
        assert!(!descriptor.bundled);
        let discovery = discover_language_packs(&root.join("plugins"), None, &[]);
        assert!(discovery.errors.is_empty(), "{:?}", discovery.errors);
        assert!(
            discovery
                .packs
                .iter()
                .any(|pack| pack.id == "com.intellij.zh")
        );
        std::fs::remove_dir_all(root).ok();
    }
}
