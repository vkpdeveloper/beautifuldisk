//! Directory listing. On macOS `getattrlistbulk(2)` returns names, types and
//! sizes for a whole batch of entries in one syscall, instead of one
//! `readdir` plus one `lstat` per entry. Linux has no such call, so it reads
//! names with `readdir` and sizes with `fstatat` relative to the open folder.
//! Windows: `FindFirstFileExW` returns names, attributes and sizes together,
//! like macOS.

#[cfg(target_os = "macos")]
use std::cell::RefCell;
#[cfg(unix)]
use std::ffi::CString;
use std::ffi::OsStr;
#[cfg(target_os = "macos")]
use std::ffi::c_void;
#[cfg(unix)]
use std::io;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

#[cfg(windows)]
pub use windows::{Dir, in_the_cloud, on_disk, raise_fd_limit};

/// The disk `md` is on, as [`Entry::dev`] has it.
#[cfg(unix)]
pub fn device(md: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::dev(md)
}

/// Bytes `md`'s file takes on disk.
#[cfg(unix)]
pub fn on_disk(md: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::blocks(md) * 512
}

/// What deleting this name frees, counted like the scan: a file with
/// several hard links shares its size between them. Windows: std can't
/// tell the links apart, so each counts whole.
pub fn share(md: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    let links = std::os::unix::fs::MetadataExt::nlink(md).max(1);
    #[cfg(windows)]
    let links = 1;
    on_disk(md) / links
}

/// Windows: always 0. The walk never follows a link or junction, and only
/// those lead to another disk from inside a folder.
#[cfg(windows)]
pub fn device(_md: &std::fs::Metadata) -> u64 {
    0
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    Symlink,
    Other,
}

pub struct Entry<'a> {
    pub name: &'a OsStr,
    pub kind: Kind,
    /// Same value as `MetadataExt::dev`.
    pub dev: u64,
    pub links: u32,
    /// Allocated bytes on disk (0 for directories).
    pub size: u64,
}

// `vtype` values from <sys/vnode.h>.
#[cfg(target_os = "macos")]
const VREG: u32 = 1;
#[cfg(target_os = "macos")]
const VDIR: u32 = 2;
#[cfg(target_os = "macos")]
const VLNK: u32 = 5;

#[cfg(target_os = "macos")]
const BUF_SIZE: usize = 256 * 1024;

#[cfg(target_os = "macos")]
thread_local! {
    static BUF: RefCell<Vec<u8>> = RefCell::new(vec![0; BUF_SIZE]);
}

/// Directories held open at once by [`Dir::open_child`]. Each costs a file
/// descriptor, so past the budget children are opened by path later.
#[cfg(unix)]
static OPEN: AtomicUsize = AtomicUsize::new(0);
#[cfg(unix)]
static BUDGET: AtomicUsize = AtomicUsize::new(0);

/// Raises the open-file limit (256 by default for apps run from a terminal)
/// and sizes the budget of held-open directories to half of it.
#[cfg(unix)]
pub fn raise_fd_limit() {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 {
            limit.rlim_cur = limit.rlim_max.min(8192);
            libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
            libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit);
        }
    }
    BUDGET.store(limit.rlim_cur as usize / 2, Relaxed);
}

#[cfg(unix)]
const OPEN_FLAGS: libc::c_int =
    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;

/// An open directory.
#[cfg(unix)]
pub struct Dir {
    fd: libc::c_int,
    counted: bool,
}

#[cfg(unix)]
impl Drop for Dir {
    fn drop(&mut self) {
        unsafe { libc::close(self.fd) };
        if self.counted {
            OPEN.fetch_sub(1, Relaxed);
        }
    }
}

#[cfg(target_os = "macos")]
fn u32_at(buf: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes(buf[at..at + 4].try_into().unwrap())
}

#[cfg(target_os = "macos")]
fn u64_at(buf: &[u8], at: usize) -> u64 {
    u64::from_ne_bytes(buf[at..at + 8].try_into().unwrap())
}

#[cfg(unix)]
impl Dir {
    /// Opens by full path. Does not follow a symlinked `path`.
    pub fn open(path: &Path) -> io::Result<Dir> {
        let path = CString::new(path.as_os_str().as_bytes())?;
        let fd = unsafe { libc::open(path.as_ptr(), OPEN_FLAGS) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Dir { fd, counted: false })
    }

    /// Opens a child relative to this directory, resolving one name instead
    /// of every ancestor. Returns `None` when over budget or on error; the
    /// caller opens by path then.
    pub fn open_child(&self, name: &OsStr) -> Option<Dir> {
        if OPEN.fetch_add(1, Relaxed) >= BUDGET.load(Relaxed) {
            OPEN.fetch_sub(1, Relaxed);
            return None;
        }
        let fd = CString::new(name.as_bytes())
            .ok()
            .map(|name| unsafe { libc::openat(self.fd, name.as_ptr(), OPEN_FLAGS) })
            .filter(|fd| *fd >= 0);
        if fd.is_none() {
            OPEN.fetch_sub(1, Relaxed);
        }
        fd.map(|fd| Dir { fd, counted: true })
    }

    /// Calls `f` for every entry.
    #[cfg(target_os = "macos")]
    pub fn read(&self, mut f: impl FnMut(Entry)) -> io::Result<()> {
        let mut attrs = libc::attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: libc::ATTR_CMN_RETURNED_ATTRS
                | libc::ATTR_CMN_NAME
                | libc::ATTR_CMN_DEVID
                | libc::ATTR_CMN_OBJTYPE,
            volattr: 0,
            dirattr: libc::ATTR_DIR_MOUNTSTATUS,
            fileattr: libc::ATTR_FILE_LINKCOUNT | libc::ATTR_FILE_ALLOCSIZE,
            forkattr: 0,
        };

        BUF.with_borrow_mut(|buf| {
            loop {
                // FSOPT_PACK_INVAL_ATTRS keeps every requested common
                // attribute in place, but a folder's record holds only folder
                // attributes and anything else's only file attributes.
                let count = unsafe {
                    libc::getattrlistbulk(
                        self.fd,
                        (&raw mut attrs).cast::<c_void>(),
                        buf.as_mut_ptr().cast::<c_void>(),
                        buf.len(),
                        libc::FSOPT_PACK_INVAL_ATTRS as u64,
                    )
                };
                if count < 0 {
                    return Err(io::Error::last_os_error());
                }
                if count == 0 {
                    return Ok(());
                }

                let mut record = 0;
                for _ in 0..count {
                    let rec = &buf[record..];
                    let len = u32_at(rec, 0) as usize;
                    // Layout, in the kernel's fixed order: u32 length,
                    // attribute_set_t (20 bytes), name attrreference_t, dev_t,
                    // fsobj_type_t, then for a folder u32 mount status, and
                    // for anything else u32 link count and off_t alloc size.
                    let name_ref = 4 + 20;
                    let name_offset = u32_at(rec, name_ref) as i32;
                    let name_len = u32_at(rec, name_ref + 4) as usize;
                    let name_start = (name_ref as i64 + name_offset as i64) as usize;
                    // The length includes the trailing NUL.
                    let name = &rec[name_start..name_start + name_len.saturating_sub(1)];
                    let dev = u32_at(rec, 32) as i32;
                    let (kind, links, size) = match u32_at(rec, 36) {
                        // A folder with another volume mounted on it reports
                        // this volume's device, so the scan's device check
                        // can't catch it. Walking it would read that volume,
                        // and a network share that stops answering would
                        // stall the scan for good, so it isn't a folder here.
                        VDIR if u32_at(rec, 40) & libc::DIR_MNTSTATUS_MNTPOINT != 0 => {
                            (Kind::Other, 0, 0)
                        }
                        VDIR => (Kind::Dir, 0, 0),
                        vtype => {
                            let kind = match vtype {
                                VREG => Kind::File,
                                VLNK => Kind::Symlink,
                                _ => Kind::Other,
                            };
                            (kind, u32_at(rec, 40), u64_at(rec, 44))
                        }
                    };
                    f(Entry {
                        name: OsStr::from_bytes(name),
                        kind,
                        // dev_t is signed; sign-extend like std's st_dev conversion.
                        dev: dev as u64,
                        links,
                        size,
                    });
                    record += len;
                }
            }
        })
    }

    /// Calls `f` for every entry.
    #[cfg(target_os = "linux")]
    pub fn read(&self, mut f: impl FnMut(Entry)) -> io::Result<()> {
        // fdopendir takes the descriptor over, so give it a copy.
        let fd = unsafe { libc::dup(self.fd) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let dir = unsafe { libc::fdopendir(fd) };
        if dir.is_null() {
            let err = io::Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(err);
        }
        loop {
            let entry = unsafe { libc::readdir(dir) };
            if entry.is_null() {
                break;
            }
            let name = unsafe { std::ffi::CStr::from_ptr((*entry).d_name.as_ptr()) };
            let bytes = name.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            let mut stat: libc::stat = unsafe { std::mem::zeroed() };
            let found = unsafe {
                libc::fstatat(self.fd, name.as_ptr(), &mut stat, libc::AT_SYMLINK_NOFOLLOW)
            };
            if found != 0 {
                continue;
            }
            let kind = match stat.st_mode & libc::S_IFMT {
                libc::S_IFREG => Kind::File,
                libc::S_IFDIR => Kind::Dir,
                libc::S_IFLNK => Kind::Symlink,
                _ => Kind::Other,
            };
            f(Entry {
                name: OsStr::from_bytes(bytes),
                kind,
                dev: stat.st_dev as u64,
                links: stat.st_nlink as u32,
                // Like macOS, folders themselves count as 0 bytes.
                size: if kind == Kind::Dir {
                    0
                } else {
                    stat.st_blocks as u64 * 512
                },
            });
        }
        unsafe { libc::closedir(dir) };
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::{OsStr, OsString};
    use std::io;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE,
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SPARSE_FILE, FIND_FIRST_EX_LARGE_FETCH,
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        GetCompressedFileSizeW, INVALID_FILE_SIZE, WIN32_FIND_DATAW,
    };

    use super::{Entry, Kind};

    /// Set in the reparse tag of links: symlinks, junctions and mounted
    /// volumes. Never followed, so the walk stays on this disk.
    const NAME_SURROGATE: u32 = 0x2000_0000;
    /// Not on this PC: OneDrive and other cloud placeholders. Reading the
    /// file would download it.
    const IN_THE_CLOUD: u32 = FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_OFFLINE;
    /// A folder the cloud hasn't even listed here yet: opening it would
    /// fetch the listing, and could wait on the network.
    const NOT_LISTED: u32 = FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE;
    /// NTFS stores files in whole clusters of this size by default.
    const CLUSTER: u64 = 4096;

    /// Nothing to raise: Windows has no limit on open handles to speak of,
    /// and the walk holds none between listings.
    pub fn raise_fd_limit() {}

    /// A folder, read by path.
    pub struct Dir {
        path: PathBuf,
    }

    impl Dir {
        /// Fails for links and junctions, like `O_NOFOLLOW`.
        pub fn open(path: &Path) -> io::Result<Dir> {
            if !std::fs::symlink_metadata(path)?.is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            Ok(Dir {
                path: path.to_path_buf(),
            })
        }

        /// Listing needs no open handle, so the walk opens children by path.
        pub fn open_child(&self, _name: &OsStr) -> Option<Dir> {
            None
        }

        /// Calls `f` for every entry.
        pub fn read(&self, mut f: impl FnMut(Entry)) -> io::Result<()> {
            let pattern = long_path(&self.path.join("*"));
            // SAFETY: WIN32_FIND_DATAW is plain data; zeroes are valid.
            let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
            // SAFETY: `pattern` is NUL-terminated and `data` outlives the call.
            let handle = unsafe {
                FindFirstFileExW(
                    pattern.as_ptr(),
                    FindExInfoBasic,
                    (&raw mut data).cast(),
                    FindExSearchNameMatch,
                    std::ptr::null(),
                    FIND_FIRST_EX_LARGE_FETCH,
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                let err = io::Error::last_os_error();
                return match err.raw_os_error() {
                    Some(code) if code == ERROR_FILE_NOT_FOUND as i32 => Ok(()),
                    _ => Err(err),
                };
            }
            loop {
                let len = data.cFileName.iter().position(|&c| c == 0);
                let name = OsString::from_wide(&data.cFileName[..len.unwrap_or(0)]);
                if name != "." && name != ".." {
                    let (kind, size) = kind_and_size(&data, || self.path.join(&name));
                    f(Entry {
                        name: &name,
                        kind,
                        dev: 0,
                        links: 1,
                        size,
                    });
                }
                // SAFETY: `handle` is open and `data` outlives the call.
                if unsafe { FindNextFileW(handle, &mut data) } == 0 {
                    break;
                }
            }
            // SAFETY: opened above and closed once.
            unsafe { FindClose(handle) };
            Ok(())
        }
    }

    fn kind_and_size(data: &WIN32_FIND_DATAW, path: impl Fn() -> PathBuf) -> (Kind, u64) {
        let attrs = data.dwFileAttributes;
        let reparse = attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        // dwReserved0 holds the reparse tag when there is one.
        if reparse && data.dwReserved0 & NAME_SURROGATE != 0 {
            return (Kind::Symlink, 0);
        }
        if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
            let listed = attrs & NOT_LISTED == 0;
            return (if listed { Kind::Dir } else { Kind::Other }, 0);
        }
        if attrs & IN_THE_CLOUD != 0 {
            return (Kind::File, 0);
        }
        let len = (data.nFileSizeHigh as u64) << 32 | data.nFileSizeLow as u64;
        // Compressed and sparse files take less than their length.
        let size = if attrs & (FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_SPARSE_FILE) != 0 {
            allocated(&path()).unwrap_or(len)
        } else {
            len
        };
        (Kind::File, size.next_multiple_of(CLUSTER))
    }

    /// Whether the file is only a placeholder, its data still in the cloud.
    pub fn in_the_cloud(md: &std::fs::Metadata) -> bool {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes() & IN_THE_CLOUD != 0
    }

    /// Bytes `md`'s file takes on disk, like the walk counts them.
    pub fn on_disk(md: &std::fs::Metadata) -> u64 {
        if in_the_cloud(md) {
            0
        } else {
            md.len().next_multiple_of(CLUSTER)
        }
    }

    fn allocated(path: &Path) -> Option<u64> {
        let wide = long_path(path);
        let mut high = 0u32;
        // SAFETY: `wide` is NUL-terminated and `high` outlives the call.
        let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
        if low == INVALID_FILE_SIZE && io::Error::last_os_error().raw_os_error() != Some(0) {
            return None;
        }
        Some((high as u64) << 32 | low as u64)
    }

    /// `path` as a NUL-terminated wide string Windows reads past 260
    /// characters: `\\?\C:\...` or `\\?\UNC\server\share\...`. That form
    /// takes only `\` as a separator, so `/` becomes `\`.
    pub(super) fn long_path(path: &Path) -> Vec<u16> {
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .map(|c| if c == '/' as u16 { '\\' as u16 } else { c })
            .collect();
        let text = String::from_utf16_lossy(&wide);
        let prefix: Vec<u16> = if text.starts_with(r"\\?\") || !path.is_absolute() {
            Vec::new()
        } else if text.starts_with(r"\\") {
            return r"\\?\UNC"
                .encode_utf16()
                .chain(wide[1..].iter().copied())
                .chain([0])
                .collect();
        } else {
            r"\\?\".encode_utf16().collect()
        };
        prefix.into_iter().chain(wide).chain([0]).collect()
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::windows::long_path;
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn entries(dir: &Path) -> HashMap<String, (Kind, u64)> {
        let mut found = HashMap::new();
        Dir::open(dir)
            .unwrap()
            .read(|e| {
                found.insert(e.name.to_string_lossy().into_owned(), (e.kind, e.size));
            })
            .unwrap();
        found
    }

    /// A junction can point anywhere, another disk included, so the walk
    /// must never go through one.
    #[test]
    fn junctions_and_links_are_not_folders() {
        let dir = std::env::temp_dir().join(format!("bd-junction-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::create_dir_all(dir.join("elsewhere")).unwrap();
        fs::write(dir.join("file"), vec![1u8; 10_000]).unwrap();
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(dir.join("junction"))
            .arg(dir.join("elsewhere"))
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");

        let found = entries(&dir);
        assert!(found["sub"].0 == Kind::Dir);
        assert!(found["junction"].0 == Kind::Symlink);
        let (kind, size) = found["file"];
        assert!(kind == Kind::File && size == 12_288, "whole clusters");
        assert!(Dir::open(&dir.join("junction")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_folders_past_260_characters() {
        let root = std::env::temp_dir().join(format!("bd-long-{}", std::process::id()));
        let deep = (0..12).fold(root.clone(), |p, i| {
            p.join(format!("folder-{i:02}-{}", "x".repeat(20)))
        });
        assert!(deep.as_os_str().len() > 300);
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("file"), "x").unwrap();
        assert!(entries(&deep).contains_key("file"));
        // Forward slashes, as paths joined from "AppData/Local" have.
        let mixed = PathBuf::from(deep.to_string_lossy().replacen('\\', "/", 3));
        assert!(entries(&mixed).contains_key("file"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn long_paths_get_the_verbatim_prefix() {
        let text = |p: &str| {
            String::from_utf16_lossy(&long_path(Path::new(p)))
                .trim_end_matches('\0')
                .to_string()
        };
        assert_eq!(
            text(r"C:\Users\sam/AppData/Local"),
            r"\\?\C:\Users\sam\AppData\Local"
        );
        assert_eq!(text(r"\\server\share\x"), r"\\?\UNC\server\share\x");
        assert_eq!(text(r"\\?\C:\x"), r"\\?\C:\x");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;

    fn entries(dir: &Path) -> HashMap<String, (Kind, u32, u64)> {
        let mut found = HashMap::new();
        Dir::open(dir)
            .unwrap()
            .read(|e| {
                let name = e.name.to_string_lossy().into_owned();
                found.insert(name, (e.kind, e.links, e.size));
            })
            .unwrap();
        found
    }

    #[test]
    fn reads_files_folders_and_links() {
        let dir = std::env::temp_dir().join(format!("bd-bulk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("file"), vec![1u8; 100_000]).unwrap();
        fs::hard_link(dir.join("file"), dir.join("link")).unwrap();
        std::os::unix::fs::symlink("file", dir.join("sym")).unwrap();

        let found = entries(&dir);
        let (kind, links, size) = found["file"];
        assert!(kind == Kind::File && links == 2 && size >= 100_000);
        assert!(found["sub"] == (Kind::Dir, 0, 0));
        assert!(found["sym"].0 == Kind::Symlink);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A share that stops answering hung the scan in the read of its root.
    #[test]
    fn mount_points_are_not_folders() {
        let found = entries(Path::new("/"));
        assert!(found["usr"].0 == Kind::Dir);
        // devfs is mounted on /dev.
        assert!(found["dev"].0 == Kind::Other);
    }
}
