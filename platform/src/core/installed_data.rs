use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const MIGRATED: &str = ".legacy-layout-migrated";

pub fn prepare() -> io::Result<()> {
    use crate::paths;

    if std::env::var_os("KEYIDE_CONFIG_DIR").is_some() {
        return Ok(());
    }
    let Some(root) = paths::install_root() else {
        return Ok(());
    };
    let data = root.join("data");
    let prepare = || {
        // Only Setup should provision this directory and its permissions. Probe actual
        // write access before constructing services that can otherwise fail silently.
        let _probe = tempfile::NamedTempFile::new_in(&data)?;
        if let Some(appdata) = std::env::var_os("APPDATA") {
            migrate(&PathBuf::from(appdata).join("keyide"), &data)?;
        }
        Ok::<_, io::Error>(())
    };
    prepare().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("无法准备数据目录 {}：{error}\n请关闭旧版 KeyIDE 后重试。若没有写入权限，请重新安装到有权限的位置。", data.display()),
        )
    })
}

fn migrate(legacy: &Path, data: &Path) -> io::Result<()> {
    let marker = data.join(MIGRATED);
    if marker.is_file() {
        return Ok(());
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(data.join(".legacy-layout.lock"))?;
    lock.lock()?;
    if marker.is_file() {
        return Ok(());
    }
    if !legacy.try_exists()? {
        return File::create_new(marker)?.sync_all();
    }
    require_plain_dir(legacy)?;
    if data.canonicalize()?.starts_with(legacy.canonicalize()?) {
        return Err(io::Error::other("安装目录不能位于旧版 KeyIDE 配置目录内"));
    }

    // Write each file atomically without replacing data already present. A restart can
    // resume after a partially completed copy; the original tree is never removed.
    for entry in legacy.read_dir()? {
        let entry = entry?;
        let name = entry.file_name();
        let source = entry.path();
        let destination = match name.to_str() {
            Some("settings") => data.join("options"),
            Some("themes") => data.join("options").join("themes"),
            Some("extensions") => data.join("plugins"),
            Some("extensions-state.json") => data.join("options").join(&name),
            Some("window-sessions.json") => data.join("workspace").join(&name),
            Some("debug.log" | "crashes") => data.join("log").join(&name),
            Some("standalone-recovery") => {
                copy_recovery(&source, &data.join("recovery/standalone"))?;
                continue;
            }
            Some("projects") => {
                migrate_projects(&source, data)?;
                continue;
            }
            _ => data.join(&name),
        };
        copy_tree(&source, &destination)?;
    }
    File::create_new(marker)?.sync_all()
}

fn migrate_projects(projects: &Path, data: &Path) -> io::Result<()> {
    require_plain_dir(projects)?;
    for project in projects.read_dir()? {
        let project = project?;
        let project_root = project.path();
        require_plain_dir(&project_root)?;
        let id = project.file_name();
        let workspace = data.join("workspace").join(&id);
        for entry in project_root.read_dir()? {
            let entry = entry?;
            let name = entry.file_name();
            let source = entry.path();
            let destination = match name.to_str() {
                Some("settings") => workspace.join("options"),
                Some("index") => continue, // Rebuilt under data/cache.
                Some("local-history") => data.join("LocalHistory").join(&id),
                Some("recovery") => {
                    copy_recovery(&source, &data.join("recovery").join(&id))?;
                    continue;
                }
                _ => workspace.join(&name),
            };
            copy_tree(&source, &destination)?;
        }
    }
    Ok(())
}

fn copy_recovery(source: &Path, destination: &Path) -> io::Result<()> {
    require_plain_dir(source)?;
    for journal in source.read_dir()? {
        let journal = journal?;
        let path = journal.path();
        require_plain_dir(&path)?;
        let lease_path = path.join("owner.lock");
        let _lease = match File::options().read(true).write(true).open(&lease_path) {
            Ok(lease) => {
                lease.try_lock().map_err(|error| {
                    io::Error::other(format!("旧版恢复草稿仍被占用 {}：{error}", path.display()))
                })?;
                lease
            }
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let target = destination.join(journal.file_name());
        fs::create_dir_all(&target)?;
        if let Err(error) = File::create_new(target.join("owner.lock"))
            && error.kind() != ErrorKind::AlreadyExists
        {
            return Err(error);
        }
        for entry in path.read_dir()? {
            let entry = entry?;
            if entry.file_name() != "owner.lock" {
                copy_tree(&entry.path(), &target.join(entry.file_name()))?;
            }
        }
    }
    Ok(())
}

fn plain_metadata(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = path.symlink_metadata()?;
    #[cfg(windows)]
    let reparse_point = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    };
    #[cfg(not(windows))]
    let reparse_point = metadata.is_symlink();
    if reparse_point {
        return Err(io::Error::other(format!(
            "不能自动迁移链接 {}",
            path.display()
        )));
    }
    Ok(metadata)
}

fn require_plain_dir(path: &Path) -> io::Result<()> {
    if !plain_metadata(path)?.is_dir() {
        return Err(io::Error::other(format!("{} 不是目录", path.display())));
    }
    Ok(())
}

fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    let metadata = plain_metadata(source)?;
    if metadata.is_dir() {
        fs::create_dir_all(destination)?;
        for entry in source.read_dir()? {
            let entry = entry?;
            copy_tree(&entry.path(), &destination.join(entry.file_name()))?;
        }
    } else if metadata.is_file() && !destination.try_exists()? {
        let parent = destination.parent().expect("destination has a parent");
        fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        io::copy(&mut File::open(source)?, &mut temporary)?;
        temporary.as_file().sync_all()?;
        if let Err(error) = temporary.persist_noclobber(destination)
            && error.error.kind() != ErrorKind::AlreadyExists
        {
            return Err(error.error);
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn show_error(error: &io::Error) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: isize, message: *const u16, title: *const u16, style: u32) -> i32;
    }
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<_>>();
    let message = wide(&error.to_string());
    let title = wide("KeyIDE");
    // Both arrays are null-terminated and live for the synchronous Win32 call.
    unsafe { MessageBoxW(0, message.as_ptr(), title.as_ptr(), 0x10) };
}

#[cfg(not(windows))]
pub fn show_error(error: &io::Error) {
    eprintln!("KeyIDE: {error}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    #[test]
    fn migration_preserves_settings_plugins_history_and_drafts_without_overwriting() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("legacy");
        let data = temp.path().join("install/data");
        for (path, text) in [
            ("settings/editor.json", "old"),
            ("options/ide.general.xml", "language"),
            ("plugins/chinese/META-INF/plugin.xml", "language pack"),
            ("extensions/plugin.json", "extension"),
            ("window-sessions.json", "windows"),
            ("projects/42/settings/run.json", "project setting"),
            ("projects/42/local-history/history.json", "history"),
            ("projects/42/index/index.bin", "rebuild"),
            ("projects/42/recovery/session-1/owner.lock", ""),
            ("projects/42/recovery/session-1/a.draft", "draft"),
            ("standalone-recovery/session-2/owner.lock", ""),
            ("standalone-recovery/session-2/a.draft", "standalone"),
            ("crashes/crash.json", "crash"),
        ] {
            put(&old, path, text);
        }
        put(&data, "options/editor.json", "new");
        migrate(&old, &data).unwrap();
        for (path, text) in [
            ("options/editor.json", "new"),
            ("options/ide.general.xml", "language"),
            ("plugins/chinese/META-INF/plugin.xml", "language pack"),
            ("plugins/plugin.json", "extension"),
            ("workspace/window-sessions.json", "windows"),
            ("workspace/42/options/run.json", "project setting"),
            ("LocalHistory/42/history.json", "history"),
            ("recovery/42/session-1/a.draft", "draft"),
            ("recovery/standalone/session-2/a.draft", "standalone"),
            ("log/crashes/crash.json", "crash"),
        ] {
            assert_eq!(fs::read_to_string(data.join(path)).unwrap(), text);
        }
        assert!(!data.join("workspace/42/index").exists());
        assert_eq!(
            fs::read_to_string(old.join("settings/editor.json")).unwrap(),
            "old"
        );
        let saved = data.join("recovery/42/session-1/a.draft");
        fs::remove_file(&saved).unwrap();
        migrate(&old, &data).unwrap();
        assert!(
            !saved.exists(),
            "a saved draft must not reappear on subsequent starts"
        );
    }

    #[test]
    fn live_draft_defers_migration_until_its_writer_exits() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("legacy");
        let data = temp.path().join("data");
        fs::create_dir(&data).unwrap();
        let journal = "projects/42/recovery/session-1";
        put(&old, &format!("{journal}/owner.lock"), "");
        put(&old, &format!("{journal}/a.draft"), "draft");
        let lock = File::options()
            .read(true)
            .write(true)
            .open(old.join(journal).join("owner.lock"))
            .unwrap();
        lock.lock().unwrap();
        assert!(
            migrate(&old, &data)
                .unwrap_err()
                .to_string()
                .contains("仍被占用")
        );
        assert!(!data.join(MIGRATED).exists());
        drop(lock);
        migrate(&old, &data).unwrap();
        assert_eq!(
            fs::read_to_string(data.join("recovery/42/session-1/a.draft")).unwrap(),
            "draft"
        );
    }
}
