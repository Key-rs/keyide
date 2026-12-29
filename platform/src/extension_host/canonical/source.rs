//! 安装源读取与安全落盘：目录或 `.keyplugin` 归档。
//!
//! 先按包契约只读检查（条目/大小/路径/必需资源），确认安装后再复制或解压到暂存目录，
//! 由调用方原子切换到正式包目录。所有落盘路径再次校验，避免校验后路径被替换。

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use keyide_plugin_api::{
    MANIFEST_FILE_NAME, MAX_MANIFEST_BYTES, PACKAGE_EXTENSION, PackageEntry, PackageLimits,
    PluginManifest, parse_manifest, validate_package_entries,
};

const SKIPPED_DIRS: &[&str] = &["node_modules", "target"];

#[derive(Clone, Debug)]
pub struct InspectedSource {
    pub manifest: PluginManifest,
    pub source: PathBuf,
    pub entries: Vec<PackageEntry>,
}

pub fn inspect_source(source: &Path) -> Result<InspectedSource, String> {
    let metadata = fs::metadata(source).map_err(|error| {
        format!(
            "{}: cannot inspect plugin source: {error}",
            source.display()
        )
    })?;
    if metadata.is_dir() {
        inspect_directory(source)
    } else if source
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(PACKAGE_EXTENSION))
    {
        inspect_archive(source)
    } else {
        Err(format!(
            "{}: expected a plugin directory or .{PACKAGE_EXTENSION} package",
            source.display()
        ))
    }
}

fn inspect_directory(root: &Path) -> Result<InspectedSource, String> {
    let manifest_path = root.join(MANIFEST_FILE_NAME);
    let manifest = read_manifest_file(&manifest_path)?;
    let mut entries = Vec::new();
    collect_directory_entries(root, root, &mut entries, &PackageLimits::default())?;
    validate_package_entries(&manifest, &entries, &PackageLimits::default())
        .into_iter()
        .next()
        .map_or(Ok(()), |violation| {
            Err(format!("{}: {violation}", root.display()))
        })?;
    Ok(InspectedSource {
        manifest,
        source: root.to_path_buf(),
        entries,
    })
}

fn inspect_archive(path: &Path) -> Result<InspectedSource, String> {
    let limits = PackageLimits::default();
    let file = File::open(path)
        .map_err(|error| format!("{}: cannot open package: {error}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("{}: invalid ZIP package: {error}", path.display()))?;
    if archive.len() > limits.max_entries {
        return Err(format!(
            "{}: package has {} entries (limit {})",
            path.display(),
            archive.len(),
            limits.max_entries
        ));
    }
    let mut entries = Vec::with_capacity(archive.len());
    let mut manifest_index = None;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| {
            format!("{}: cannot read ZIP entry {index}: {error}", path.display())
        })?;
        let name = entry.name().to_string();
        if !entry.is_dir() && name == MANIFEST_FILE_NAME {
            manifest_index = Some(index);
        }
        entries.push(PackageEntry {
            path: name,
            uncompressed_size: entry.size(),
            is_dir: entry.is_dir(),
            is_symlink: entry.is_symlink(),
        });
    }
    let manifest_index = manifest_index.ok_or_else(|| {
        format!(
            "{}: package root must contain {MANIFEST_FILE_NAME}",
            path.display()
        )
    })?;
    let manifest_text = {
        let mut entry = archive.by_index(manifest_index).map_err(|error| {
            format!(
                "{}: cannot read {MANIFEST_FILE_NAME}: {error}",
                path.display()
            )
        })?;
        if entry.size() > limits.max_manifest_bytes {
            return Err(format!(
                "{}: manifest is {} bytes (limit {})",
                path.display(),
                entry.size(),
                limits.max_manifest_bytes
            ));
        }
        let mut text = String::new();
        entry.read_to_string(&mut text).map_err(|error| {
            format!(
                "{}: {MANIFEST_FILE_NAME} is not UTF-8: {error}",
                path.display()
            )
        })?;
        text
    };
    let manifest =
        parse_manifest(&manifest_text).map_err(|error| format!("{}: {error}", path.display()))?;
    if let Some(violation) = validate_package_entries(&manifest, &entries, &limits)
        .into_iter()
        .next()
    {
        return Err(format!("{}: {violation}", path.display()));
    }
    Ok(InspectedSource {
        manifest,
        source: path.to_path_buf(),
        entries,
    })
}

fn read_manifest_file(path: &Path) -> Result<PluginManifest, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("{}: cannot read manifest: {error}", path.display()))?;
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "{}: manifest is {} bytes (limit {MAX_MANIFEST_BYTES})",
            path.display(),
            metadata.len()
        ));
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("{}: cannot read manifest: {error}", path.display()))?;
    parse_manifest(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn collect_directory_entries(
    root: &Path,
    directory: &Path,
    out: &mut Vec<PackageEntry>,
    limits: &PackageLimits,
) -> Result<(), String> {
    let mut children = fs::read_dir(directory)
        .map_err(|error| format!("{}: cannot read directory: {error}", directory.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("{}: cannot read directory: {error}", directory.display()))?;
    children.sort_by_key(|entry| entry.file_name());
    for child in children {
        let path = child.path();
        let file_type = child
            .file_type()
            .map_err(|error| format!("{}: cannot read file type: {error}", path.display()))?;
        if file_type.is_symlink() {
            return Err(format!("{}: symlinks are not allowed", path.display()));
        }
        let name = child
            .file_name()
            .into_string()
            .map_err(|_| format!("{}: file name is not UTF-8", path.display()))?;
        if file_type.is_dir() {
            if name.starts_with('.') || SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_directory_entries(root, &path, out, limits)?;
            if out.len() > limits.max_entries {
                return Err(format!(
                    "{}: package exceeds {} entries",
                    root.display(),
                    limits.max_entries
                ));
            }
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(|_| format!("{}: path escaped plugin root", path.display()))?;
            let entry_path = relative_to_zip_path(relative)?;
            let size = child
                .metadata()
                .map_err(|error| format!("{}: cannot read metadata: {error}", path.display()))?
                .len();
            out.push(PackageEntry::file(entry_path, size));
            if out.len() > limits.max_entries {
                return Err(format!(
                    "{}: package exceeds {} entries",
                    root.display(),
                    limits.max_entries
                ));
            }
        } else {
            return Err(format!("{}: unsupported file type", path.display()));
        }
    }
    Ok(())
}

fn relative_to_zip_path(relative: &Path) -> Result<String, String> {
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(
                part.to_str()
                    .ok_or_else(|| format!("{}: path is not UTF-8", relative.display()))?
                    .to_string(),
            ),
            _ => {
                return Err(format!(
                    "{}: unsupported path component",
                    relative.display()
                ));
            }
        }
    }
    Ok(parts.join("/"))
}

/// 把已检查过的源写入暂存目录；目录只复制已校验文件，归档逐个文件流式写出并再次限制大小。
pub fn extract_source(source: &InspectedSource, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|error| {
        format!(
            "{}: cannot create staging directory: {error}",
            destination.display()
        )
    })?;
    if source.source.is_dir() {
        for entry in &source.entries {
            if entry.is_dir {
                continue;
            }
            let relative = safe_relative(&entry.path)?;
            let from = source.source.join(&relative);
            let to = destination.join(&relative);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|error| {
                    format!("{}: cannot create directory: {error}", parent.display())
                })?;
            }
            copy_file_bounded(&from, &to, entry.uncompressed_size)?;
        }
        return Ok(());
    }
    let file = File::open(&source.source)
        .map_err(|error| format!("{}: cannot open package: {error}", source.source.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("{}: invalid ZIP package: {error}", source.source.display()))?;
    for entry in &source.entries {
        if entry.is_dir {
            continue;
        }
        let relative = safe_relative(&entry.path)?;
        let to = destination.join(&relative);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("{}: cannot create directory: {error}", parent.display())
            })?;
        }
        let file = archive.by_name(&entry.path).map_err(|error| {
            format!(
                "{}: cannot read `{}`: {error}",
                source.source.display(),
                entry.path
            )
        })?;
        if entry.uncompressed_size > keyide_plugin_api::MAX_PACKAGE_FILE_BYTES
            || file.size() > keyide_plugin_api::MAX_PACKAGE_FILE_BYTES
        {
            return Err(format!(
                "{}: entry `{}` exceeds size limit",
                source.source.display(),
                entry.path
            ));
        }
        let mut output = File::create(&to)
            .map_err(|error| format!("{}: cannot create file: {error}", to.display()))?;
        let mut limited = file.take(entry.uncompressed_size.saturating_add(1));
        let written = std::io::copy(&mut limited, &mut output).map_err(|error| {
            format!(
                "{}: cannot extract `{}`: {error}",
                source.source.display(),
                entry.path
            )
        })?;
        output
            .flush()
            .map_err(|error| format!("{}: cannot flush extracted file: {error}", to.display()))?;
        if written != entry.uncompressed_size {
            return Err(format!(
                "{}: entry `{}` size changed during extraction ({written} != {})",
                source.source.display(),
                entry.path,
                entry.uncompressed_size
            ));
        }
    }
    Ok(())
}

fn safe_relative(path: &str) -> Result<PathBuf, String> {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(format!("unsafe package path `{path}`"));
    }
    let mut out = PathBuf::new();
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!("unsafe package path `{path}`"));
        }
        out.push(segment);
    }
    Ok(out)
}

fn copy_file_bounded(from: &Path, to: &Path, expected_size: u64) -> Result<(), String> {
    let metadata = fs::metadata(from)
        .map_err(|error| format!("{}: cannot read source file: {error}", from.display()))?;
    if !metadata.is_file() {
        return Err(format!("{}: source is not a regular file", from.display()));
    }
    if metadata.len() != expected_size {
        return Err(format!(
            "{}: source file changed during validation ({} != {expected_size})",
            from.display(),
            metadata.len()
        ));
    }
    let mut input = File::open(from)
        .map_err(|error| format!("{}: cannot open source file: {error}", from.display()))?;
    let mut output = File::create(to)
        .map_err(|error| format!("{}: cannot create file: {error}", to.display()))?;
    let mut limited = (&mut input).take(expected_size.saturating_add(1));
    let written = std::io::copy(&mut limited, &mut output)
        .map_err(|error| format!("{}: cannot copy file: {error}", from.display()))?;
    output
        .flush()
        .map_err(|error| format!("{}: cannot flush file: {error}", to.display()))?;
    if written != expected_size {
        return Err(format!(
            "{}: source file changed while copying ({written} != {expected_size})",
            from.display()
        ));
    }
    Ok(())
}
