//! Windows: what GPUI and std don't do. The user's folders, the drive's
//! size, the Run key, running programs, one window per user, and the
//! Recycle Bin.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HWND, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    GetDiskFreeSpaceExW, GetFileInformationByHandle,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Videos, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW,
    SHGetKnownFolderPath,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
};
use windows_sys::core::GUID;

/// `text` as a NUL-terminated wide string.
fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Where Windows keeps the user's `name` folder ("Documents", "Pictures"
/// and so on). OneDrive often moves them into its own folder.
pub fn known_folder(home: &Path, name: &str) -> PathBuf {
    let id: &GUID = match name {
        "Desktop" => &FOLDERID_Desktop,
        "Documents" => &FOLDERID_Documents,
        "Downloads" => &FOLDERID_Downloads,
        "Music" => &FOLDERID_Music,
        "Pictures" => &FOLDERID_Pictures,
        "Videos" => &FOLDERID_Videos,
        _ => return home.join(name),
    };
    let mut path = std::ptr::null_mut();
    // SAFETY: `path` receives a string the shell allocates, freed below
    // whether or not the call succeeded.
    let found = unsafe {
        let ok = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut path) >= 0;
        let found = ok.then(|| {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, len)))
        });
        CoTaskMemFree(path.cast_const().cast());
        found
    };
    found.unwrap_or_else(|| home.join(name))
}

/// The size and free space of the drive `path` is on, in bytes.
pub fn drive_space(path: &Path) -> Option<(u64, u64)> {
    let root = wide(path.ancestors().last()?);
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: `root` is NUL-terminated and the outputs outlive the call.
    let ok =
        unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (ok != 0).then_some((total, free))
}

/// Which file `path` is, the same for all its hard links: the volume and
/// the file's index on it. Opened for no access at all, so a OneDrive
/// placeholder is not downloaded.
pub fn file_id(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    // SAFETY: the handle is open for the call, and the struct is plain data.
    let info = unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        (GetFileInformationByHandle(file.as_raw_handle(), &mut info) != 0).then_some(info)
    }?;
    let index = (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64;
    Some((info.dwVolumeSerialNumber as u64, index))
}

fn reg_string(key: HKEY, subkey: &str, value: &str) -> Option<String> {
    let (subkey, value) = (wide(subkey), wide(value));
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: `buf` holds `size` bytes, and the names are NUL-terminated.
    let found = unsafe {
        RegGetValueW(
            key,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if found != ERROR_SUCCESS {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn reg_dword(key: HKEY, subkey: &str, value: &str) -> Option<u32> {
    let (subkey, value) = (wide(subkey), wide(value));
    let mut data = 0u32;
    let mut size = 4u32;
    // SAFETY: `data` holds the 4 bytes a DWORD takes.
    let found = unsafe {
        RegGetValueW(
            key,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    (found == ERROR_SUCCESS).then_some(data)
}

const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// The Windows version, like "10.0.26100", and its marketing name, like
/// "Windows 11". The registry still says "Windows 10" on 11, so the name
/// comes from the build.
pub fn os_version() -> Option<(String, &'static str)> {
    let major = reg_dword(
        HKEY_LOCAL_MACHINE,
        CURRENT_VERSION,
        "CurrentMajorVersionNumber",
    )?;
    let minor = reg_dword(
        HKEY_LOCAL_MACHINE,
        CURRENT_VERSION,
        "CurrentMinorVersionNumber",
    )?;
    let build = reg_string(HKEY_LOCAL_MACHINE, CURRENT_VERSION, "CurrentBuildNumber")?;
    let name = if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        "Windows 11"
    } else {
        "Windows 10"
    };
    Some((format!("{major}.{minor}.{build}"), name))
}

/// Opening at login: a value in the current user's Run key, which starts
/// the exe with `--login`.
pub mod login {
    use super::*;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Beautiful Disk";
    pub const FLAG: &str = "--login";

    pub fn enabled() -> bool {
        reg_string(HKEY_CURRENT_USER, RUN, NAME).is_some()
    }

    /// Adds or removes the Run value and returns whether it is there now.
    pub fn set(on: bool) -> bool {
        let (key, name) = (wide(RUN), wide(NAME));
        if on {
            let Ok(exe) = std::env::current_exe() else {
                return false;
            };
            let command = wide(format!("\"{}\" {FLAG}", exe.display()));
            // SAFETY: the names and data are NUL-terminated, and the size
            // counts the data's bytes with the NUL.
            let err = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    command.as_ptr().cast(),
                    (command.len() * 2) as u32,
                )
            };
            if err != ERROR_SUCCESS {
                eprintln!("could not add the login item: {err}");
            }
        } else {
            // SAFETY: the names are NUL-terminated.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        }
        enabled()
    }

    pub fn launched_at_login() -> bool {
        std::env::args().any(|arg| arg == FLAG)
    }
}

/// The time now, local or UTC, as year, month, day, hour, minute, second.
pub fn time_now(local: bool) -> [u16; 6] {
    // SAFETY: both fill in the struct given and nothing else.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        if local {
            GetLocalTime(&mut t);
        } else {
            GetSystemTime(&mut t);
        }
        t
    };
    [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond]
}

/// Lowercase names of the programs running, like "chrome.exe".
pub fn running_programs() -> Vec<String> {
    let mut names = Vec::new();
    // SAFETY: the snapshot is closed below, and each entry is read into a
    // zeroed struct whose size is set as the API asks.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return names;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            names.push(String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase());
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    names
}

fn hwnd(window: &Window) -> Option<HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

/// Takes the window off screen without closing it, so its scan stays
/// ready. The notification area icon brings it back.
pub fn hide(window: &Window) {
    if let Some(hwnd) = hwnd(window) {
        // SAFETY: GPUI's handle is the window's live HWND.
        unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
}

/// Shows a hidden or minimized window and brings it to the front.
/// GPUI's activation only focuses a window that is already showing.
pub fn show(window: &Window) {
    if let Some(hwnd) = hwnd(window) {
        raise(hwnd);
    }
}

fn raise(hwnd: HWND) {
    // SAFETY: plain calls on a window handle; a stale one only fails.
    unsafe {
        let restore = if IsIconic(hwnd) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        ShowWindow(hwnd, restore);
        SetForegroundWindow(hwnd);
    }
}

/// Whether this is the only copy running for this user. A second launch,
/// like clicking the Start menu entry while the app waits in the
/// notification area, shows the first copy's window instead and returns
/// false. A copy started by an update (`--updated`) waits for the old one
/// to quit instead.
pub fn first_instance() -> bool {
    let name = wide(r"Local\BeautifulDisk");
    let updated = std::env::args().any(|arg| arg == "--updated");
    for _ in 0..50 {
        // SAFETY: the name is NUL-terminated. The winning handle is never
        // closed, so the mutex lasts as long as the app.
        let exists = unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            let exists = GetLastError() == ERROR_ALREADY_EXISTS;
            if exists && !mutex.is_null() {
                CloseHandle(mutex);
            }
            exists
        };
        if !exists {
            return true;
        }
        if !updated {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let (class, title) = (wide("Zed::Window"), wide("Beautiful Disk"));
    // SAFETY: both names are NUL-terminated.
    let other = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
    if !other.is_null() {
        raise(other);
    }
    false
}

/// Empties the Recycle Bin on every drive, without asking: the app already
/// asked.
pub fn empty_recycle_bin() -> bool {
    // SAFETY: null window and root mean every drive, with no UI.
    unsafe {
        SHEmptyRecycleBinW(
            std::ptr::null_mut(),
            std::ptr::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        ) >= 0
    }
}
