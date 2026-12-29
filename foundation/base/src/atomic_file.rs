//! Atomic file replacement shared by user documents and application state.
//!
//! Complete bytes are written and flushed to a unique file in the destination
//! directory before the directory entry is replaced. A failed writer leaves the
//! original entry intact.

use std::borrow::Cow;
use std::fs::{self, File, Permissions};
use std::io::{self, ErrorKind};
use std::path::Path;

/// Write a complete file and atomically replace `path` where supported.
///
/// Existing regular-file permissions (including a Windows DACL) are retained.
/// Symlinks at the final component are followed rather than replaced.
pub fn atomic_write(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let (target, permissions) = write_target(path)?;

    // Replacing a directory entry can succeed without write access to the old file.
    if let Some(permissions) = &permissions {
        if permissions.readonly() {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "file is read-only",
            ));
        }
        fs::OpenOptions::new().write(true).open(&target)?;
    }

    let mut temp = stage(&target, write)?;
    #[cfg(not(windows))]
    if let Some(permissions) = &permissions {
        temp.as_file().set_permissions(permissions.clone())?;
    }
    temp.as_file_mut().sync_all()?;
    let temp = temp.into_temp_path();
    #[cfg(windows)]
    if permissions.is_some() {
        copy_windows_dacl(&target, &temp)?;
    }
    temp.persist(&target).map_err(|err| err.error)
}

/// Write a completely new file; never replace a pre-existing directory entry.
pub fn atomic_create(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let temp = stage(path, write)?;
    temp.as_file().sync_all()?;
    temp.into_temp_path()
        .persist_noclobber(path)
        .map_err(|err| err.error)
}

fn stage(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<tempfile::NamedTempFile> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::Builder::new()
        .prefix(".keyide-write-")
        .tempfile_in(parent)?;
    write(temp.as_file_mut())?;
    Ok(temp)
}

#[cfg(windows)]
fn copy_windows_dacl(source: &Path, destination: &Path) -> io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt as _;

    const DACL_SECURITY_INFORMATION: u32 = 4;
    const SE_DACL_PROTECTED: u16 = 0x1000;
    const PROTECTED_DACL: u32 = 0x8000_0000;
    const UNPROTECTED_DACL: u32 = 0x2000_0000;
    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn GetFileSecurityW(
            path: *const u16,
            flags: u32,
            descriptor: *mut c_void,
            size: u32,
            needed: *mut u32,
        ) -> i32;
        fn GetSecurityDescriptorControl(
            descriptor: *const c_void,
            control: *mut u16,
            revision: *mut u32,
        ) -> i32;
        fn SetFileSecurityW(path: *const u16, flags: u32, descriptor: *const c_void) -> i32;
    }

    fn wide_path(path: &Path) -> io::Result<Vec<u16>> {
        // Canonicalization adds the Windows long-path prefix and makes relative paths absolute.
        Ok(fs::canonicalize(path)?
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect())
    }
    let source = wide_path(source)?;
    let destination = wide_path(destination)?;
    let mut needed = 0;
    // Win32 writes only the required size in the initial probe.
    unsafe {
        GetFileSecurityW(
            source.as_ptr(),
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER) || needed == 0 {
        return Err(error);
    }
    let mut descriptor = vec![0u32; (needed as usize).div_ceil(size_of::<u32>())];
    let mut control = 0;
    let mut revision = 0;
    // The aligned descriptor buffer and both NUL-terminated paths are live throughout.
    unsafe {
        if GetFileSecurityW(
            source.as_ptr(),
            DACL_SECURITY_INFORMATION,
            descriptor.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ) == 0
            || GetSecurityDescriptorControl(descriptor.as_ptr().cast(), &mut control, &mut revision)
                == 0
        {
            return Err(io::Error::last_os_error());
        }
        let protection = if control & SE_DACL_PROTECTED != 0 {
            PROTECTED_DACL
        } else {
            UNPROTECTED_DACL
        };
        if SetFileSecurityW(
            destination.as_ptr(),
            DACL_SECURITY_INFORMATION | protection,
            descriptor.as_ptr().cast(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn write_target(path: &Path) -> io::Result<(Cow<'_, Path>, Option<Permissions>)> {
    let mut target = Cow::Borrowed(path);
    // Follow final-component symlinks without requiring the last target to exist.
    for _ in 0..=64 {
        match fs::symlink_metadata(&target) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::FileTypeExt as _;
                    if metadata.file_type().is_symlink_dir() {
                        return Err(not_a_file());
                    }
                }
                let link = fs::read_link(&target)?;
                target = Cow::Owned(if link.is_absolute() {
                    link
                } else {
                    target.parent().unwrap_or_else(|| Path::new("")).join(link)
                });
            }
            Ok(metadata) if metadata.is_file() => {
                return Ok((target, Some(metadata.permissions())));
            }
            Ok(_) => return Err(not_a_file()),
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok((target, None)),
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        ErrorKind::InvalidInput,
        "too many symbolic links",
    ))
}

fn not_a_file() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, "destination is not a regular file")
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    #[test]
    fn failing_writer_preserves_existing_bytes_and_removes_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.txt");
        fs::write(&path, b"original contents").unwrap();

        let err = atomic_write(&path, |file| {
            file.write_all(b"partial replacement")?;
            assert_eq!(fs::read(&path)?, b"original contents");
            Err(io::Error::other("writer failed"))
        })
        .unwrap_err();

        assert_eq!(err.to_string(), "writer failed");
        assert_eq!(fs::read(&path).unwrap(), b"original contents");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_replacement_removes_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.txt");

        let result = atomic_write(&path, |file| {
            file.write_all(b"new contents")?;
            fs::create_dir(&path)
        });

        assert!(result.is_err());
        assert!(path.is_dir());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn creates_and_replaces_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.txt");

        atomic_write(&path, |file| file.write_all(b"first contents")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first contents");

        atomic_write(&path, |file| file.write_all(b"shorter")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"shorter");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn atomic_create_never_overwrites_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("unique.txt");
        atomic_create(&path, |file| file.write_all(b"first")).unwrap();
        let err = atomic_create(&path, |file| file.write_all(b"second")).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn follows_relative_file_symlink_without_replacing_it() {
        let dir = tempfile::tempdir().unwrap();
        let subdir = dir.path().join("subdir");
        fs::create_dir(&subdir).unwrap();
        let target = dir.path().join("target.txt");
        let link_target = Path::new("..").join("target.txt");
        let link = subdir.join("link.txt");
        fs::write(&target, b"old").unwrap();

        #[cfg(unix)]
        std::os::unix::fs::symlink(&link_target, &link).unwrap();
        #[cfg(windows)]
        if let Err(err) = std::os::windows::fs::symlink_file(&link_target, &link) {
            // A Windows test run without Developer Mode or symlink privilege
            // cannot create the fixture.
            if err.raw_os_error() == Some(1314) {
                return;
            }
            panic!("creating file symlink: {err}");
        }

        atomic_write(&link, |file| file.write_all(b"new")).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), link_target);
        assert_eq!(fs::read(&target).unwrap(), b"new");

        fs::remove_file(&target).unwrap();
        atomic_write(&link, |file| file.write_all(b"recreated")).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), link_target);
        assert_eq!(fs::read(&target).unwrap(), b"recreated");
    }

    #[cfg(unix)]
    #[test]
    fn replacement_preserves_existing_file_mode() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("script");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();

        atomic_write(&path, |file| file.write_all(b"new")).unwrap();

        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }

    #[test]
    fn readonly_target_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.txt");
        fs::write(&path, b"old").unwrap();
        let writable = fs::metadata(&path).unwrap().permissions();
        let mut readonly = writable.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&path, readonly).unwrap();

        let result = atomic_write(&path, |file| file.write_all(b"new"));
        let remained_readonly = fs::metadata(&path).unwrap().permissions().readonly();
        fs::set_permissions(&path, writable).unwrap();

        assert_eq!(result.unwrap_err().kind(), ErrorKind::PermissionDenied);
        assert!(remained_readonly);
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
