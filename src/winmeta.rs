//! Stable Win32 stand-ins for the per-file facts the scan needs that
//! `std::os::windows::fs::MetadataExt` keeps unstable (`windows_by_handle`):
//! the volume a path is on and a file's index on it.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle, GetVolumeInformationW,
    OPEN_EXISTING,
};

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// `C:\` or `\\server\share\` for `path`; None for relative paths.
pub fn volume_root(path: &Path) -> Option<PathBuf> {
    let mut root = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(_) => root.push(c.as_os_str()),
            Component::RootDir => {
                root.push(c.as_os_str());
                return Some(root);
            }
            _ => return None,
        }
    }
    None
}

/// The volume's serial number, like `st_dev` on Unix. Callers only compare
/// for equality, so 0 on failure still groups consistently.
pub fn volume_serial(path: &Path) -> u64 {
    let Some(root) = volume_root(path) else {
        return 0;
    };
    let w = wide(&root);
    let mut serial = 0u32;
    // SAFETY: `w` is NUL-terminated; the out-params we pass are valid.
    let ok = unsafe {
        GetVolumeInformationW(
            w.as_ptr(),
            std::ptr::null_mut(),
            0,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    if ok == 0 { 0 } else { serial as u64 }
}

/// (volume serial, file index) identifying `path` on its volume — the
/// Windows stand-in for (st_dev, st_ino). Falls back to a hash of the path
/// when no handle can be opened: ids stay unique per path but a second
/// hard link to the same file is not recognized.
pub fn file_id(path: &Path) -> (u64, u64) {
    let w = wide(path);
    // SAFETY: `w` is NUL-terminated; a null security descriptor and no
    // template are fine for a metadata-only query.
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if h != INVALID_HANDLE_VALUE {
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is a valid out-buffer and `h` a live handle.
        let ok = unsafe { GetFileInformationByHandle(h, &mut info) };
        // SAFETY: `h` was opened by us and is closed exactly once.
        unsafe { CloseHandle(h) };
        if ok != 0 {
            let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
            return (info.dwVolumeSerialNumber as u64, index);
        }
    }
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    (volume_serial(path), hasher.finish())
}
