//! Validate the handles we read. Checking a path before opening it leaves
//! a window for a link or junction to replace a directory.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

pub fn read(root: &Path, path: &str, limit: usize) -> Result<Vec<u8>, String> {
    let file = open(root, path).map_err(|e| format!("{path}: {e}"))?;
    if !file
        .metadata()
        .map_err(|e| format!("{path}: {e}"))?
        .is_file()
    {
        return Err(format!("Expected a regular file: {path}"));
    }
    let mut bytes = vec![];
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{path}: {e}"))?;
    Ok(bytes)
}

#[cfg(unix)]
fn open(root: &Path, path: &str) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open, openat};
    let flags = OFlags::CLOEXEC | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    // The root is canonical and absolute. Walk it by handle as well,
    // so a renamed ancestor cannot redirect a subsequent dependency.
    let mut parent = open("/", flags | OFlags::DIRECTORY, Mode::empty())?;
    for part in root.strip_prefix("/").map_err(io::Error::other)? {
        parent = openat(&parent, part, flags | OFlags::DIRECTORY, Mode::empty())?;
    }
    for part in path.split('/') {
        parent = openat(&parent, part, flags, Mode::empty())?;
    }
    Ok(parent.into())
}

#[cfg(windows)]
fn open(root: &Path, path: &str) -> io::Result<File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ,
    };
    let mut current = root.to_path_buf();
    let mut parents = Vec::new();
    let mut parts = path.split('/');
    loop {
        // Keep parents open without write or delete sharing until the leaf
        // is open. Inspect reparse points themselves without following them.
        let handle = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&current)?;
        if handle.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::other(
                "Linked files and folders are not supported",
            ));
        }
        verify_handle(root, &handle)?;
        let Some(part) = parts.next() else {
            return Ok(handle);
        };
        parents.push(handle);
        current.push(part);
    }
}

#[cfg(windows)]
fn verify_handle(root: &Path, file: &File) -> io::Result<()> {
    use std::{
        ffi::OsString,
        os::windows::{ffi::OsStringExt, io::AsRawHandle},
    };
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut buffer = vec![0u16; 32768];
    // SAFETY: file remains open throughout this call. The writable buffer
    // contains the supplied number of UTF-16 code units.
    let n = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if n == 0 {
        return Err(io::Error::last_os_error());
    }
    if n >= buffer.len() || !Path::new(&OsString::from_wide(&buffer[..n])).starts_with(root) {
        return Err(io::Error::other(
            "Opened file is outside the selected folder",
        ));
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn refuses_a_handle_resolved_outside_the_root() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    assert!(verify_handle(&root.path().canonicalize().unwrap(), outside.as_file()).is_err());
}

#[cfg(all(test, unix))]
#[test]
fn refuses_a_symlinked_directory() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("demo.scad"), "cube(1);").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("lib")).unwrap();
    assert!(read(root.path(), "lib/demo.scad", 100).is_err());
}
#[cfg(not(any(windows, unix)))]
fn open(_: &Path, _: &str) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Use a verified file snapshot on this platform.",
    ))
}
