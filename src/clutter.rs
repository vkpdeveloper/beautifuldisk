//! Developer clutter: caches, build output, agent worktrees, simulators and
//! old backups, found from the scanned tree and cleared on request.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use dither_gpui::dither_core::Tone;
use gpui_kit::Image;
use rayon::prelude::*;

mod apps;
mod dev;
mod leftovers;
mod personal;
mod sites;

use crate::access;
use crate::analytics;
use crate::bulk;
use crate::disk::{self, Category, Progress};
use crate::history;
use crate::icons::{self, Logo, Source};
use crate::tree::{self, Index};

/// Smaller finds are not worth a chip.
const MIN_BYTES: u64 = 50_000_000;
const MIN_DEV_BYTES: u64 = 5_000_000;
/// A worktree touched more recently than this may be in use by an agent.
const RECENT: Duration = Duration::from_secs(2 * 24 * 3600);

pub struct Item {
    pub name: String,
    /// Shown on hover: what it is, or what is kept.
    pub detail: String,
    pub tone: Tone,
    pub icon: Option<Arc<Image>>,
    pub category: Category,
    pub pick: Pick,
    left: AtomicU64,
    how: How,
    /// The app whose cache this is, which must be closed for it to clear.
    app: Option<&'static OpenApp>,
}

/// How safe an item is to clear, which decides where it shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    /// A tool's own download or build cache, fetched or rebuilt without
    /// asking. Cleared together from the developer caches row.
    Dev,
    /// In the treemap, selected when first shown.
    On,
    /// In the treemap, unselected: may hold your own work, or needs you to
    /// reinstall something by hand.
    Off,
}

enum How {
    /// Empty these folders, keeping the folders. Skips the listed children.
    Contents(Vec<(PathBuf, u64)>, Vec<PathBuf>),
    /// Files in these folders not changed for this long, and what they come
    /// to. Skips the listed children.
    Old(Vec<(PathBuf, Duration, u64)>, Vec<PathBuf>),
    /// Delete these folders or files outright.
    Paths(Vec<(PathBuf, u64)>),
    /// Per app data folder, caches to delete unless the app is running.
    Unlocked(Vec<(PathBuf, Vec<(PathBuf, u64)>)>),
    /// Git worktrees, removed with `git worktree remove`.
    Worktrees(Vec<(PathBuf, u64)>),
    /// Simulator device folders, deleted with `simctl`.
    Simulators(Vec<(PathBuf, u64)>),
    /// Android virtual devices: the .avd folder and its .ini.
    Emulators(Vec<(PathBuf, u64)>),
    /// A command for the program at this path (Docker, Homebrew) that frees
    /// about this many bytes.
    Run(PathBuf, &'static [&'static str], u64),
    /// A package manager's download cache outside home, emptied by the
    /// package manager itself through `pkexec`, which asks for the password.
    /// What is freed is measured again afterwards.
    System(&'static [&'static str], Vec<PathBuf>),
    /// A tool that clears its own data, like `uv cache prune`: the program,
    /// its arguments, and the folders measured before and after to see what
    /// it freed.
    Tool(PathBuf, Vec<OsString>, Vec<PathBuf>),
    /// Lines that each go their own way, picked one by one.
    Each(Vec<Step>),
    /// Windows: empties the Recycle Bin on every drive, freeing about this
    /// many bytes. It lives outside home, so the guard can't reach it.
    #[cfg(windows)]
    RecycleBin(u64),
    /// Sample data for `--demo`.
    Demo,
}

/// One line of [`How::Each`], like a site or a toolchain.
struct Step {
    /// The line's name. Unique within the item.
    what: String,
    paths: Vec<PathBuf>,
    bytes: u64,
    act: Act,
    /// What happens to it, for the confirmation.
    how: String,
}

/// What clearing a [`Step`] does with its paths.
enum Act {
    /// Deletes them like any other path.
    Delete,
    /// Moves them to the Trash, so they can be put back. Nothing is freed
    /// until the Trash is emptied.
    Trash,
    /// Runs this program with its arguments, which clears them itself. What
    /// the paths shrink by is what was freed.
    Run(Vec<OsString>),
}

impl Item {
    pub fn left(&self) -> u64 {
        self.left.load(Relaxed)
    }

    /// Exactly what clearing this item touches, for the confirmation,
    /// largest first. A long tail of small lines shares one.
    pub fn targets(&self) -> Vec<Target> {
        let mut targets = self.how_targets();
        if let Some(app) = self.app {
            for t in &mut targets {
                t.how = format!("{}, unless {} is open", t.how, app.name);
            }
        }
        targets.sort_by_key(|t| std::cmp::Reverse(t.bytes));
        if targets.len() <= 8 {
            return targets;
        }
        let Some(small) = targets.iter().position(|t| t.bytes < SMALL) else {
            return targets;
        };
        let rest = targets.split_off(small);
        let first = &rest[0];
        // A plain name, like a site's, has no folder to share.
        let parent = Path::new(&first.what)
            .parent()
            .filter(|p| !p.as_os_str().is_empty());
        let shared = parent.filter(|p| rest.iter().all(|t| Path::new(&t.what).starts_with(p)));
        targets.push(Target {
            what: match shared {
                Some(parent) => format!("{} more in {}", rest.len(), parent.display()),
                None => format!("{} more", rest.len()),
            },
            how: if rest.iter().all(|t| t.how == first.how) {
                format!("Each under 10 MB. {}", first.how)
            } else {
                "Each under 10 MB".into()
            },
            bytes: rest.iter().map(|t| t.bytes).sum(),
            paths: rest.into_iter().flat_map(|t| t.paths).collect(),
        });
        targets
    }

    fn how_targets(&self) -> Vec<Target> {
        let one = |what: String, how: String, bytes: u64, paths: Vec<PathBuf>| Target {
            what,
            how,
            bytes,
            paths,
        };
        let each = |list: &[(PathBuf, u64)], how: &str| {
            list.iter()
                .map(|(p, b)| one(p.display().to_string(), how.into(), *b, vec![p.clone()]))
                .collect()
        };
        match &self.how {
            How::Contents(dirs, skip) => dirs
                .iter()
                .filter(|(d, _)| d.is_dir())
                .map(|(d, b)| {
                    let kept = skip.iter().filter(|s| s.starts_with(d)).count();
                    let how = match kept {
                        0 => "Everything inside".into(),
                        1 => "Everything inside but 1 that must stay".into(),
                        n => format!("Everything inside but {n} that must stay"),
                    };
                    one(d.display().to_string(), how, *b, vec![d.clone()])
                })
                .collect(),
            How::Old(dirs, _) => dirs
                .iter()
                .filter(|(d, _, _)| d.is_dir())
                .map(|(d, age, b)| {
                    let how = format!("Files unused for {} days", age.as_secs() / 86_400);
                    one(d.display().to_string(), how, *b, vec![d.clone()])
                })
                .collect(),
            How::Paths(list) => each(list, "Deleted"),
            How::Unlocked(apps) => apps
                .iter()
                .map(|(dir, leaves)| {
                    let names: Vec<String> = leaves
                        .iter()
                        .filter_map(|(p, _)| p.strip_prefix(dir).ok())
                        .map(|p| p.display().to_string())
                        .collect();
                    one(
                        dir.display().to_string(),
                        format!("{}, unless the app is open", names.join(", ")),
                        leaves.iter().map(|(_, b)| b).sum(),
                        leaves.iter().map(|(p, _)| p.clone()).collect(),
                    )
                })
                .collect(),
            How::Worktrees(list) => each(list, "Removed with git worktree remove"),
            How::Simulators(list) => each(list, "Deleted with simctl unless running"),
            How::Emulators(list) => each(list, "Deleted with its .ini unless running"),
            How::Run(program, args, bytes) => vec![one(
                format!(
                    "{} {}",
                    program.file_name().unwrap_or_default().to_string_lossy(),
                    args.join(" ")
                ),
                format!("Runs {}", program.display()),
                *bytes,
                Vec::new(),
            )],
            How::System(command, dirs) => vec![one(
                format!("pkexec {}", command.join(" ")),
                format!(
                    "Empties {}, asks for your password",
                    dirs.iter()
                        .map(|d| d.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
                self.left(),
                Vec::new(),
            )],
            How::Tool(program, args, _) => vec![one(
                command_line(program, args),
                format!("Runs {}", program.display()),
                self.left(),
                Vec::new(),
            )],
            How::Each(steps) => steps
                .iter()
                .map(|s| one(s.what.clone(), s.how.clone(), s.bytes, s.paths.clone()))
                .collect(),
            #[cfg(windows)]
            How::RecycleBin(bytes) => vec![one(
                "Recycle Bin".into(),
                "Emptied on every drive".into(),
                *bytes,
                Vec::new(),
            )],
            How::Demo => vec![one(
                format!("~/demo/{}", self.name),
                "Sample data, nothing is deleted".into(),
                self.left(),
                Vec::new(),
            )],
        }
    }
}

/// A command as you'd type it, like `uv cache prune`.
fn command_line(program: &Path, args: &[OsString]) -> String {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let args: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    format!("{name} {}", args.join(" "))
}

/// Folders smaller than this share a line in the confirmation.
const SMALL: u64 = 10_000_000;

/// One line of the confirmation: a path or command, and what happens to it.
pub struct Target {
    pub what: String,
    pub how: String,
    /// What it frees, as of the scan.
    pub bytes: u64,
    /// What clearing leaves alone when this line is unticked. Empty for a
    /// command, which runs whole or not at all.
    pub paths: Vec<PathBuf>,
}

struct Spec {
    name: &'static str,
    detail: &'static str,
    /// Relative to home.
    paths: &'static [&'static str],
    hue: f32,
    icon: Source,
    pick: Pick,
}

const fn spec(
    name: &'static str,
    detail: &'static str,
    paths: &'static [&'static str],
    hue: f32,
    icon: Source,
    pick: Pick,
) -> Spec {
    Spec {
        name,
        detail,
        paths,
        hue,
        icon,
        pick,
    }
}

/// What must stay inside a spec's folder, by the start of its name: what
/// `pnpm dlx` runs from, and the completions open shells load.
const KEEP_INSIDE: &[(&str, &str)] = &[
    ("Library/Caches/pnpm", "dlx"),
    (".cache/pnpm", "dlx"),
    ("AppData/Local/pnpm-cache", "dlx"),
    (".oh-my-zsh/cache", "completions"),
];

/// The entries of the spec folder `path` (relative to home) that must stay.
fn kept_inside(home: &Path, path: &str) -> Vec<PathBuf> {
    KEEP_INSIDE
        .iter()
        .filter(|(dir, _)| *dir == path)
        .flat_map(|&(dir, start)| {
            fs::read_dir(home.join(dir))
                .into_iter()
                .flatten()
                .flatten()
                .filter(move |e| e.file_name().to_string_lossy().starts_with(start))
                .map(|e| e.path())
        })
        .collect()
}

const XCODE: Source = Source::App("com.apple.dt.Xcode", None);
const SIMULATOR: Source = Source::App("com.apple.iphonesimulator", Some(Logo::Apple));
const AGAIN: &str = "Downloaded again when needed.";
const REBUILT: &str = "Rebuilt on the next build.";

/// Folders whose contents can go, in no particular order.
const CACHES: &[Spec] = &[
    spec(
        "Xcode build data",
        REBUILT,
        &[
            "Library/Developer/Xcode/DerivedData",
            "Library/Developer/Xcode/Products",
            "Library/Developer/Xcode/UserData/IB Support",
        ],
        215.0,
        XCODE,
        Pick::Dev,
    ),
    spec(
        "Xcode caches",
        AGAIN,
        &["Library/Caches/com.apple.dt.Xcode"],
        215.0,
        XCODE,
        Pick::Dev,
    ),
    spec(
        "Simulator caches",
        REBUILT,
        &["Library/Developer/CoreSimulator/Caches"],
        220.0,
        SIMULATOR,
        Pick::Dev,
    ),
    spec(
        "Device support",
        "Debug symbols for connected iPhones. Copied again on the next connect.",
        &[
            "Library/Developer/Xcode/iOS DeviceSupport",
            "Library/Developer/Xcode/watchOS DeviceSupport",
            "Library/Developer/Xcode/tvOS DeviceSupport",
            "Library/Developer/Xcode/visionOS DeviceSupport",
        ],
        210.0,
        XCODE,
        Pick::Off,
    ),
    spec(
        "Xcode archives",
        "Builds you archived for release.",
        &["Library/Developer/Xcode/Archives"],
        205.0,
        XCODE,
        Pick::Off,
    ),
    spec(
        "Gradle",
        AGAIN,
        &[".gradle/caches", ".gradle/wrapper/dists"],
        195.0,
        Source::Logo(Logo::Gradle),
        Pick::Dev,
    ),
    spec(
        "pnpm store",
        AGAIN,
        &[
            "Library/pnpm/store",
            ".local/share/pnpm/store",
            "Library/Caches/pnpm",
            ".cache/pnpm",
            "AppData/Local/pnpm/store",
            "AppData/Local/pnpm-cache",
        ],
        45.0,
        Source::Logo(Logo::Pnpm),
        Pick::Dev,
    ),
    spec(
        "bun cache",
        AGAIN,
        &[".bun/install/cache", "Library/Caches/bun"],
        70.0,
        Source::Logo(Logo::Bun),
        Pick::Dev,
    ),
    spec(
        "npm cache",
        AGAIN,
        // Not ~/.npm/_npx: running npx commands load their packages from it.
        &[
            ".npm/_cacache",
            ".npm/_logs",
            ".npm/_prebuilds",
            "AppData/Local/npm-cache/_cacache",
            "AppData/Local/npm-cache/_logs",
            "AppData/Local/npm-cache/_prebuilds",
        ],
        25.0,
        Source::Logo(Logo::Npm),
        Pick::Dev,
    ),
    spec(
        "Yarn cache",
        AGAIN,
        &[
            "Library/Caches/Yarn",
            ".cache/yarn",
            "AppData/Local/Yarn/Cache",
        ],
        200.0,
        Source::Logo(Logo::Yarn),
        Pick::Dev,
    ),
    spec(
        "Go modules",
        AGAIN,
        &[
            "go/pkg/mod",
            "Library/Caches/go-build",
            ".cache/go-build",
            "Library/Caches/golangci-lint",
            ".cache/golangci-lint",
            "AppData/Local/go-build",
            "AppData/Local/golangci-lint",
        ],
        190.0,
        Source::Logo(Logo::Go),
        Pick::Dev,
    ),
    spec(
        "Cargo downloads",
        AGAIN,
        &[
            ".cargo/registry/cache",
            ".cargo/registry/src",
            ".cargo/git/checkouts",
            ".rustup/downloads",
            ".rustup/tmp",
        ],
        40.0,
        Source::Logo(Logo::Rust),
        Pick::Dev,
    ),
    spec(
        "pip cache",
        AGAIN,
        &[
            "Library/Caches/pip",
            ".cache/pip",
            "AppData/Local/pip/cache",
        ],
        55.0,
        Source::Logo(Logo::Python),
        Pick::Dev,
    ),
    spec(
        "Homebrew downloads",
        AGAIN,
        // The rest holds the lists Homebrew's shell completion reads.
        &[
            "Library/Caches/Homebrew/downloads",
            "Library/Caches/Homebrew/Cask",
            ".cache/Homebrew/downloads",
            ".cache/Homebrew/Cask",
        ],
        50.0,
        Source::Logo(Logo::HomeBrew),
        Pick::Dev,
    ),
    spec(
        "CocoaPods",
        AGAIN,
        &["Library/Caches/CocoaPods"],
        15.0,
        Source::Logo(Logo::CocoaPods),
        Pick::Dev,
    ),
    spec(
        "Playwright browsers",
        "Reinstalled with playwright install.",
        &[
            "Library/Caches/ms-playwright",
            ".cache/ms-playwright",
            "AppData/Local/ms-playwright",
        ],
        140.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "Chrome cache",
        AGAIN,
        &[
            "Library/Caches/Google/Chrome",
            ".cache/google-chrome",
            ".cache/chromium",
        ],
        220.0,
        Source::App("com.google.Chrome", None),
        Pick::On,
    ),
    spec(
        "Arc cache",
        AGAIN,
        &["Library/Caches/company.thebrowser.Browser"],
        330.0,
        Source::App("company.thebrowser.Browser", None),
        Pick::On,
    ),
    spec(
        "Brave cache",
        AGAIN,
        &["Library/Caches/BraveSoftware", ".cache/BraveSoftware"],
        20.0,
        Source::App("com.brave.Browser", None),
        Pick::On,
    ),
    spec(
        "Firefox cache",
        AGAIN,
        // Windows keeps only caches in the local profiles; your data roams.
        &[
            "Library/Caches/Firefox",
            ".cache/mozilla",
            "AppData/Local/Mozilla/Firefox/Profiles",
        ],
        30.0,
        Source::App("org.mozilla.firefox", None),
        Pick::On,
    ),
    spec(
        "Safari cache",
        AGAIN,
        &["Library/Caches/com.apple.Safari"],
        205.0,
        Source::App("com.apple.Safari", None),
        Pick::On,
    ),
    spec(
        "Maven",
        "Downloaded again when needed. Holds what you installed locally too.",
        &[".m2/repository"],
        10.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "Deno cache",
        "Also holds what sites saved with Deno. Downloaded again when needed.",
        &["Library/Caches/deno", ".cache/deno", "AppData/Local/deno"],
        170.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "Composer cache",
        AGAIN,
        &[
            "Library/Caches/composer",
            ".cache/composer",
            ".composer/cache",
            "AppData/Local/Composer",
        ],
        240.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Dart and Flutter packages",
        AGAIN,
        &[
            ".pub-cache/hosted",
            ".pub-cache/git",
            "AppData/Local/Pub/Cache/hosted",
            "AppData/Local/Pub/Cache/git",
        ],
        200.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "Bazel cache",
        REBUILT,
        &[".cache/bazel"],
        120.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Compiler caches",
        "ccache and sccache. Rebuilt on the next build.",
        &[
            ".ccache",
            ".cache/ccache",
            "Library/Caches/ccache",
            ".cache/sccache",
            "Library/Caches/Mozilla.sccache",
            "AppData/Local/Mozilla/sccache",
        ],
        30.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "node-gyp headers",
        AGAIN,
        &[
            ".cache/node-gyp",
            "Library/Caches/node-gyp",
            ".node-gyp",
            "AppData/Local/node-gyp/Cache",
        ],
        95.0,
        Source::Logo(Logo::Node),
        Pick::Dev,
    ),
    spec(
        "Test browsers",
        "Cypress and Puppeteer. Tests fail until you install them again.",
        &[
            ".cache/Cypress",
            "Library/Caches/Cypress",
            ".cache/puppeteer",
            "AppData/Local/Cypress/Cache",
        ],
        150.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "Electron downloads",
        AGAIN,
        &[
            ".cache/electron",
            "Library/Caches/electron",
            ".cache/electron-builder",
            "Library/Caches/electron-builder",
            "AppData/Local/electron/Cache",
            "AppData/Local/electron-builder/Cache",
        ],
        200.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "pre-commit hooks",
        AGAIN,
        &[".cache/pre-commit"],
        60.0,
        Source::Logo(Logo::Python),
        Pick::Dev,
    ),
    spec(
        "JetBrains caches",
        "Indexes and caches. Rebuilt when you open a project.",
        &[".cache/JetBrains", "Library/Caches/JetBrains"],
        320.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "VS Code caches",
        AGAIN,
        &[
            "Library/Application Support/Code/CachedData",
            "Library/Application Support/Code/CachedExtensionVSIXs",
            ".config/Code/CachedData",
            ".config/Code/CachedExtensionVSIXs",
            "AppData/Roaming/Code/CachedData",
            "AppData/Roaming/Code/CachedExtensionVSIXs",
        ],
        210.0,
        Source::App("com.microsoft.VSCode", None),
        Pick::Dev,
    ),
    spec(
        "Zed downloads",
        "Language servers and Node.js Zed installed. Downloaded again when needed.",
        &[
            ".local/share/zed/languages",
            ".local/share/zed/node",
            ".local/share/zed/copilot",
            "Library/Application Support/Zed/languages",
            "Library/Application Support/Zed/node",
            "Library/Application Support/Zed/copilot",
            "AppData/Local/Zed/languages",
            "AppData/Local/Zed/node",
            "AppData/Local/Zed/copilot",
        ],
        230.0,
        Source::App("dev.zed.Zed", None),
        Pick::Dev,
    ),
    spec(
        "Neovim plugins",
        "Plugins and tools lazy.nvim and Mason installed. Installed again when Neovim starts.",
        &[".local/share/nvim/lazy", ".local/share/nvim/mason"],
        120.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "AUR builds",
        "Packages yay and paru built. Built again on the next update.",
        &[".cache/yay", ".cache/paru"],
        200.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Poetry cache",
        AGAIN,
        &[
            "Library/Caches/pypoetry/cache",
            "Library/Caches/pypoetry/artifacts",
            ".cache/pypoetry/cache",
            ".cache/pypoetry/artifacts",
            "AppData/Local/pypoetry/Cache/cache",
            "AppData/Local/pypoetry/Cache/artifacts",
        ],
        230.0,
        Source::Logo(Logo::Python),
        Pick::Dev,
    ),
    spec(
        "TypeScript types",
        "Types your editor downloaded. Downloaded again when needed.",
        &[
            "Library/Caches/typescript",
            ".cache/typescript",
            "AppData/Local/Microsoft/TypeScript",
        ],
        210.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Zig cache",
        REBUILT,
        &["Library/Caches/zig", ".cache/zig"],
        35.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Turborepo cache",
        REBUILT,
        &["Library/Caches/turbo", ".cache/turbo"],
        330.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "NuGet packages",
        AGAIN,
        &[".nuget/packages", "AppData/Local/NuGet/v3-cache"],
        265.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "Haskell packages",
        "Cabal and Stack downloads. Downloaded again when needed.",
        &[".cabal/packages", ".stack/pantry"],
        280.0,
        Source::File,
        Pick::Off,
    ),
    spec(
        "Ruby gem cache",
        AGAIN,
        &[".bundle/cache", ".gem/cache", ".gem/specs"],
        355.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Scala and Coursier",
        AGAIN,
        &[
            "Library/Caches/Coursier",
            ".cache/coursier",
            "AppData/Local/Coursier/cache",
        ],
        5.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Terraform plugins",
        AGAIN,
        &[".terraform.d/plugin-cache"],
        260.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Swift packages",
        "Swift Package Manager and Carthage. Downloaded again when needed.",
        &[
            "Library/Caches/org.swift.swiftpm",
            "Library/Caches/org.carthage.CarthageKit",
        ],
        20.0,
        Source::Logo(Logo::Apple),
        Pick::Dev,
    ),
    spec(
        "Xcode previews",
        REBUILT,
        &["Library/Developer/Xcode/UserData/Previews"],
        215.0,
        XCODE,
        Pick::Dev,
    ),
    spec(
        "Android build cache",
        REBUILT,
        &[".android/cache", ".android/build-cache"],
        145.0,
        Source::Logo(Logo::Android),
        Pick::Dev,
    ),
    spec(
        "Kotlin Native",
        AGAIN,
        &[".konan/cache", ".konan/dependencies"],
        285.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "vcpkg cache",
        REBUILT,
        &[
            ".cache/vcpkg/archives",
            "Library/Caches/vcpkg",
            "AppData/Local/vcpkg/archives",
        ],
        200.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Lint and bundler caches",
        "ESLint, Prettier, mypy, Ruff, Vite, webpack, Prisma and Terraform. Rebuilt when needed.",
        &[
            ".cache/eslint",
            ".cache/prettier",
            ".cache/mypy",
            ".cache/ruff",
            ".cache/vite",
            ".cache/webpack",
            ".cache/prisma",
            ".cache/terraform",
        ],
        280.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Corepack downloads",
        AGAIN,
        &[
            ".cache/node/corepack",
            "Library/Caches/node/corepack",
            "AppData/Local/node/corepack",
        ],
        100.0,
        Source::Logo(Logo::Node),
        Pick::Dev,
    ),
    spec(
        "Version manager downloads",
        "pyenv, rbenv, opam and Hex downloads. Downloaded again when needed.",
        &[
            ".pyenv/cache",
            ".rbenv/cache",
            ".opam/download-cache",
            ".hex/cache",
        ],
        60.0,
        Source::File,
        Pick::Dev,
    ),
    // Not ~/.aws/cli/cache or the rest of ~/.kube/cache: they hold sign-ins
    // and tokens, and clearing them signs you out.
    spec(
        "CLI caches",
        "Kubernetes, Docker Buildx and Oh My Zsh. Rebuilt when needed.",
        &[
            ".kube/cache/discovery",
            ".kube/cache/http",
            ".docker/buildx/cache",
            ".oh-my-zsh/cache",
        ],
        205.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Expo caches",
        AGAIN,
        &[
            ".expo/expo-go",
            ".expo/android-apk-cache",
            ".expo/ios-simulator-app-cache",
            ".expo/native-modules-cache",
            ".expo/schema-cache",
            ".expo/template-cache",
            ".expo/versions-cache",
        ],
        240.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "PyTorch models",
        "Models you downloaded.",
        &[".cache/torch"],
        15.0,
        Source::Logo(Logo::Python),
        Pick::Off,
    ),
    spec(
        "Hugging Face models",
        "Models you downloaded.",
        &[".cache/huggingface/hub"],
        50.0,
        Source::Logo(Logo::HuggingFace),
        Pick::Off,
    ),
    spec(
        "Ollama models",
        "Models you downloaded.",
        &[".ollama/models"],
        0.0,
        Source::App("com.electron.ollama", Some(Logo::Ollama)),
        Pick::Off,
    ),
    spec(
        "LM Studio models",
        "Models you downloaded.",
        &[".lmstudio/models"],
        260.0,
        Source::App("ai.elementlabs.lmstudio", None),
        Pick::Off,
    ),
    spec(
        "Trash",
        "Things you already deleted.",
        &[
            ".Trash",
            ".local/share/Trash/files",
            ".local/share/Trash/info",
        ],
        0.0,
        Source::File,
        Pick::On,
    ),
];

/// An app whose cache breaks if cleared while it runs, and how to spot it
/// in a process's command line. Modules with their own items list theirs
/// in an `OPEN_APPS` of their own, chained in [`open_app`].
struct OpenApp {
    name: &'static str,
    /// The items it owns.
    items: &'static [&'static str],
    processes: &'static [&'static str],
}

/// The app that must be closed for the item named `item` to clear.
fn open_app(item: &str) -> Option<&'static OpenApp> {
    [
        OPEN_APPS,
        dev::OPEN_APPS,
        personal::OPEN_APPS,
        sites::OPEN_APPS,
    ]
    .into_iter()
    .flatten()
    .find(|a| a.items.contains(&item))
}

const OPEN_APPS: &[OpenApp] = &[
    OpenApp {
        name: "Steam",
        items: &["Steam caches"],
        processes: &[
            "Steam.app/",
            "ubuntu12_32/steam",
            "steamwebhelper",
            "steam.exe",
        ],
    },
    OpenApp {
        name: "Messages",
        items: &["Messages previews"],
        processes: &["Messages.app/"],
    },
    OpenApp {
        name: "Chrome",
        items: &["Chrome cache", "Chrome AI models"],
        processes: &[
            "Google Chrome.app/",
            "/opt/google/chrome/",
            "/chromium",
            "chrome.exe",
        ],
    },
    OpenApp {
        name: "Arc",
        items: &["Arc cache"],
        processes: &["Arc.app/"],
    },
    OpenApp {
        name: "Brave",
        items: &["Brave cache"],
        processes: &["Brave Browser.app/", "/brave", "brave.exe"],
    },
    OpenApp {
        name: "Firefox",
        items: &["Firefox cache"],
        processes: &["Firefox.app/", "/firefox", "firefox.exe"],
    },
    OpenApp {
        name: "Safari",
        items: &["Safari cache"],
        processes: &["Safari.app/"],
    },
    OpenApp {
        name: "Xcode",
        items: &["Xcode build data", "Xcode caches", "Xcode previews"],
        processes: &["Xcode.app/Contents/MacOS/Xcode"],
    },
    OpenApp {
        name: "Simulator",
        items: &["Simulator caches"],
        processes: &["Simulator.app/"],
    },
    OpenApp {
        name: "Zed",
        items: &["Zed downloads"],
        processes: &["Zed.app/", "zed-editor", "zed.exe"],
    },
    OpenApp {
        name: "Neovim",
        items: &["Neovim plugins"],
        processes: &["nvim", "nvim.exe"],
    },
    OpenApp {
        name: "VS Code",
        items: &["VS Code caches"],
        processes: &[
            "Visual Studio Code.app/",
            "/usr/share/code/",
            "/opt/visual-studio-code/",
            "code.exe",
        ],
    },
];

impl OpenApp {
    #[cfg(unix)]
    fn open(&self) -> bool {
        self.processes
            .iter()
            .filter(|p| !p.ends_with(".exe"))
            .any(|p| {
                command("/usr/bin/pgrep")
                    .args(["-f", p])
                    .output()
                    .is_ok_and(|o| o.status.success())
            })
    }

    /// Windows: by the program's file name, like chrome.exe.
    #[cfg(windows)]
    fn open(&self) -> bool {
        let running = crate::win::running_programs();
        self.processes
            .iter()
            .any(|p| running.iter().any(|r| r.eq_ignore_ascii_case(p)))
    }
}

/// Caches that break something when deleted: licenses, text recognition,
/// audio, HomeKit, System Settings, search, fonts, iCloud sync, or an endless
/// rewrite loop. Some aren't caches at all: Spotify's offline songs, models
/// llama.cpp and Buzz downloaded, Raycast's clipboard history, live build
/// state, browser profiles. App caches leaves them alone, and this app's own
/// data.
fn protected_cache(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "beautifuldisk",
        "com.spotify.client",
        "llama.cpp",
        "Buzz",
        "mbx",
        "kitty",
        "Codex",
        "com.raycast.macos",
        "MullvadBrowser",
        "camoufox",
        "BrowserOS",
        "com.ardia.browser",
        "app.cotypist.Cotypist",
        "com.displaylink.DisplayLinkUserAgent",
        "SilverFast",
        "org.R-project.R",
        "com.apple.containermanagerd",
        "com.apple.homed",
        "com.apple.HomeKit",
        "com.apple.ap.adprivacyd",
        "com.apple.siriactionsd.ShortcutsSandboxCache",
        "com.apple.systempreferences",
        "com.apple.Settings",
        "com.apple.controlcenter",
        "com.apple.finder",
        "com.apple.dock",
        "FamilyCircle",
        "GIPPseudonymousID",
        "CCTClearcutLogger",
    ];
    let lower = name.to_lowercase();
    NAMES.contains(&name)
        || name.starts_with("CloudKit")
        || name.starts_with("com.apple.FontRegistry")
        || lower.starts_with("com.apple.spotlight")
        || name.starts_with("com.raycast-x.")
        || name.starts_with("com.apple.WorkflowKit.BackgroundShortcutRunner")
        || name.starts_with("com.apple.audio")
        || lower.contains("coreaudio")
        || lower.contains("adobe")
        || name.contains(E5RT)
}

/// Compiled models apps load at run time. Deleting one under a running app
/// breaks text recognition until it restarts, so it is kept wherever it is.
const E5RT: &str = "com.apple.e5rt.e5bundlecache";

/// Where coding agents keep their worktrees.
const AGENTS: &[(&str, &str, Source)] = &[
    (
        "T3 Code",
        ".t3/worktrees",
        Source::App("com.t3tools.t3code", Some(Logo::Git)),
    ),
    (
        "Codex",
        ".codex/worktrees",
        Source::App("com.openai.codex", Some(Logo::OpenAi)),
    ),
    (
        "Cursor",
        ".cursor/worktrees",
        Source::App("com.todesktop.230313mzl4w4u92", Some(Logo::Git)),
    ),
    (
        "Conductor",
        "conductor/workspaces",
        Source::App("com.conductor.app", Some(Logo::Git)),
    ),
    ("Capy", ".capy/worktrees", Source::Logo(Logo::Git)),
    ("Verdent", ".verdent/worktrees", Source::Logo(Logo::Git)),
];

/// Where people keep projects: searched for node_modules, build output,
/// Claude Code worktrees and stray backups. One spelling each: macOS ignores
/// case, so "code" and "Code" would be the same folder searched twice.
pub(crate) const PROJECTS: &[&str] = &[
    "Developer",
    "Projects",
    "Documents",
    "Desktop",
    "Downloads",
    "code",
    "src",
    "dev",
    "www",
    "GitHub",
    "Repos",
    "Workspace",
    "Development",
    // Visual Studio's default, source/repos.
    "source",
];

/// Folders the tree must cover for detection, beyond the category roots.
pub const EXTRA_ROOTS: &[&str] = &[
    ".t3",
    ".codex",
    ".claude",
    ".cursor",
    "conductor",
    ".capy",
    ".verdent",
    ".android",
    "go",
    ".cache",
    ".ollama",
    ".lmstudio",
    ".yarn",
    ".local/share/pnpm",
    ".pub-cache",
    ".composer",
    ".ccache",
    ".config/Code",
    ".local/share/zed",
    "Library/Application Support/Zed",
    ".local/share/nvim",
    "Library/Application Support/Code",
    ".nuget",
    ".cabal",
    ".stack",
    ".bundle",
    ".gem",
    ".terraform.d",
    ".konan",
    ".node-gyp",
    ".pyenv",
    ".rbenv",
    ".opam",
    ".hex",
    ".aws",
    ".kube",
    ".docker",
    ".oh-my-zsh",
    ".expo",
];

/// The category the scan counted `path` under: its deepest root's.
fn category_of(roots: &[(PathBuf, Category)], path: &Path) -> Category {
    roots
        .iter()
        .filter(|(root, _)| path.starts_with(root))
        .max_by_key(|(root, _)| root.components().count())
        .map_or(Category::System, |(_, category)| *category)
}

/// Where the program `name` is installed: on PATH, or where installers
/// usually put it, since an app opened from the Dock has a short PATH.
#[cfg(unix)]
fn program(home: &Path, name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain([".local/bin", ".cargo/bin"].map(|dir| home.join(dir)))
        .chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from))
        .map(|dir| dir.join(name))
        .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

/// Windows: `name.exe` on PATH or in the user's tool folders.
#[cfg(windows)]
fn program(home: &Path, name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain([".local/bin", ".cargo/bin"].map(|dir| home.join(dir)))
        .map(|dir| dir.join(format!("{name}.exe")))
        .find(|p| p.is_file())
}

/// A command that runs without a console window. Windows opens one for
/// every console program a windowed app starts, flashing on screen.
pub(crate) fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

struct Found {
    name: String,
    detail: String,
    hue: f32,
    icon: Source,
    /// Gives `Source::File` something to show.
    icon_file: Option<PathBuf>,
    category: Category,
    pick: Pick,
    bytes: u64,
    how: How,
}

/// Everything worth offering, largest first.
pub fn detect(index: &Index, home: &Path) -> Vec<Item> {
    let mut found = Vec::new();
    let mut claimed = Vec::new();
    let roots = disk::roots(home);

    for spec in CACHES {
        let paths: Vec<PathBuf> = spec.paths.iter().map(|p| home.join(p)).collect();
        let keep: Vec<PathBuf> = spec
            .paths
            .iter()
            .flat_map(|p| kept_inside(home, p))
            .collect();
        let sized: Vec<(PathBuf, u64)> = paths
            .iter()
            .map(|p| {
                let kept: u64 = keep
                    .iter()
                    .filter(|k| k.starts_with(p))
                    .map(|k| dir_size(k))
                    .sum();
                (p.clone(), index.size(p).saturating_sub(kept))
            })
            .collect();
        let bytes = sized.iter().map(|(_, b)| b).sum();
        // Specs list paths for both systems; categorize by the one in use.
        let main = paths
            .iter()
            .find(|p| index.size(p) > 0)
            .unwrap_or(&paths[0]);
        let category = category_of(&roots, main);
        let icon_file = Some(main.clone());
        claimed.extend(paths.iter().cloned());
        found.push(Found {
            name: spec.name.into(),
            detail: spec.detail.into(),
            hue: spec.hue,
            icon: spec.icon,
            icon_file,
            category,
            pick: spec.pick,
            bytes,
            how: How::Contents(sized, keep),
        });
    }

    // uv locks its cache while it works and says never to change it by hand,
    // so uv clears it, keeping what projects still use. Without uv nothing
    // can be using it.
    let uv_cache = home.join(if cfg!(windows) {
        "AppData/Local/uv/cache"
    } else {
        ".cache/uv"
    });
    claimed.push(uv_cache.clone());
    let bytes = index.size(&uv_cache);
    found.push(Found {
        name: "uv cache".into(),
        detail: "uv removes what no project uses any more.".into(),
        hue: 300.0,
        icon: Source::Logo(Logo::Uv),
        icon_file: None,
        category: category_of(&roots, &uv_cache),
        pick: Pick::Dev,
        bytes,
        how: match program(home, "uv") {
            Some(uv) => How::Tool(uv, vec!["cache".into(), "prune".into()], vec![uv_cache]),
            None => How::Contents(vec![(uv_cache, bytes)], Vec::new()),
        },
    });

    // Everything else in the user cache folder, minus what the specs above
    // cover. Windows has no such folder: apps mix caches with their data.
    let caches = home.join(if cfg!(target_os = "macos") {
        "Library/Caches"
    } else {
        ".cache"
    });
    let subdirs = if cfg!(windows) {
        Vec::new()
    } else {
        index.subdirs(&caches)
    };
    // One folder each, so any can be left out when clearing.
    let rest: Vec<_> = subdirs
        .into_iter()
        .filter(|(child, _)| {
            !claimed.iter().any(|c| c.starts_with(child))
                && !child
                    .file_name()
                    .is_some_and(|n| protected_cache(&n.to_string_lossy()))
        })
        .collect();
    found.push(Found {
        name: "App caches".into(),
        detail: "Apps rebuild these when they need them.".into(),
        hue: 30.0,
        icon: Source::File,
        icon_file: Some(caches.clone()),
        category: Category::Caches,
        pick: Pick::On,
        bytes: rest.iter().map(|(_, b)| b).sum(),
        how: How::Contents(rest, Vec::new()),
    });

    #[cfg(windows)]
    found.push(recycle_bin(index, &roots));

    // Logs and window state, only once nothing has touched them in a while.
    // Codex keeps its own history in its logs.
    let keep_logs = vec![home.join("Library/Logs/com.openai.codex")];
    let logs: Vec<_> = app_logs(home)
        .into_iter()
        .map(|(dir, age)| {
            let bytes = old_size(&dir, age, &keep_logs);
            (dir, age, bytes)
        })
        .filter(|(_, _, b)| *b > 0)
        .collect();
    found.push(Found {
        name: "Old logs".into(),
        detail: "Logs older than a week, crash reports older than a month.".into(),
        hue: 0.0,
        icon: Source::File,
        icon_file: logs.first().map(|(d, _, _)| d.clone()),
        category: Category::System,
        pick: Pick::On,
        bytes: logs.iter().map(|(_, _, b)| b).sum(),
        how: How::Old(logs, keep_logs),
    });
    let windows = home.join("Library/Saved Application State");
    let bytes = old_size(&windows, 30 * DAY, &[]);
    found.push(Found {
        name: "Old window state".into(),
        detail: "Windows apps saved to reopen, untouched for a month.".into(),
        hue: 0.0,
        icon: Source::File,
        icon_file: Some(windows.clone()),
        category: Category::System,
        pick: Pick::On,
        bytes,
        how: How::Old(vec![(windows, 30 * DAY, bytes)], Vec::new()),
    });

    found.extend(temp_caches());

    let projects: Vec<PathBuf> = PROJECTS.iter().map(|p| home.join(p)).collect();

    let mut worktrees = Vec::new();
    for (tool, dir, icon) in AGENTS {
        worktrees.push((
            tool.to_string(),
            *icon,
            find_worktrees(index, &home.join(dir)),
        ));
    }
    let claude: Vec<_> = index
        .search(&projects, |name, parent, _| {
            name == b"worktrees" && parent == b".claude"
        })
        .into_iter()
        .flat_map(|(dir, _)| find_worktrees(index, &dir))
        .collect();
    worktrees.push((
        "Claude Code".into(),
        Source::App("com.anthropic.claudefordesktop", Some(Logo::Claude)),
        claude,
    ));
    let all_worktrees: Vec<PathBuf> = worktrees
        .iter()
        .flat_map(|(_, _, w)| w.iter().map(|(p, _)| p.clone()))
        .collect();
    for (tool, icon, list) in worktrees {
        if list.is_empty() {
            continue;
        }
        let total = list.len();
        let (keep, clear): (Vec<_>, Vec<_>) = list.into_par_iter().partition(|(p, _)| in_use(p));
        let detail = if keep.is_empty() {
            count(total, "worktree", "worktrees")
        } else {
            format!(
                "{}. Keeps {} with changes or used in the last 2 days.",
                count(total, "worktree", "worktrees"),
                keep.len()
            )
        };
        found.push(Found {
            name: format!("{tool} worktrees"),
            detail,
            hue: 15.0,
            icon,
            icon_file: None,
            category: Category::Developer,
            pick: Pick::On,
            bytes: clear.iter().map(|(_, b)| b).sum(),
            how: How::Worktrees(clear),
        });
    }

    let t3_backups = index.subdirs(&home.join(".t3/backups"));
    found.push(Found {
        name: "T3 Code backups".into(),
        detail: count(t3_backups.len(), "backup", "backups"),
        hue: 280.0,
        icon: Source::App("com.t3tools.t3code", Some(Logo::Git)),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::Off,
        bytes: t3_backups.iter().map(|(_, b)| b).sum(),
        how: How::Paths(t3_backups),
    });

    let outside_worktrees = |list: Vec<(PathBuf, u64)>| -> Vec<(PathBuf, u64)> {
        list.into_iter()
            .filter(|(p, _)| !all_worktrees.iter().any(|w| p.starts_with(w)))
            .collect()
    };
    let modules = outside_worktrees(index.search(&projects, |name, _, _| name == b"node_modules"));
    found.push(Found {
        name: "node_modules".into(),
        detail: format!(
            "{}. Reinstalled with your package manager.",
            count(modules.len(), "folder", "folders")
        ),
        hue: 100.0,
        icon: Source::Logo(Logo::Node),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::Off,
        bytes: modules.iter().map(|(_, b)| b).sum(),
        how: How::Paths(modules),
    });
    let targets =
        outside_worktrees(index.search(&projects, |name, _, build| build && name == b"target"));
    found.push(Found {
        name: "Rust build output".into(),
        detail: format!(
            "{}. {REBUILT}",
            count(targets.len(), "target folder", "target folders")
        ),
        hue: 35.0,
        icon: Source::Logo(Logo::Rust),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::On,
        bytes: targets.iter().map(|(_, b)| b).sum(),
        how: How::Paths(targets),
    });
    let web = outside_worktrees(index.search(&projects, |name, _, _| WEB_CACHES.contains(&name)));
    found.push(Found {
        name: "Web build caches".into(),
        detail: format!(
            "{}: .next, .turbo and similar. {REBUILT}",
            count(web.len(), "folder", "folders")
        ),
        hue: 250.0,
        icon: Source::Logo(Logo::Node),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::On,
        bytes: web.iter().map(|(_, b)| b).sum(),
        how: How::Paths(web),
    });
    let find = |want: &dyn Fn(&[u8], bool) -> bool| {
        outside_worktrees(search_projects(index, &projects, want))
    };
    let python = find(&|name, _| PYTHON_CACHES.contains(&name));
    found.push(Found {
        name: "Python caches".into(),
        detail: format!(
            "{}: __pycache__, .pytest_cache, .tox and similar. {REBUILT}",
            count(python.len(), "folder", "folders")
        ),
        hue: 58.0,
        icon: Source::Logo(Logo::Python),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::On,
        bytes: python.iter().map(|(_, b)| b).sum(),
        how: How::Paths(python),
    });
    // Tools mark caches with a CACHEDIR.TAG; Rust's are their own item.
    // Python and web caches often carry the tag too, they stay their own items.
    let other = find(&|name, build| {
        PYTHON_CACHES.contains(&name)
            || WEB_CACHES.contains(&name)
            || build
            || name.starts_with(b"cmake-build-")
            || matches!(
                name,
                b".dart_tool"
                    | b".zig-cache"
                    | b"zig-out"
                    | b".terragrunt-cache"
                    | b".gradle"
                    | b".nx"
                    | b".nyc_output"
                    | b"_build"
            )
    })
    .into_iter()
    .filter(|(p, _)| {
        let name = p
            .file_name()
            .map(|n| n.as_encoded_bytes())
            .unwrap_or_default();
        let beside = |f: &str| p.with_file_name(f).exists();
        let tool = if name.starts_with(b"cmake-build-") {
            beside("CMakeLists.txt")
        } else if name == b"_build" {
            beside("mix.exs")
        } else {
            true
        };
        !PYTHON_CACHES.contains(&name) && !WEB_CACHES.contains(&name) && tool && build_tag(p)
    });
    let swift = find(&|name, _| name == b".build")
        .into_iter()
        .filter(|(p, _)| p.with_file_name("Package.swift").exists());
    // Maven's output shares its name with Rust's, so the search above skips it.
    let maven =
        outside_worktrees(index.search(&projects, |name, _, build| name == b"target" && !build))
            .into_iter()
            .filter(|(p, _)| p.with_file_name("pom.xml").exists());
    let other: Vec<_> = other.into_iter().chain(swift).chain(maven).collect();
    found.push(Found {
        name: "Other build caches".into(),
        detail: format!(
            "{}: Gradle, Maven, Swift, CMake, Nx and other tools' caches. {REBUILT}",
            count(other.len(), "folder", "folders")
        ),
        hue: 240.0,
        icon: Source::File,
        icon_file: None,
        category: Category::Developer,
        pick: Pick::On,
        bytes: other.iter().map(|(_, b)| b).sum(),
        how: How::Paths(other),
    });
    // Folders with these names may hold your own files, so only ones next to
    // a project file that git doesn't track.
    let builds: Vec<_> = find(&|name, _| BUILT.contains(&name))
        .into_par_iter()
        .filter(|(p, _)| built_output(p))
        .collect();
    found.push(Found {
        name: "Project build folders".into(),
        detail: format!(
            "{}: dist, build, Pods, .NET, Unity, Unreal and Terraform output that git doesn't track. {REBUILT}",
            count(builds.len(), "folder", "folders")
        ),
        hue: 245.0,
        icon: Source::Logo(Logo::Git),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::Off,
        bytes: builds.iter().map(|(_, b)| b).sum(),
        how: How::Paths(builds),
    });

    let venvs: Vec<_> = outside_worktrees(
        index.search(&projects, |name, _, _| name == b".venv" || name == b"venv"),
    )
    .into_iter()
    .filter(|(p, _)| p.ends_with(".venv") || p.join("pyvenv.cfg").exists())
    .collect();
    found.push(Found {
        name: "Python environments".into(),
        detail: format!(
            "{}. Reinstalled from your project's requirements.",
            count(venvs.len(), "environment", "environments")
        ),
        hue: 55.0,
        icon: Source::Logo(Logo::Python),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::Off,
        bytes: venvs.iter().map(|(_, b)| b).sum(),
        how: How::Paths(venvs),
    });

    let devices: Vec<_> = index
        .subdirs(&home.join("Library/Developer/CoreSimulator/Devices"))
        .into_iter()
        .filter(|(p, _)| p.file_name().is_some_and(|n| n.len() == 36))
        .collect();
    found.push(Found {
        name: "iOS simulators".into(),
        detail: format!(
            "{}, with their apps and data. Running ones are kept.",
            count(devices.len(), "whole device", "whole devices")
        ),
        hue: 225.0,
        icon: SIMULATOR,
        icon_file: None,
        category: Category::Developer,
        pick: Pick::Off,
        bytes: devices.iter().map(|(_, b)| b).sum(),
        how: How::Simulators(devices),
    });

    let avds: Vec<_> = index
        .subdirs(&home.join(".android/avd"))
        .into_iter()
        .filter(|(p, _)| p.extension().is_some_and(|e| e == "avd"))
        .collect();
    found.push(Found {
        name: "Android emulators".into(),
        detail: format!(
            "{}. Running ones are kept.",
            count(avds.len(), "device", "devices")
        ),
        hue: 145.0,
        icon: Source::App("com.google.android.studio", Some(Logo::Android)),
        icon_file: None,
        category: Category::Developer,
        pick: Pick::Off,
        bytes: avds.iter().map(|(_, b)| b).sum(),
        how: How::Emulators(avds),
    });

    let backups = outside_worktrees(index.search(&projects, |name, _, _| is_backup(name)))
        .into_iter()
        .filter(|(_, b)| *b >= MIN_BYTES)
        .collect::<Vec<_>>();
    let names: Vec<String> = backups
        .iter()
        .take(3)
        .filter_map(|(p, _)| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    found.push(Found {
        name: "Old backups".into(),
        detail: format!(
            "{}: {}.",
            count(backups.len(), "folder", "folders"),
            names.join(", ")
        ),
        hue: 265.0,
        icon: Source::App("com.apple.backup.launcher", None),
        icon_file: None,
        category: Category::Documents,
        pick: Pick::Off,
        bytes: backups.iter().map(|(_, b)| b).sum(),
        how: How::Paths(backups),
    });

    let installers = if access::allowed(access::Folder::Downloads) {
        installers(&disk::user_folder(home, "Downloads"))
    } else {
        Vec::new()
    };
    found.push(Found {
        name: "Installers".into(),
        detail: format!(
            "{} in Downloads.",
            count(installers.len(), "installer", "installers")
        ),
        hue: 185.0,
        icon: Source::File,
        icon_file: installers.first().map(|(p, _)| p.clone()),
        category: Category::Documents,
        pick: Pick::Off,
        bytes: installers.iter().map(|(_, b)| b).sum(),
        how: How::Paths(installers),
    });

    found.extend(docker());
    found.extend(apps::find(home, &roots));
    found.extend(dev::find(home, &roots));
    found.extend(personal::find(home, &roots));
    found.extend(sites::find(home, &roots));
    found.extend(leftovers::find(home, &roots));
    found.extend(system_caches());

    // Developer caches are cleared together, so small ones are worth it too.
    // System caches ask for a password, so they need to be worth that.
    found.retain(|f| match (f.pick, &f.how) {
        (Pick::Dev, How::Contents(..)) => f.bytes >= MIN_DEV_BYTES,
        _ => f.bytes >= MIN_BYTES,
    });
    found.sort_by_key(|f| std::cmp::Reverse(f.bytes));
    found
        .into_iter()
        .map(|f| Item {
            app: open_app(&f.name),
            icon: icons::load(f.icon, f.icon_file.as_deref()),
            name: f.name,
            detail: f.detail,
            tone: Tone::Hue(f.hue),
            category: f.category,
            pick: f.pick,
            left: AtomicU64::new(f.bytes),
            how: f.how,
        })
        .collect()
}

const DAY: Duration = Duration::from_secs(86_400);

/// What apps leave in the user's temp and cache folders under /var/folders:
/// files nothing used for 3 days, and two caches that only grow, clang's
/// compiled modules and Quick Look's thumbnails.
fn temp_caches() -> Vec<Found> {
    let dirs = temp_dirs();
    let inside = |name: &str| -> Vec<PathBuf> {
        dirs.iter()
            .map(|d| d.join(name))
            .filter(|d| d.is_dir())
            .collect()
    };
    let modules = inside("clang/ModuleCache");
    let thumbnails = inside("com.apple.quicklook.ThumbnailsAgent");
    let skip: Vec<PathBuf> = modules.iter().chain(&thumbnails).cloned().collect();
    let age = 3 * DAY;
    let temp: Vec<_> = dirs
        .iter()
        .map(|d| (d.clone(), age, old_size(d, age, &skip)))
        .collect();
    let modules: Vec<_> = modules
        .into_iter()
        .map(|d| {
            let bytes = dir_size(&d);
            (d, bytes)
        })
        .collect();
    let mut found = vec![
        Found {
            name: "Old temp files".into(),
            detail: "Files apps left in their temp folders, unused for 3 days.".into(),
            hue: 10.0,
            icon: Source::File,
            icon_file: dirs.first().cloned(),
            // Windows' temp folder is one of the scan's cache folders.
            category: if cfg!(windows) {
                Category::Caches
            } else {
                Category::System
            },
            pick: Pick::On,
            bytes: temp.iter().map(|(_, _, b)| b).sum(),
            how: How::Old(temp, skip),
        },
        Found {
            name: "Clang module cache".into(),
            detail: REBUILT.into(),
            hue: 215.0,
            icon: XCODE,
            icon_file: None,
            category: Category::Developer,
            pick: Pick::Dev,
            bytes: modules.iter().map(|(_, b)| b).sum(),
            how: How::Contents(modules, Vec::new()),
        },
    ];
    // Quick Look keeps its thumbnails in a database it holds open, so it
    // clears them itself.
    let qlmanage = PathBuf::from("/usr/bin/qlmanage");
    if qlmanage.exists() {
        found.push(Found {
            name: "Quick Look thumbnails".into(),
            detail: "Previews Finder made of your files. Made again when shown.".into(),
            hue: 200.0,
            icon: Source::App("com.apple.finder", None),
            icon_file: None,
            category: Category::System,
            pick: Pick::On,
            bytes: thumbnails.iter().map(|d| dir_size(d)).sum(),
            how: How::Tool(qlmanage, vec!["-r".into(), "cache".into()], thumbnails),
        });
    }
    found
}

/// Log and crash report folders, with how old a file in each must be to go.
/// Besides the system's own, apps keep them inside their folders in
/// Application Support, ~/.config, ~/.local/share and ~/.local/state, one
/// or two levels down, like zed/logs or Code/logs.
fn app_logs(home: &Path) -> Vec<(PathBuf, Duration)> {
    const LOGS: &[&str] = &["log", "logs"];
    const CRASHES: &[&str] = &[
        "crashes",
        "crashlogs",
        "crash-reports",
        "Crash Reports",
        "CrashReporter",
    ];
    // Their logs are your chat history.
    const CHATS: &[&str] = &[
        "hexchat",
        "weechat",
        "irssi",
        "konversation",
        "quassel",
        "polari",
        "xchat",
        "purple",
        "Textual",
    ];
    let mut found = if cfg!(target_os = "macos") {
        vec![
            (home.join("Library/Logs"), 7 * DAY),
            (
                home.join("Library/Application Support/CrashReporter"),
                30 * DAY,
            ),
        ]
    } else {
        Vec::new()
    };
    let homes: &[&str] = if cfg!(target_os = "macos") {
        &["Library/Application Support"]
    } else {
        &[".config", ".local/share", ".local/state"]
    };
    let age = |name: &str| {
        if LOGS.contains(&name) {
            Some(7 * DAY)
        } else if CRASHES.contains(&name) {
            Some(30 * DAY)
        } else {
            None
        }
    };
    for root in homes {
        for app in apps::children(&home.join(root)) {
            let name = app.file_name().map(|n| n.to_string_lossy().into_owned());
            if name.is_some_and(|n| CHATS.iter().any(|c| n.eq_ignore_ascii_case(c)) || n == "Trash")
            {
                continue;
            }
            for dir in apps::children(&app) {
                let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
                if let Some(age) = name.as_deref().and_then(age) {
                    found.push((dir, age));
                    continue;
                }
                for inner in apps::children(&dir) {
                    let name = inner.file_name().map(|n| n.to_string_lossy().into_owned());
                    if let Some(age) = name.as_deref().and_then(age) {
                        found.push((inner, age));
                    }
                }
            }
        }
    }
    // Ollama logs every request its server handles.
    found.push((home.join(".ollama/logs"), 7 * DAY));
    found
}

const WEB_CACHES: &[&[u8]] = &[
    b".next",
    b".turbo",
    b".nuxt",
    b".svelte-kit",
    b".parcel-cache",
    b".angular",
    b".astro",
    b".output",
];
const PYTHON_CACHES: &[&[u8]] = &[
    b"__pycache__",
    b".pytest_cache",
    b".mypy_cache",
    b".ruff_cache",
    b".tox",
    b".nox",
];

/// Topmost project folders `want` accepts (by name, and whether a tool
/// tagged it as a cache), never looking inside folders other items cover.
fn search_projects(
    index: &Index,
    projects: &[PathBuf],
    want: impl Fn(&[u8], bool) -> bool,
) -> Vec<(PathBuf, u64)> {
    const COVERED: &[&[u8]] = &[b"node_modules", b".venv", b"venv", b".git", b"target"];
    index
        .search(projects, |name, _, build| {
            COVERED.contains(&name) || want(name, build)
        })
        .into_iter()
        .filter(|(p, _)| {
            !p.file_name()
                .is_some_and(|n| COVERED.contains(&n.as_encoded_bytes()))
        })
        .collect()
}

/// Folder names that are a project's build output when [`built_output`]
/// agrees.
const BUILT: &[&[u8]] = &[
    b"dist",
    b"build",
    b"Pods",
    b"bin",
    b"obj",
    b"Library",
    b"Intermediate",
    b"DerivedDataCache",
    b"Binaries",
    b".terraform",
    b"deps",
    b"coverage",
    b"storybook-static",
];

/// Whether `dir`, one of [`BUILT`], is a project's build output: beside the
/// file that builds it, and not tracked by git.
fn built_output(dir: &Path) -> bool {
    const PROJECT_FILES: &[&str] = &[
        "package.json",
        "pyproject.toml",
        "setup.py",
        "Cargo.toml",
        "build.gradle",
        "build.gradle.kts",
        "CMakeLists.txt",
        "meson.build",
    ];
    let Some(parent) = dir.parent() else {
        return false;
    };
    let has = |f: &str| parent.join(f).exists();
    let has_ext = |exts: &[&str]| {
        fs::read_dir(parent)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| exts.iter().any(|ext| x == *ext))
            })
    };
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let beside = match name.as_ref() {
        "Pods" => has("Podfile"),
        "bin" | "obj" => has_ext(&["csproj", "fsproj", "vbproj"]),
        // Unity's, unless the editor has the project open.
        "Library" => has("ProjectSettings/ProjectVersion.txt") && !has("Temp/UnityLockfile"),
        "Intermediate" | "DerivedDataCache" | "Binaries" => has_ext(&["uproject"]),
        ".terraform" => has_ext(&["tf"]),
        "deps" => has("mix.exs"),
        "coverage" | "storybook-static" => has("package.json"),
        _ => PROJECT_FILES.iter().any(|f| has(f)),
    };
    if !beside {
        return false;
    }
    // Any tracked file inside means someone committed it.
    let tracked = command("git")
        .arg("-C")
        .arg(parent)
        .args(["ls-files", "--"])
        .arg(dir)
        .output()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false);
    !tracked
}

/// Whether the CACHEDIR.TAG in `dir`, if there is one, says a build tool
/// wrote it. Hugging Face and backup tools write the tag too, and what they
/// keep isn't rebuilt. Tags name their tool as "created by cargo." and the like.
fn build_tag(dir: &Path) -> bool {
    const BUILD_TOOLS: &[&str] = &[
        "cargo", "pytest", "mypy", "ruff", "swiftpm", "zig", "meson", "ccache", "sccache", "bazel",
        "gradle", "deno", "jest", "vitest", "webpack", "parcel", "babel", "tsc", "dune", "maturin",
    ];
    let Ok(text) = fs::read_to_string(dir.join("CACHEDIR.TAG")) else {
        return true;
    };
    let tool = text.split_once("created by ").and_then(|(_, rest)| {
        rest.split(|c: char| c.is_whitespace() || c == '.' || c == ',')
            .next()
    });
    tool.is_some_and(|t| BUILD_TOOLS.contains(&t.to_lowercase().as_str()))
}

fn is_backup(name: &[u8]) -> bool {
    let name = String::from_utf8_lossy(name).to_lowercase();
    name.starts_with("backup")
        || name.ends_with("backup")
        || name.ends_with("backups")
        || name.ends_with(".bak")
        || name.ends_with(".old")
}

/// Git worktrees up to three levels below `dir`.
fn find_worktrees(index: &Index, dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut level = vec![dir.to_path_buf()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for parent in level {
            for (path, bytes) in index.subdirs(&parent) {
                // A worktree's .git is a file pointing at the main repository.
                if path.join(".git").is_file() {
                    found.push((path, bytes));
                } else {
                    next.push(path);
                }
            }
        }
        level = next;
    }
    found
}

/// Whether a worktree has uncommitted work or was used recently. Errs on
/// the side of keeping it.
fn in_use(worktree: &Path) -> bool {
    let Ok(link) = fs::read_to_string(worktree.join(".git")) else {
        return true;
    };
    let Some(gitdir) = link.trim().strip_prefix("gitdir: ") else {
        return true;
    };
    let recent = ["index", "HEAD", "logs/HEAD"].iter().any(|f| {
        fs::metadata(Path::new(gitdir).join(f))
            .and_then(|m| m.modified())
            .is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < RECENT)
    });
    if recent {
        return true;
    }
    let status = command("git")
        .arg("-C")
        .arg(worktree)
        .args(["status", "--porcelain"])
        .output();
    !matches!(status, Ok(out) if out.status.success() && out.stdout.is_empty())
}

fn installers(downloads: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(downloads) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            [
                ".dmg",
                ".pkg",
                ".iso",
                ".xip",
                ".ipsw",
                ".deb",
                ".rpm",
                ".appimage",
                ".msi",
                ".msix",
            ]
            .iter()
            .any(|ext| name.ends_with(ext))
        })
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            md.is_file().then(|| (e.path(), bulk::on_disk(&md)))
        })
        .collect()
}

/// An item to clear, and the lines of its confirmation that were unticked.
pub struct Chosen {
    pub item: usize,
    pub left_out: Vec<PathBuf>,
    /// What the unticked lines come to.
    pub left_out_bytes: u64,
}

impl Chosen {
    pub fn whole(item: usize) -> Chosen {
        Chosen {
            item,
            left_out: Vec::new(),
            left_out_bytes: 0,
        }
    }
}

/// Clears all `chosen` items at once, one thread each, sharing the pool.
pub fn clean(items: Arc<Vec<Item>>, chosen: Vec<Chosen>, progress: Arc<Progress>, demo: bool) {
    progress.start_cleaning();
    std::thread::spawn(move || {
        // What each item freed, for usage analytics. Names come from this
        // file's fixed list, never from paths.
        let cleared = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for chosen in chosen {
                let i = chosen.item;
                let (item, progress, cleared) = (&items[i], &*progress, &cleared);
                scope.spawn(move || {
                    progress.set_cleaning(i, true);
                    let take = |bytes: u64| {
                        let _ = item
                            .left
                            .fetch_update(Relaxed, Relaxed, |v| Some(v.saturating_sub(bytes)));
                    };
                    let freed = |bytes: u64| {
                        take(bytes);
                        progress.remove(item.category, bytes);
                    };
                    let trashed = |bytes: u64| {
                        take(bytes);
                        progress.trash(item.category, bytes);
                    };
                    let before = item.left();
                    let open = item.app.filter(|_| !demo).filter(|a| a.open());
                    let kept = Mutex::new(Vec::new());
                    if demo {
                        demo_clean(item, &freed);
                    } else if let Some(app) = open {
                        // Left for next time, after the app quits.
                        kept.lock().unwrap().push(format!("{} is open", app.name));
                    } else if let Some(guard) = Guard::new(&disk::home()) {
                        let clear = Clear {
                            guard: &guard,
                            progress,
                            freed: &freed,
                            trashed: &trashed,
                            kept: &kept,
                            left_out: &chosen.left_out,
                        };
                        tree::pool().install(|| run(&item.how, &clear));
                    }
                    let mut kept = kept.into_inner().unwrap();
                    // Most of it still there, with no reason known: files we
                    // weren't allowed to delete.
                    let left = item.left().saturating_sub(chosen.left_out_bytes);
                    let asked = before.saturating_sub(chosen.left_out_bytes);
                    if kept.is_empty() && !demo && left > 100_000_000 && left * 2 > asked {
                        kept.push("some files couldn't be deleted".into());
                    }
                    if !kept.is_empty() {
                        progress.keep(format!("{} ({})", item.name, kept.join(", ")));
                    }
                    if !demo {
                        history::record(item, before - item.left(), open.map(|a| a.name));
                    }
                    cleared.lock().unwrap().push(serde_json::json!({
                        "name": item.name,
                        "category": item.category.name(),
                        "bytes": before - item.left(),
                    }));
                    progress.set_cleaning(i, false);
                });
            }
        });
        progress.finish_cleaning();
        if !demo {
            let cleared = cleared.into_inner().unwrap();
            let total: u64 = cleared.iter().filter_map(|c| c["bytes"].as_u64()).sum();
            analytics::capture(
                "clear_completed",
                analytics::props! {
                    "items" => cleared,
                    "item_count" => cleared.len(),
                    "total_bytes" => total,
                },
            );
        }
    });
}

/// What clearing may touch. Every deletion goes through `check`, so a
/// wrong path, a symlink or a mounted disk can never reach system files.
struct Guard {
    /// The home folder, and on macOS the user's own temp and cache folders.
    roots: Vec<PathBuf>,
    uid: u32,
}

impl Guard {
    /// None when clearing would be unsafe: running as root, or no real home.
    fn new(home: &Path) -> Option<Guard> {
        let uid = current_user()?;
        if !home.is_absolute() || home.parent().is_none() || !home.is_dir() {
            return None;
        }
        let mut roots = vec![home.to_path_buf()];
        roots.extend(temp_dirs());
        Some(Guard { roots, uid })
    }

    /// The disk `path` is on, if it may be deleted: below a root, reached
    /// without a symlinked folder on the way, and owned by the user.
    fn check(&self, path: &Path) -> Option<u64> {
        let (root, below) = self
            .roots
            .iter()
            .find_map(|root| Some((root, path.strip_prefix(root).ok()?)))?;
        if below.as_os_str().is_empty() || below.components().any(|c| c.as_os_str() == "..") {
            return None;
        }
        let mut folder = root.clone();
        let mut parts = below.components().peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                break;
            }
            folder.push(part);
            if fs::symlink_metadata(&folder).ok()?.file_type().is_symlink() {
                return None;
            }
        }
        let md = fs::symlink_metadata(path).ok()?;
        (owner(&md) == self.uid).then(|| bulk::device(&md))
    }
}

/// Who clearing runs as, or None as root, where a wrong path could reach
/// anything.
#[cfg(unix)]
fn current_user() -> Option<u32> {
    let uid = unsafe { libc::geteuid() };
    (uid != 0).then_some(uid)
}

#[cfg(unix)]
fn owner(md: &fs::Metadata) -> u32 {
    std::os::unix::fs::MetadataExt::uid(md)
}

/// Windows has no owner id to compare, so everything counts as the user's.
/// The guard's roots and its refusal of links and junctions keep clearing
/// inside their profile.
#[cfg(windows)]
fn current_user() -> Option<u32> {
    Some(0)
}

#[cfg(windows)]
fn owner(_md: &fs::Metadata) -> u32 {
    0
}

/// The temp (T) and cache (C) folders macOS gives each user under
/// /var/folders, resolved past the /var symlink. Only ones that look right
/// and belong to the user, since clearing may delete inside them.
#[cfg(target_os = "macos")]
fn temp_dirs() -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let uid = unsafe { libc::geteuid() };
    [
        libc::_CS_DARWIN_USER_TEMP_DIR,
        libc::_CS_DARWIN_USER_CACHE_DIR,
    ]
    .into_iter()
    .filter_map(|name| {
        let mut buf = [0u8; libc::PATH_MAX as usize];
        // SAFETY: confstr writes at most `buf.len()` bytes into `buf`.
        let len = unsafe { libc::confstr(name, buf.as_mut_ptr().cast(), buf.len()) };
        if len == 0 || len > buf.len() {
            return None;
        }
        let path = std::ffi::CStr::from_bytes_until_nul(&buf).ok()?;
        let path = fs::canonicalize(std::ffi::OsStr::from_bytes(path.to_bytes())).ok()?;
        let named = path.file_name().is_some_and(|n| n == "T" || n == "C");
        let owned = fs::symlink_metadata(&path)
            .is_ok_and(|m| m.is_dir() && std::os::unix::fs::MetadataExt::uid(&m) == uid);
        (path.starts_with("/private/var/folders") && named && owned).then_some(path)
    })
    .collect()
}

#[cfg(target_os = "linux")]
fn temp_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// Windows: the user's temp folder, %LOCALAPPDATA%\Temp. Only inside home,
/// since clearing may delete inside it.
#[cfg(windows)]
fn temp_dirs() -> Vec<PathBuf> {
    let temp = std::env::temp_dir();
    let home = disk::home();
    let ok = temp.starts_with(&home) && temp != home && temp.is_dir();
    if ok { vec![temp] } else { Vec::new() }
}

/// Everything a clearing worker needs.
struct Clear<'a> {
    guard: &'a Guard,
    progress: &'a Progress,
    freed: &'a (dyn Fn(u64) + Sync),
    /// Called with what moved to the Trash.
    trashed: &'a (dyn Fn(u64) + Sync),
    /// Why parts were left, for the note after clearing.
    kept: &'a Mutex<Vec<String>>,
    /// Unticked in the confirmation.
    left_out: &'a [PathBuf],
}

impl Clear<'_> {
    fn wanted(&self, path: &Path) -> bool {
        !self.left_out.iter().any(|p| p == path)
    }

    /// Deletes `path` if it wasn't unticked and the guard allows it.
    fn remove(&self, path: &Path) {
        if !self.wanted(path) {
            return;
        }
        if let Some(dev) = self.guard.check(path) {
            remove_all(path, dev, self);
        }
    }

    /// Moves `path` to the Trash if it wasn't unticked. Apps right in
    /// /Applications are outside the guard's roots: Finder moves those,
    /// asking for your password when the app belongs to the system.
    fn trash(&self, path: &Path) {
        if !self.wanted(path) {
            return;
        }
        self.progress.show(path);
        let bytes = dir_size(path);
        let moved = if self.guard.check(path).is_some() {
            !crate::files::trash(vec![path.to_path_buf()]).is_empty()
        } else if cfg!(target_os = "macos") && in_applications(path) {
            finder_trash(path)
        } else {
            false
        };
        if moved {
            (self.trashed)(bytes);
        }
    }
}

/// An app bundle right in /Applications, not reached through a link.
fn in_applications(path: &Path) -> bool {
    path.parent() == Some(Path::new("/Applications"))
        && path.extension().is_some_and(|e| e == "app")
        && fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// Has Finder move `path` to the Trash, as dragging it there would.
fn finder_trash(path: &Path) -> bool {
    let script = [
        "on run argv",
        "set target to POSIX file (item 1 of argv) as alias",
        // Long enough for you to type the password.
        "with timeout of 600 seconds",
        "tell application \"Finder\" to delete target",
        "end timeout",
        "end run",
    ];
    let mut osascript = command("/usr/bin/osascript");
    for line in script {
        osascript.args(["-e", line]);
    }
    osascript
        .arg(path)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Whether an emulator has `avd` open. A running emulator writes its pid
/// into hardware-qemu.ini.lock, but a crash leaves the file behind, so the
/// pid must still be an emulator.
#[cfg(unix)]
fn emulator_running(avd: &Path) -> bool {
    let Ok(lock) = fs::read_to_string(avd.join("hardware-qemu.ini.lock")) else {
        return false;
    };
    let Ok(pid) = lock.trim_end_matches('\0').trim().parse::<u32>() else {
        return false;
    };
    command("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .is_ok_and(|o| {
            let name = String::from_utf8_lossy(&o.stdout);
            name.contains("qemu") || name.contains("emulator")
        })
}

/// Windows: the lock is there and an emulator runs. Which one holds it
/// isn't worth asking, so with any running every locked device stays.
#[cfg(windows)]
fn emulator_running(avd: &Path) -> bool {
    fs::symlink_metadata(avd.join("hardware-qemu.ini.lock")).is_ok()
        && crate::win::running_programs()
            .iter()
            .any(|p| p.contains("qemu") || p.starts_with("emulator"))
}

/// What's in the Recycle Bin on the system drive, as scanned.
#[cfg(windows)]
fn recycle_bin(index: &Index, roots: &[(PathBuf, Category)]) -> Found {
    let bin = roots
        .iter()
        .find(|(_, c)| *c == Category::Trash)
        .map(|(p, _)| p.clone());
    let bytes = bin.as_ref().map_or(0, |b| index.size(b));
    Found {
        name: "Recycle Bin".into(),
        detail: "Things you already deleted.".into(),
        hue: 0.0,
        icon: Source::File,
        icon_file: bin,
        category: Category::Trash,
        pick: Pick::On,
        bytes,
        how: How::RecycleBin(bytes),
    }
}

fn run(how: &How, clear: &Clear) {
    let (progress, freed) = (clear.progress, clear.freed);
    match how {
        How::Contents(dirs, skip) => {
            for (dir, _) in dirs {
                // Read only real folders inside home, never through a symlink.
                if !clear.wanted(dir)
                    || clear.guard.check(dir).is_none()
                    || fs::symlink_metadata(dir).is_ok_and(|m| !m.is_dir())
                {
                    continue;
                }
                let Ok(entries) = fs::read_dir(dir) else {
                    continue;
                };
                let children: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| !skip.contains(p))
                    .collect();
                children.par_iter().for_each(|p| clear.remove(p));
            }
        }
        How::Old(dirs, skip) => {
            let now = SystemTime::now();
            for (dir, age, _) in dirs {
                if !clear.wanted(dir) {
                    continue;
                }
                let Some(dev) = clear.guard.check(dir) else {
                    continue;
                };
                if fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
                    remove_old(dir, dev, now - *age, skip, clear);
                }
            }
        }
        How::Paths(paths) => {
            paths.par_iter().for_each(|(p, _)| clear.remove(p));
        }
        How::Unlocked(apps) => {
            for (dir, leaves) in apps {
                if !apps::locked(dir) {
                    leaves.par_iter().for_each(|(p, _)| clear.remove(p));
                }
            }
        }
        How::Worktrees(list) => {
            list.par_iter().for_each(|(path, bytes)| {
                if !clear.wanted(path) || clear.guard.check(path).is_none() {
                    return;
                }
                progress.show(path);
                // Without --force, git refuses worktrees with changes.
                let removed = command("git")
                    .arg("-C")
                    .arg(path)
                    .args(["worktree", "remove"])
                    .arg(path)
                    .output()
                    .is_ok_and(|o| o.status.success());
                if removed {
                    freed(*bytes);
                }
            });
        }
        How::Simulators(devices) => {
            let booted = command("xcrun")
                .args(["simctl", "list", "devices", "booted"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            let mut running = 0;
            for (path, bytes) in devices {
                let Some(udid) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !clear.wanted(path) {
                    continue;
                }
                if booted.contains(udid) {
                    running += 1;
                    continue;
                }
                progress.show(path);
                let deleted = command("xcrun")
                    .args(["simctl", "delete", udid])
                    .output()
                    .is_ok_and(|o| o.status.success());
                if deleted {
                    freed(*bytes);
                }
            }
            if running > 0 {
                let what = if running == 1 {
                    "1 is running".into()
                } else {
                    format!("{running} are running")
                };
                clear.kept.lock().unwrap().push(what);
            }
        }
        How::Emulators(avds) => {
            for (avd, _) in avds {
                if !clear.wanted(avd) {
                    continue;
                }
                if emulator_running(avd) {
                    let name = avd.file_stem().unwrap_or_default().to_string_lossy();
                    clear
                        .kept
                        .lock()
                        .unwrap()
                        .push(format!("{name} is running"));
                    continue;
                }
                clear.remove(avd);
                clear.remove(&avd.with_extension("ini"));
            }
        }
        How::Run(docker, args, bytes) => {
            progress.show(docker);
            let ok = command(docker)
                .args(*args)
                .output()
                .is_ok_and(|o| o.status.success());
            if ok {
                freed(*bytes);
            }
        }
        How::System(line, dirs) => {
            let size = || dirs.iter().map(|d| dir_size(d)).sum::<u64>();
            let before = size();
            progress.show(&dirs[0]);
            let ran = command(PKEXEC)
                .args(*line)
                .output()
                .is_ok_and(|o| o.status.success());
            if ran {
                freed(before.saturating_sub(size()));
            }
        }
        How::Tool(program, args, dirs) => {
            let size = || dirs.iter().map(|d| dir_size(d)).sum::<u64>();
            let before = size();
            progress.show(program);
            let ran = command(program)
                .args(args)
                .output()
                .is_ok_and(|o| o.status.success());
            if ran {
                freed(before.saturating_sub(size()));
            }
        }
        How::Each(steps) => {
            for step in steps {
                // An unticked line leaves out all its paths.
                if !step.paths.iter().any(|p| clear.wanted(p)) {
                    continue;
                }
                match &step.act {
                    Act::Delete => step.paths.par_iter().for_each(|p| clear.remove(p)),
                    Act::Trash => step.paths.iter().for_each(|p| clear.trash(p)),
                    Act::Run(line) => {
                        let Some((program, args)) = line.split_first() else {
                            continue;
                        };
                        let size = || step.paths.iter().map(|p| dir_size(p)).sum::<u64>();
                        let before = size();
                        if let Some(first) = step.paths.first() {
                            progress.show(first);
                        }
                        let ran = command(program)
                            .args(args)
                            .output()
                            .is_ok_and(|o| o.status.success());
                        if ran {
                            freed(before.saturating_sub(size()));
                        }
                    }
                }
            }
        }
        #[cfg(windows)]
        How::RecycleBin(bytes) => {
            if crate::win::empty_recycle_bin() {
                freed(*bytes);
            }
        }
        How::Demo => {}
    }
}

const PKEXEC: &str = "/usr/bin/pkexec";

/// Package managers' download caches outside home. Each package manager
/// empties its own, so clearing never deletes system files itself.
fn system_caches() -> Vec<Found> {
    if cfg!(target_os = "macos") || !Path::new(PKEXEC).exists() {
        return Vec::new();
    }
    let has = |p: &str| Path::new(p).exists();
    let pacman: &'static [&'static str] = if has("/usr/bin/paccache") {
        &["/usr/bin/paccache", "-rk0"]
    } else {
        &["/usr/bin/pacman", "-Sc", "--noconfirm"]
    };
    let managers: [(&str, &str, &[&str], &[&str]); 3] = [
        (
            "pacman",
            "/usr/bin/pacman",
            pacman,
            &["/var/cache/pacman/pkg"],
        ),
        (
            "apt",
            "/usr/bin/apt-get",
            &["/usr/bin/apt-get", "clean"],
            &["/var/cache/apt/archives"],
        ),
        (
            "dnf",
            "/usr/bin/dnf",
            &["/usr/bin/dnf", "clean", "packages"],
            &["/var/cache/libdnf5", "/var/cache/dnf"],
        ),
    ];
    managers
        .into_iter()
        .filter(|(_, binary, _, _)| has(binary))
        .map(|(name, _, command, dirs)| {
            let dirs: Vec<PathBuf> = dirs.iter().map(PathBuf::from).collect();
            Found {
                name: format!("{name} packages"),
                detail: format!(
                    "Downloaded packages. {name} empties it after you enter your password."
                ),
                hue: 200.0,
                icon: Source::File,
                icon_file: Some(dirs[0].clone()),
                category: Category::System,
                pick: Pick::Dev,
                bytes: dirs.iter().map(|d| dir_size(d)).sum(),
                how: How::System(command, dirs),
            }
        })
        .collect()
}

/// Disk use of what's readable under `path`, counted like the scan.
pub(crate) fn dir_size(path: &Path) -> u64 {
    let Ok(md) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !md.is_dir() {
        return bulk::share(&md);
    }
    fs::read_dir(path).map_or(0, |entries| {
        entries.flatten().map(|e| dir_size(&e.path())).sum()
    })
}

/// Docker's build cache and unused images, as `docker system df` reports
/// them. Volumes and containers are never touched.
fn docker() -> Vec<Found> {
    let Some(docker) = crate::docker::find().filter(|bin| crate::docker::local(bin)) else {
        return Vec::new();
    };
    let Some(out) = run_for(
        command(&docker).args(["system", "df", "--format", "{{.Type}}\t{{.Reclaimable}}"]),
        Duration::from_secs(5),
    ) else {
        return Vec::new();
    };
    let reclaimable = |kind: &str| {
        out.lines()
            .find_map(|line| line.strip_prefix(kind)?.strip_prefix('\t'))
            .and_then(|r| r.split_whitespace().next())
            .and_then(docker_bytes)
            .unwrap_or(0)
    };
    let cache = reclaimable("Build Cache");
    let images = reclaimable("Images");
    vec![
        Found {
            name: "Docker build cache".into(),
            detail: REBUILT.into(),
            hue: 205.0,
            icon: Source::App("com.docker.docker", Some(Logo::Docker)),
            icon_file: None,
            category: Category::System,
            pick: Pick::Dev,
            bytes: cache,
            how: How::Run(docker.clone(), &["builder", "prune", "-af"], cache),
        },
        Found {
            name: "Docker images".into(),
            detail: "Images no container uses. Pulled again when needed.".into(),
            hue: 210.0,
            icon: Source::App("com.docker.docker", Some(Logo::Docker)),
            icon_file: None,
            category: Category::System,
            pick: Pick::Off,
            bytes: images,
            how: How::Run(docker, &["image", "prune", "-af"], images),
        },
    ]
}

/// Docker's sizes, like "1.25GB" or "512kB" (powers of 1000).
pub(crate) fn docker_bytes(size: &str) -> Option<u64> {
    let split = size.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = size.split_at(split);
    let scale = match unit {
        "B" => 1e0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    Some((number.parse::<f64>().ok()? * scale) as u64)
}

/// Stdout of a command that succeeded within `limit`. A stopped Docker
/// daemon can hang the CLI, and detection must not wait on it.
pub(crate) fn run_for(command: &mut Command, limit: Duration) -> Option<String> {
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    // Read while it runs: output bigger than the pipe holds would stall it.
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        std::io::Read::read_to_string(&mut stdout, &mut out)
            .ok()
            .map(|_| out)
    });
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait().ok()? {
            return reader.join().ok()?.filter(|_| status.success());
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Deletes `path` and everything in it. Never follows symlinks, and skips
/// anything on another disk (`dev`) or owned by someone else.
fn remove_all(path: &Path, dev: u64, clear: &Clear) {
    let Ok(md) = fs::symlink_metadata(path) else {
        return;
    };
    if bulk::device(&md) != dev
        || owner(&md) != clear.guard.uid
        || path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains(E5RT))
    {
        return;
    }
    if !md.is_dir() {
        clear.progress.show(path);
        if remove_file(path, &md).is_ok() {
            // Same share-per-link counting as the scan.
            (clear.freed)(bulk::share(&md));
        }
        return;
    }
    // Go's module cache is read-only; entries can't be removed until the
    // folder is writable again.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = md.permissions().mode();
        if mode & 0o700 != 0o700 {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700));
        }
    }
    if let Ok(entries) = fs::read_dir(path) {
        let children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.par_iter().for_each(|p| remove_all(p, dev, clear));
    }
    let _ = fs::remove_dir(path);
}

/// Deletes a file, symlink or, on Windows, a junction, never what it points
/// to.
#[cfg(unix)]
fn remove_file(path: &Path, _md: &fs::Metadata) -> std::io::Result<()> {
    fs::remove_file(path)
}

/// Windows refuses to delete read-only files, which Go's module cache and
/// git's objects are, so the flag comes off first. A junction or folder link
/// is removed like an empty folder.
#[cfg(windows)]
fn remove_file(path: &Path, md: &fs::Metadata) -> std::io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    const DIRECTORY: u32 = 0x10;
    if md.file_attributes() & DIRECTORY != 0 {
        return fs::remove_dir(path);
    }
    if md.permissions().readonly() {
        let mut writable = md.permissions();
        // Only the read-only attribute on Windows, not Unix's world-writable.
        #[allow(clippy::permissions_set_readonly_false)]
        writable.set_readonly(false);
        let _ = fs::set_permissions(path, writable);
    }
    fs::remove_file(path)
}

/// Deletes files under `dir` nothing has changed or read since `cutoff`, and
/// folders that leaves empty if they were that old too. Keeps `dir`, the
/// folders right inside it (apps make those once and expect them to stay),
/// anything in `skip`, and anything that isn't a plain file, like sockets.
/// Same rules as [`remove_all`]: no symlinks, no other disks, only the
/// user's files.
fn remove_old(dir: &Path, dev: u64, cutoff: SystemTime, skip: &[PathBuf], clear: &Clear) {
    sweep_old(dir, dev, cutoff, skip, clear, false);
}

fn sweep_old(
    dir: &Path,
    dev: u64,
    cutoff: SystemTime,
    skip: &[PathBuf],
    clear: &Clear,
    nested: bool,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(md) = fs::symlink_metadata(&path) else {
            continue;
        };
        if skip.contains(&path)
            || bulk::device(&md) != dev
            || owner(&md) != clear.guard.uid
            || entry.file_name().to_string_lossy().contains(E5RT)
        {
            continue;
        }
        if md.is_dir() {
            sweep_old(&path, dev, cutoff, skip, clear, true);
            // Not read time: looking inside a folder counts as reading it.
            if nested && md.modified().is_ok_and(|m| m < cutoff) {
                // Only succeeds once nothing is left in it.
                let _ = fs::remove_dir(&path);
            }
        } else if md.is_file() && unused_since(&md, cutoff) {
            clear.progress.show(&path);
            if remove_file(&path, &md).is_ok() {
                (clear.freed)(bulk::share(&md));
            }
        }
    }
}

/// Nothing wrote or read it since `cutoff`. Reading counts so a tool an app
/// unpacked once and still runs stays.
fn unused_since(md: &fs::Metadata, cutoff: SystemTime) -> bool {
    md.modified().is_ok_and(|m| m < cutoff) && md.accessed().is_ok_and(|a| a < cutoff)
}

/// What [`remove_old`] would free.
fn old_size(dir: &Path, age: Duration, skip: &[PathBuf]) -> u64 {
    old_size_before(dir, SystemTime::now() - age, skip)
}

fn old_size_before(dir: &Path, cutoff: SystemTime, skip: &[PathBuf]) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| !skip.contains(p))
        .map(|p| match fs::symlink_metadata(&p) {
            Ok(md) if md.is_dir() => old_size_before(&p, cutoff, skip),
            Ok(md) if md.is_file() && unused_since(&md, cutoff) => bulk::share(&md),
            _ => 0,
        })
        .sum()
}

/// Sample items for `--demo`, sized like a busy developer Mac.
pub fn demo() -> Vec<Item> {
    let item = |name: &str, detail: &str, gb: f64, hue: f32, icon: Source, pick: Pick| Item {
        category: if name == "Chrome cache" {
            Category::Caches
        } else {
            Category::Developer
        },
        name: name.into(),
        detail: detail.into(),
        tone: Tone::Hue(hue),
        icon: icons::load(icon, None),
        pick,
        left: AtomicU64::new((gb * 1e9) as u64),
        how: How::Demo,
        app: None,
    };
    vec![
        item(
            "iOS simulators",
            "21 devices. Running ones are kept.",
            48.5,
            225.0,
            SIMULATOR,
            Pick::On,
        ),
        item(
            "T3 Code worktrees",
            "13 worktrees",
            21.2,
            15.0,
            Source::App("com.t3tools.t3code", Some(Logo::Git)),
            Pick::On,
        ),
        item(
            "node_modules",
            "90 folders. Reinstalled with your package manager.",
            21.5,
            100.0,
            Source::Logo(Logo::Node),
            Pick::Off,
        ),
        item(
            "Chrome cache",
            AGAIN,
            8.9,
            220.0,
            Source::App("com.google.Chrome", None),
            Pick::On,
        ),
        item("Xcode build data", REBUILT, 8.2, 215.0, XCODE, Pick::Dev),
        item(
            "pnpm store",
            AGAIN,
            6.2,
            45.0,
            Source::Logo(Logo::Pnpm),
            Pick::Dev,
        ),
        item(
            "Android emulators",
            "2 devices. Running ones are kept.",
            5.2,
            145.0,
            Source::Logo(Logo::Android),
            Pick::Off,
        ),
        item(
            "Gradle",
            AGAIN,
            4.5,
            195.0,
            Source::Logo(Logo::Gradle),
            Pick::Dev,
        ),
        item(
            "Go modules",
            AGAIN,
            3.5,
            190.0,
            Source::Logo(Logo::Go),
            Pick::Dev,
        ),
        item(
            "Capy worktrees",
            "6 worktrees",
            2.5,
            15.0,
            Source::Logo(Logo::Git),
            Pick::On,
        ),
        item(
            "bun cache",
            AGAIN,
            2.0,
            70.0,
            Source::Logo(Logo::Bun),
            Pick::Dev,
        ),
        item(
            "Old backups",
            "2 folders: site-backup, db.old.",
            1.8,
            265.0,
            Source::App("com.apple.backup.launcher", None),
            Pick::Off,
        ),
        item(
            "CocoaPods",
            AGAIN,
            0.9,
            15.0,
            Source::Logo(Logo::CocoaPods),
            Pick::Dev,
        ),
        item(
            "npm cache",
            AGAIN,
            0.7,
            25.0,
            Source::Logo(Logo::Npm),
            Pick::Dev,
        ),
        item(
            "uv cache",
            AGAIN,
            3.1,
            300.0,
            Source::Logo(Logo::Uv),
            Pick::Dev,
        ),
        item(
            "Homebrew downloads",
            AGAIN,
            1.4,
            50.0,
            Source::Logo(Logo::HomeBrew),
            Pick::Dev,
        ),
    ]
}

fn demo_clean(item: &Item, freed: &dyn Fn(u64)) {
    let start = item.left();
    let steps = 40;
    for _ in 0..steps {
        freed(start / steps);
        std::thread::sleep(Duration::from_millis(18));
    }
    freed(item.left());
}

/// Opens a file or folder so a test can set its dates. Windows needs the
/// right to write its attributes, and FILE_FLAG_BACKUP_SEMANTICS to open a
/// folder at all.
#[cfg(test)]
fn for_dates(path: &Path) -> fs::File {
    let mut options = fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
        };
        options
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    #[cfg(not(windows))]
    options.read(true);
    options.open(path).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[cfg(unix)]
    #[test]
    fn long_output_does_not_stall_a_command() {
        // More than a pipe holds, which stalled the command until the limit.
        let out = run_for(
            Command::new("/bin/sh").args(["-c", "yes | head -c 300000"]),
            Duration::from_secs(5),
        );
        assert_eq!(out.map(|o| o.len()), Some(300_000));
    }

    #[test]
    fn only_build_tools_tags_mark_build_caches() {
        let dir = std::env::temp_dir().join(format!("bd-tag-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(build_tag(&dir));
        let tag = |text: &str| {
            fs::write(dir.join("CACHEDIR.TAG"), text).unwrap();
            build_tag(&dir)
        };
        assert!(tag(
            "Signature: 8a477f597d28d172789f06886806bc55\n# created by cargo.\n"
        ));
        assert!(!tag(
            "Signature: 8a477f597d28d172789f06886806bc55\n# created by restic\n"
        ));
        assert!(!tag("Signature: 8a477f597d28d172789f06886806bc55\n"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn stale_emulator_locks_are_not_running() {
        let avd = std::env::temp_dir().join(format!("bd-avd-{}/phone.avd", std::process::id()));
        fs::create_dir_all(&avd).unwrap();
        assert!(!emulator_running(&avd));
        // Left by a crash: the pid is ours now, and we aren't an emulator.
        let lock = avd.join("hardware-qemu.ini.lock");
        fs::write(&lock, format!("{}\0", std::process::id())).unwrap();
        fs::write(avd.join("multiinstance.lock"), "").unwrap();
        assert!(!emulator_running(&avd));
        fs::remove_dir_all(avd.parent().unwrap()).unwrap();
    }

    #[cfg(unix)]
    fn link_dir(target: &Path, link: &Path) {
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    /// A junction, which any user can make on Windows. Symlinks need
    /// Developer Mode.
    #[cfg(windows)]
    fn link_dir(target: &Path, link: &Path) {
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }

    #[test]
    fn clearing_stays_inside_home() {
        let root = std::env::temp_dir().join(format!("bd-guard-{}", std::process::id()));
        let (home, outside) = (root.join("home"), root.join("outside"));
        let cache = home.join(".cache");
        fs::create_dir_all(cache.join("tool")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(cache.join("tool/blob"), "x").unwrap();
        fs::write(outside.join("keep"), "x").unwrap();
        // A link inside a cache, a cache folder that is a link, and a path
        // outside home: none may reach `outside`.
        link_dir(&outside, &cache.join("link"));
        link_dir(&outside, &home.join("linked"));

        let guard = Guard::new(&home).unwrap();
        let progress = Progress::default();
        let clear = Clear {
            guard: &guard,
            progress: &progress,
            freed: &|_| {},
            trashed: &|_| {},
            kept: &Mutex::default(),
            left_out: &[],
        };
        run(
            &How::Contents(
                vec![(cache.clone(), 0), (home.join("linked"), 0)],
                Vec::new(),
            ),
            &clear,
        );
        run(&How::Paths(vec![(outside.clone(), 0)]), &clear);
        run(&How::Paths(vec![(home.join("linked/keep"), 0)]), &clear);
        run(&How::Paths(vec![(cache.join("../../outside"), 0)]), &clear);

        assert!(!cache.join("tool").exists());
        assert!(fs::symlink_metadata(cache.join("link")).is_err());
        assert!(outside.join("keep").exists());
        assert!(Guard::new(Path::new("/")).is_none());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn finds_project_caches_but_not_your_files() {
        let home = std::env::temp_dir().join(format!("bd-proj-{}", std::process::id()));
        let dev = home.join("Developer");
        let files = [
            "web/package.json",
            "web/dist/app.js",
            "web/node_modules/pkg/dist/x.js",
            "web/node_modules/pkg/__pycache__/x.pyc",
            "py/pyproject.toml",
            "py/src/__pycache__/m.pyc",
            "py/.mypy_cache/CACHEDIR.TAG",
            "py/.tox/x",
            "notes/dist/mine.txt",
            "tagged/tool-cache/CACHEDIR.TAG",
            "shipped/package.json",
            "shipped/build/out.js",
            "api/api.csproj",
            "api/bin/api.dll",
            "game/ProjectSettings/ProjectVersion.txt",
            "game/Library/x",
            "open/ProjectSettings/ProjectVersion.txt",
            "open/Library/x",
            "open/Temp/UnityLockfile",
            "infra/main.tf",
            "infra/.terraform/x",
            "notes/Library/mine.txt",
        ];
        for f in files {
            let path = dev.join(f);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        let git = |args: &[&str]| {
            let ok = Command::new("git")
                .arg("-C")
                .arg(dev.join("shipped"))
                .args(args)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok);
        };
        git(&["init", "-q"]);
        git(&["add", "build/out.js"]);

        let tree = crate::tree::Tree::scan(&home, &Progress::default());
        let index = tree.index();
        let projects = [dev.clone()];
        let names = |mut found: Vec<(PathBuf, u64)>| {
            found.sort();
            found
                .into_iter()
                .map(|(p, _)| p.strip_prefix(&dev).unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();

        let python = search_projects(&index, &projects, |name, _| PYTHON_CACHES.contains(&name));
        assert_eq!(
            names(python),
            paths(&["py/.mypy_cache", "py/.tox", "py/src/__pycache__"])
        );
        let tagged = search_projects(&index, &projects, |name, build| {
            build && !PYTHON_CACHES.contains(&name)
        });
        assert_eq!(names(tagged), paths(&["tagged/tool-cache"]));
        let builds: Vec<_> = search_projects(&index, &projects, |name, _| BUILT.contains(&name))
            .into_iter()
            .filter(|(p, _)| built_output(p))
            .collect();
        // Not Unity's Library while the editor has it open.
        assert_eq!(
            names(builds),
            paths(&["api/bin", "game/Library", "infra/.terraform", "web/dist"])
        );
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn old_files_go_and_kept_ones_stay() {
        let home = std::env::temp_dir().join(format!("bd-old-{}", std::process::id()));
        let logs = home.join("Library/Logs");
        fs::create_dir_all(logs.join("app")).unwrap();
        fs::create_dir_all(logs.join("codex")).unwrap();
        fs::create_dir_all(logs.join("cache/com.apple.e5rt.e5bundlecache")).unwrap();
        fs::create_dir_all(logs.join("app/old")).unwrap();
        let month_ago = SystemTime::now() - Duration::from_secs(30 * 86_400);
        let age = |f: &str, times: fs::FileTimes| {
            fs::File::options()
                .write(true)
                .open(logs.join(f))
                .unwrap()
                .set_times(times)
                .unwrap();
        };
        for f in [
            "app/old.log",
            "app/old/old.log",
            "app/read.log",
            "codex/old.log",
            "cache/com.apple.e5rt.e5bundlecache/m",
        ] {
            fs::write(logs.join(f), "x").unwrap();
            let times = fs::FileTimes::new()
                .set_modified(month_ago)
                .set_accessed(month_ago);
            age(f, times);
        }
        fs::write(logs.join("app/new.log"), "x").unwrap();
        // Written long ago but still read, like a tool an app runs.
        age(
            "app/read.log",
            fs::FileTimes::new()
                .set_modified(month_ago)
                .set_accessed(SystemTime::now()),
        );
        for_dates(&logs.join("app/old"))
            .set_modified(month_ago)
            .unwrap();

        let guard = Guard::new(&home).unwrap();
        let progress = Progress::default();
        let clear = Clear {
            guard: &guard,
            progress: &progress,
            freed: &|_| {},
            trashed: &|_| {},
            kept: &Mutex::default(),
            left_out: &[],
        };
        let week = Duration::from_secs(7 * 86_400);
        run(
            &How::Old(vec![(logs.clone(), week, 0)], vec![logs.join("codex")]),
            &clear,
        );
        assert!(!logs.join("app/old.log").exists());
        assert!(!logs.join("app/old").exists());
        assert!(logs.join("app/new.log").exists());
        assert!(logs.join("app/read.log").exists());
        assert!(logs.join("codex/old.log").exists());
        // Compiled models are kept even inside something being cleared.
        run(&How::Paths(vec![(logs.join("cache"), 0)]), &clear);
        assert!(logs.join("cache/com.apple.e5rt.e5bundlecache/m").exists());
        assert!(protected_cache("com.adobe.acc.AdobeDesktopService"));
        // Spotify keeps offline songs in its cache folder.
        assert!(protected_cache("com.spotify.client"));
        assert!(protected_cache("CloudKit"));
        assert!(!protected_cache("com.tinyspeck.slackmacgap"));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn unticked_lines_are_kept() {
        let home = std::env::temp_dir().join(format!("bd-untick-{}", std::process::id()));
        let (a, b, c) = (home.join("a"), home.join("b"), home.join("c"));
        for dir in [&a, &b, &c] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("f"), "x").unwrap();
        }
        let guard = Guard::new(&home).unwrap();
        let progress = Progress::default();
        let clear = Clear {
            guard: &guard,
            progress: &progress,
            freed: &|_| {},
            trashed: &|_| {},
            kept: &Mutex::default(),
            left_out: &[b.clone(), c.clone()],
        };
        run(
            &How::Contents(vec![(a.clone(), 0), (b.clone(), 0)], Vec::new()),
            &clear,
        );
        run(&How::Paths(vec![(c.clone(), 0)]), &clear);
        assert!(!a.join("f").exists());
        assert!(b.join("f").exists());
        assert!(c.join("f").exists());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn finds_app_logs_but_not_chat_history() {
        let home = std::env::temp_dir().join(format!("bd-logs-{}", std::process::id()));
        let support = if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".config"
        };
        for dir in [
            "zed/logs",
            "MongoDB Compass/CrashReporter",
            "google-chrome/Crash Reports",
            "hexchat/logs",
            "notes/journal",
        ] {
            fs::create_dir_all(home.join(support).join(dir)).unwrap();
        }
        let mut found: Vec<_> = app_logs(&home)
            .into_iter()
            .filter_map(|(d, _)| {
                d.strip_prefix(home.join(support))
                    .ok()
                    .map(Path::to_path_buf)
            })
            // macOS's own crash reports folder.
            .filter(|d| d != Path::new("CrashReporter"))
            .collect();
        found.sort();
        let want: Vec<PathBuf> = [
            "MongoDB Compass/CrashReporter",
            "google-chrome/Crash Reports",
            "zed/logs",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(found, want);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn reads_docker_sizes() {
        assert_eq!(docker_bytes("1.25GB"), Some(1_250_000_000));
        assert_eq!(docker_bytes("512kB"), Some(512_000));
        assert_eq!(docker_bytes("0B"), Some(0));
        assert_eq!(docker_bytes("12%"), None);
    }

    #[test]
    fn items_clear_at_the_same_time() {
        let items = Arc::new(demo());
        let chosen = (0..items.len()).map(Chosen::whole).collect();
        let progress = Arc::new(Progress::default());
        let start = Instant::now();
        clean(items.clone(), chosen, progress.clone(), true);
        let mut most = 0;
        while !progress.is_done() {
            most = most.max(progress.cleaning().count_ones());
            std::thread::sleep(Duration::from_millis(5));
        }
        // One demo item takes about 0.72s; one after another would take many times that.
        assert!(
            start.elapsed() < Duration::from_millis(1500),
            "{:?}",
            start.elapsed()
        );
        assert!(most > 1);
        assert_eq!(progress.cleaning(), 0);
        assert!(items.iter().all(|i| i.left() == 0));
    }
}
