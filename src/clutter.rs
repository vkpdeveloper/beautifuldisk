//! Developer clutter: caches, build output, agent worktrees, simulators and
//! old backups, found from the scanned tree and cleared on request.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use dither_gpui::dither_core::Tone;
use gpui_kit::Image;
use rayon::prelude::*;

mod apps;
mod leftovers;

use crate::access;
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
    /// Sample data for `--demo`.
    Demo,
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
        let parent = Path::new(&first.what).parent();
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
                        1 => "Everything inside but 1 folder listed elsewhere".into(),
                        n => format!("Everything inside but {n} folders listed elsewhere"),
                    };
                    one(d.display().to_string(), how, *b, vec![d.clone()])
                })
                .collect(),
            How::Old(dirs, _) => dirs
                .iter()
                .filter(|(d, _, _)| d.is_dir())
                .map(|(d, age, b)| {
                    let how = format!("Files older than {} days", age.as_secs() / 86_400);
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
            How::Demo => vec![one(
                format!("~/demo/{}", self.name),
                "Sample data, nothing is deleted".into(),
                self.left(),
                Vec::new(),
            )],
        }
    }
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
        &[
            ".npm/_cacache",
            ".npm/_npx",
            ".npm/_logs",
            ".npm/_prebuilds",
        ],
        25.0,
        Source::Logo(Logo::Npm),
        Pick::Dev,
    ),
    spec(
        "Yarn cache",
        AGAIN,
        &["Library/Caches/Yarn", ".cache/yarn"],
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
        "uv cache",
        AGAIN,
        &[".cache/uv"],
        300.0,
        Source::Logo(Logo::Uv),
        Pick::Dev,
    ),
    spec(
        "pip cache",
        AGAIN,
        &["Library/Caches/pip", ".cache/pip"],
        55.0,
        Source::Logo(Logo::Python),
        Pick::Dev,
    ),
    spec(
        "Homebrew downloads",
        AGAIN,
        &["Library/Caches/Homebrew", ".cache/Homebrew"],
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
        &["Library/Caches/ms-playwright", ".cache/ms-playwright"],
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
        &["Library/Caches/Firefox", ".cache/mozilla"],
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
        &["Library/Caches/deno", ".cache/deno"],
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
        ],
        240.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "Dart and Flutter packages",
        AGAIN,
        &[".pub-cache/hosted", ".pub-cache/git"],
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
        ],
        30.0,
        Source::File,
        Pick::Dev,
    ),
    spec(
        "node-gyp headers",
        AGAIN,
        &[".cache/node-gyp", "Library/Caches/node-gyp", ".node-gyp"],
        95.0,
        Source::Logo(Logo::Node),
        Pick::Dev,
    ),
    spec(
        "Test browsers",
        "Cypress and Puppeteer. Downloaded again when needed.",
        &[
            ".cache/Cypress",
            "Library/Caches/Cypress",
            ".cache/puppeteer",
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
        ],
        230.0,
        Source::Logo(Logo::Python),
        Pick::Dev,
    ),
    spec(
        "TypeScript types",
        "Types your editor downloaded. Downloaded again when needed.",
        &["Library/Caches/typescript", ".cache/typescript"],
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
        &[".nuget/packages"],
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
        &["Library/Caches/Coursier", ".cache/coursier"],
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
        &[".cache/vcpkg/archives", "Library/Caches/vcpkg"],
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
        &[".cache/node/corepack", "Library/Caches/node/corepack"],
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
    spec(
        "CLI caches",
        "AWS, Kubernetes, Docker Buildx and Oh My Zsh. Rebuilt when needed.",
        &[
            ".aws/cli/cache",
            ".kube/cache",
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
        &[".cache/huggingface"],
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
/// in a process's command line.
struct OpenApp {
    name: &'static str,
    /// The items it owns.
    items: &'static [&'static str],
    processes: &'static [&'static str],
}

const OPEN_APPS: &[OpenApp] = &[
    OpenApp {
        name: "Steam",
        items: &["Steam caches"],
        processes: &["Steam.app/", "ubuntu12_32/steam", "steamwebhelper"],
    },
    OpenApp {
        name: "Messages",
        items: &["Messages previews"],
        processes: &["Messages.app/"],
    },
    OpenApp {
        name: "Chrome",
        items: &["Chrome cache", "Chrome AI models"],
        processes: &["Google Chrome.app/", "/opt/google/chrome/", "/chromium"],
    },
    OpenApp {
        name: "Arc",
        items: &["Arc cache"],
        processes: &["Arc.app/"],
    },
    OpenApp {
        name: "Brave",
        items: &["Brave cache"],
        processes: &["Brave Browser.app/", "/brave"],
    },
    OpenApp {
        name: "Firefox",
        items: &["Firefox cache"],
        processes: &["Firefox.app/", "/firefox"],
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
        processes: &["Zed.app/", "zed-editor"],
    },
    OpenApp {
        name: "Neovim",
        items: &["Neovim plugins"],
        processes: &["nvim"],
    },
    OpenApp {
        name: "VS Code",
        items: &["VS Code caches"],
        processes: &[
            "Visual Studio Code.app/",
            "/usr/share/code/",
            "/opt/visual-studio-code/",
        ],
    },
];

impl OpenApp {
    fn open(&self) -> bool {
        self.processes.iter().any(|p| {
            Command::new("/usr/bin/pgrep")
                .args(["-f", p])
                .output()
                .is_ok_and(|o| o.status.success())
        })
    }
}

/// Caches that break something when deleted: licenses, text recognition,
/// audio, HomeKit, System Settings, or an endless rewrite loop. App caches
/// leaves them alone, and so does this app's own data.
fn protected_cache(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "beautifuldisk",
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
/// Claude Code worktrees and stray backups.
const PROJECTS: &[&str] = &["Developer", "Projects", "Documents", "Desktop", "Downloads"];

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
    ".vscode",
    ".dotnet",
    ".azure",
    "scoop",
];

/// The category the scan counted `path` under: its deepest root's.
fn category_of(roots: &[(PathBuf, Category)], path: &Path) -> Category {
    roots
        .iter()
        .filter(|(root, _)| path.starts_with(root))
        .max_by_key(|(root, _)| root.components().count())
        .map_or(Category::System, |(_, category)| *category)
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
        let sized: Vec<(PathBuf, u64)> = paths.iter().map(|p| (p.clone(), index.size(p))).collect();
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
            how: How::Contents(sized, Vec::new()),
        });
    }

    // Everything else in the user cache folder, minus what the specs above cover.
    let caches = home.join(if cfg!(target_os = "macos") {
        "Library/Caches"
    } else if cfg!(windows) {
        "AppData/Local/Temp"
    } else {
        ".cache"
    });
    // One folder each, so any can be left out when clearing.
    let rest: Vec<_> = index
        .subdirs(&caches)
        .into_iter()
        .filter(|(child, _)| {
            !claimed.iter().any(|c| c.starts_with(child))
                && !child
                    .file_name()
                    .is_some_and(|n| protected_cache(&n.to_string_lossy()))
        })
        .collect();
    let (app_caches_name, app_caches_detail) = if cfg!(windows) {
        (
            "Temporary files",
            "Files apps left in Temp. Ones in use are kept.",
        )
    } else {
        ("App caches", "Apps rebuild these when they need them.")
    };
    found.push(Found {
        name: app_caches_name.into(),
        detail: app_caches_detail.into(),
        hue: 30.0,
        icon: Source::File,
        icon_file: Some(caches.clone()),
        category: Category::Caches,
        pick: Pick::On,
        bytes: rest.iter().map(|(_, b)| b).sum(),
        how: How::Contents(rest, Vec::new()),
    });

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
            || matches!(
                name,
                b".dart_tool" | b".zig-cache" | b"zig-out" | b".terragrunt-cache" | b".gradle"
            )
    })
    .into_iter()
    .filter(|(p, _)| {
        let name = p.file_name().map(|n| n.as_encoded_bytes());
        !name.is_some_and(|n| PYTHON_CACHES.contains(&n) || WEB_CACHES.contains(&n))
    });
    let swift = find(&|name, _| name == b".build")
        .into_iter()
        .filter(|(p, _)| p.with_file_name("Package.swift").exists());
    let other: Vec<_> = other.into_iter().chain(swift).collect();
    found.push(Found {
        name: "Other build caches".into(),
        detail: format!(
            "{}: Dart, Zig, Swift, Gradle and tool caches. {REBUILT}",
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
    let builds: Vec<_> = find(&|name, _| matches!(name, b"dist" | b"build" | b"Pods"))
        .into_par_iter()
        .filter(|(p, _)| built_output(p))
        .collect();
    found.push(Found {
        name: "Project build folders".into(),
        detail: format!(
            "{}: dist, build and Pods that git doesn't track. {REBUILT}",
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

    let venvs = outside_worktrees(index.search(&projects, |name, _, _| name == b".venv"));
    found.push(Found {
        name: "Python environments".into(),
        detail: format!(
            "{}. Reinstalled from your project's requirements.",
            count(venvs.len(), ".venv folder", ".venv folders")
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
            "{}. Running ones are kept.",
            count(devices.len(), "device", "devices")
        ),
        hue: 225.0,
        icon: SIMULATOR,
        icon_file: None,
        category: Category::Developer,
        pick: Pick::On,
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
        installers(&home.join("Downloads"))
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
            app: OPEN_APPS
                .iter()
                .find(|a| a.items.contains(&f.name.as_str())),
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
    } else if cfg!(windows) {
        vec![
            (home.join("AppData/Local/CrashDumps"), 30 * DAY),
            (
                home.join("AppData/Local/Microsoft/Windows/WER"),
                30 * DAY,
            ),
        ]
    } else {
        Vec::new()
    };
    let homes: &[&str] = if cfg!(target_os = "macos") {
        &["Library/Application Support"]
    } else if cfg!(windows) {
        &["AppData/Local", "AppData/Roaming"]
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

/// Whether `dir` (a dist, build or Pods folder) is a project's build output:
/// beside the file that builds it, and not tracked by git.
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
    let beside = if dir.file_name() == Some("Pods".as_ref()) {
        parent.join("Podfile").exists()
    } else {
        PROJECT_FILES.iter().any(|f| parent.join(f).exists())
    };
    if !beside {
        return false;
    }
    // Any tracked file inside means someone committed it.
    let tracked = Command::new("git")
        .arg("-C")
        .arg(parent)
        .args(["ls-files", "--"])
        .arg(dir)
        .output()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false);
    !tracked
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

/// Bytes the filesystem allocates for `path`, like `st_blocks * 512`.
#[cfg(unix)]
fn alloc(path: &Path, md: &fs::Metadata) -> u64 {
    let _ = path;
    md.blocks() * 512
}

#[cfg(windows)]
fn alloc(path: &Path, md: &fs::Metadata) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == u32::MAX && high == u32::MAX {
        return md.len();
    }
    ((high as u64) << 32) | low as u64
}

/// What clearing charges against `path`: allocated bytes split between hard
/// links, like the scan counts them.
fn charged(path: &Path, md: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    let nlink = md.nlink().max(1);
    // Windows has no cheap per-file link count; like the scan, each link
    // counts its full size.
    #[cfg(windows)]
    let nlink = 1u64;
    alloc(path, md) / nlink
}

/// The device `path` is on, so clearing never crosses disks.
#[cfg(unix)]
fn dev_of(_path: &Path, md: &fs::Metadata) -> u64 {
    md.dev()
}

#[cfg(windows)]
fn dev_of(path: &Path, _md: &fs::Metadata) -> u64 {
    crate::winmeta::volume_serial(path)
}

/// The owner id `Guard` compares against. Windows has no uid; everything
/// under home belongs to the user, and the device check still applies.
#[cfg(unix)]
fn owner_of(md: &fs::Metadata) -> u32 {
    md.uid()
}

#[cfg(windows)]
fn owner_of(_md: &fs::Metadata) -> u32 {
    u32::MAX
}

/// The user id [`Guard`] stores; `u32::MAX` on Windows, matching
/// [`owner_of`]'s answer for every file.
#[cfg(unix)]
fn self_uid() -> u32 {
    unsafe { libc::geteuid() }
}

#[cfg(windows)]
fn self_uid() -> u32 {
    u32::MAX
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
    let status = Command::new("git")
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
                ".appx",
            ]
            .iter()
            .any(|ext| name.ends_with(ext))
        })
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            md.is_file().then(|| {
                let path = e.path();
                let bytes = alloc(&path, &md);
                (path, bytes)
            })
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
        std::thread::scope(|scope| {
            for chosen in chosen {
                let i = chosen.item;
                let (item, progress) = (&items[i], &*progress);
                scope.spawn(move || {
                    progress.set_cleaning(i, true);
                    let freed = |bytes: u64| {
                        let _ = item
                            .left
                            .fetch_update(Relaxed, Relaxed, |v| Some(v.saturating_sub(bytes)));
                        progress.remove(item.category, bytes);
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
                    progress.set_cleaning(i, false);
                });
            }
        });
        progress.finish_cleaning();
    });
}

/// What clearing may touch. Every deletion goes through `check`, so a
/// wrong path, a symlink or a mounted disk can never reach system files.
struct Guard {
    home: PathBuf,
    uid: u32,
}

impl Guard {
    /// None when clearing would be unsafe: running as root, or no real home.
    fn new(home: &Path) -> Option<Guard> {
        let uid = self_uid();
        #[cfg(unix)]
        if uid == 0 {
            return None;
        }
        if !home.is_absolute() || home.parent().is_none() || !home.is_dir() {
            return None;
        }
        Some(Guard {
            home: home.to_path_buf(),
            uid,
        })
    }

    /// The disk `path` is on, if it may be deleted: below the home folder,
    /// reached without a symlinked folder on the way, and owned by the user.
    fn check(&self, path: &Path) -> Option<u64> {
        let below = path.strip_prefix(&self.home).ok()?;
        if below.as_os_str().is_empty() || below.components().any(|c| c.as_os_str() == "..") {
            return None;
        }
        let mut folder = self.home.clone();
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
        (owner_of(&md) == self.uid).then(|| dev_of(path, &md))
    }
}

/// Everything a clearing worker needs.
struct Clear<'a> {
    guard: &'a Guard,
    progress: &'a Progress,
    freed: &'a (dyn Fn(u64) + Sync),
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
}

/// Whether an emulator has `avd` open. A running emulator writes its pid
/// into hardware-qemu.ini.lock, but a crash leaves the file behind, so the
/// pid must still be an emulator.
fn emulator_running(avd: &Path) -> bool {
    let Ok(lock) = fs::read_to_string(avd.join("hardware-qemu.ini.lock")) else {
        return false;
    };
    let Ok(pid) = lock.trim_end_matches('\0').trim().parse::<u32>() else {
        return false;
    };
    running_pid(pid, "qemu") || running_pid(pid, "emulator")
}

/// Whether process `pid`'s image name contains `needle`.
#[cfg(unix)]
fn running_pid(pid: u32, needle: &str) -> bool {
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(needle))
}

/// tasklist's CSV line for `pid`, like `"qemu-system-x86_64.exe","1234",…`.
#[cfg(windows)]
fn running_pid(pid: u32, needle: &str) -> bool {
    Command::new("tasklist")
        .args([
            "/FI",
            &format!("PID eq {pid}"),
            "/FO",
            "CSV",
            "/NH",
        ])
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(&needle.to_lowercase())
        })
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
                let removed = Command::new("git")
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
            let booted = Command::new("xcrun")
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
                let deleted = Command::new("xcrun")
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
            let ok = Command::new(docker)
                .args(*args)
                .output()
                .is_ok_and(|o| o.status.success());
            if ok {
                freed(*bytes);
            }
        }
        How::System(command, dirs) => {
            let size = || dirs.iter().map(|d| dir_size(d)).sum::<u64>();
            let before = size();
            progress.show(&dirs[0]);
            let ran = Command::new(PKEXEC)
                .args(*command)
                .output()
                .is_ok_and(|o| o.status.success());
            if ran {
                freed(before.saturating_sub(size()));
            }
        }
        How::Demo => {}
    }
}

const PKEXEC: &str = "/usr/bin/pkexec";

/// Package managers' download caches outside home. Each package manager
/// empties its own, so clearing never deletes system files itself.
fn system_caches() -> Vec<Found> {
    if cfg!(any(target_os = "macos", windows)) || !Path::new(PKEXEC).exists() {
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
        return charged(path, &md);
    }
    fs::read_dir(path).map_or(0, |entries| {
        entries.flatten().map(|e| dir_size(&e.path())).sum()
    })
}

/// Docker's build cache and unused images, as `docker system df` reports
/// them. Volumes and containers are never touched.
fn docker() -> Vec<Found> {
    let Some(docker) = crate::docker::find() else {
        return Vec::new();
    };
    let Some(out) = run_for(
        Command::new(&docker).args(["system", "df", "--format", "{{.Type}}\t{{.Reclaimable}}"]),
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
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait().ok()? {
            if !status.success() {
                return None;
            }
            let mut out = String::new();
            std::io::Read::read_to_string(child.stdout.as_mut()?, &mut out).ok()?;
            return Some(out);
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
    if dev_of(path, &md) != dev
        || owner_of(&md) != clear.guard.uid
        || path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains(E5RT))
    {
        return;
    }
    if !md.is_dir() {
        clear.progress.show(path);
        if fs::remove_file(path).is_ok() {
            // Same share-per-link counting as the scan.
            (clear.freed)(charged(path, &md));
        }
        return;
    }
    // Go's module cache is read-only on Unix; Windows marks some caches
    // read-only too. Entries can't go until the folder is writable again.
    #[cfg(unix)]
    if md.mode() & 0o700 != 0o700 {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(md.mode() | 0o700));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if md.file_attributes() & 0x1 != 0 {
            // FILE_ATTRIBUTE_READONLY
            let mut permissions = md.permissions();
            permissions.set_readonly(false);
            let _ = fs::set_permissions(path, permissions);
        }
    }
    if let Ok(entries) = fs::read_dir(path) {
        let children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.par_iter().for_each(|p| remove_all(p, dev, clear));
    }
    let _ = fs::remove_dir(path);
}

/// Deletes files under `dir` last changed before `cutoff`, and folders that
/// leaves empty. Keeps `dir` itself and anything in `skip`. Same rules as
/// [`remove_all`]: no symlinks, no other disks, only the user's files.
fn remove_old(dir: &Path, dev: u64, cutoff: SystemTime, skip: &[PathBuf], clear: &Clear) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(md) = fs::symlink_metadata(&path) else {
            continue;
        };
        if skip.contains(&path)
            || dev_of(&path, &md) != dev
            || owner_of(&md) != clear.guard.uid
            || entry.file_name().to_string_lossy().contains(E5RT)
        {
            continue;
        }
        if md.is_dir() {
            remove_old(&path, dev, cutoff, skip, clear);
            // Only succeeds once nothing is left in it.
            let _ = fs::remove_dir(&path);
        } else if md.modified().is_ok_and(|m| m < cutoff) {
            clear.progress.show(&path);
            if fs::remove_file(&path).is_ok() {
                (clear.freed)(charged(&path, &md));
            }
        }
    }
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
            Ok(md) if md.modified().is_ok_and(|m| m < cutoff) => charged(&p, &md),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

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

    // Symlinks need privileges Windows doesn't grant by default.
    #[cfg(unix)]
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
        std::os::unix::fs::symlink(&outside, cache.join("link")).unwrap();
        std::os::unix::fs::symlink(&outside, home.join("linked")).unwrap();

        let guard = Guard::new(&home).unwrap();
        let progress = Progress::default();
        let clear = Clear {
            guard: &guard,
            progress: &progress,
            freed: &|_| {},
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
        let builds: Vec<_> = search_projects(&index, &projects, |name, _| {
            matches!(name, b"dist" | b"build")
        })
        .into_iter()
        .filter(|(p, _)| built_output(p))
        .collect();
        assert_eq!(names(builds), paths(&["web/dist"]));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn old_files_go_and_kept_ones_stay() {
        let home = std::env::temp_dir().join(format!("bd-old-{}", std::process::id()));
        let logs = home.join("Library/Logs");
        fs::create_dir_all(logs.join("app")).unwrap();
        fs::create_dir_all(logs.join("codex")).unwrap();
        fs::create_dir_all(logs.join("cache/com.apple.e5rt.e5bundlecache")).unwrap();
        let month_ago = SystemTime::now() - Duration::from_secs(30 * 86_400);
        for f in [
            "app/old.log",
            "codex/old.log",
            "cache/com.apple.e5rt.e5bundlecache/m",
        ] {
            fs::write(logs.join(f), "x").unwrap();
            fs::File::options()
                .write(true)
                .open(logs.join(f))
                .unwrap()
                .set_modified(month_ago)
                .unwrap();
        }
        fs::write(logs.join("app/new.log"), "x").unwrap();

        let guard = Guard::new(&home).unwrap();
        let progress = Progress::default();
        let clear = Clear {
            guard: &guard,
            progress: &progress,
            freed: &|_| {},
            kept: &Mutex::default(),
            left_out: &[],
        };
        let week = Duration::from_secs(7 * 86_400);
        run(
            &How::Old(vec![(logs.clone(), week, 0)], vec![logs.join("codex")]),
            &clear,
        );
        assert!(!logs.join("app/old.log").exists());
        assert!(logs.join("app/new.log").exists());
        assert!(logs.join("codex/old.log").exists());
        // Compiled models are kept even inside something being cleared.
        run(&How::Paths(vec![(logs.join("cache"), 0)]), &clear);
        assert!(logs.join("cache/com.apple.e5rt.e5bundlecache/m").exists());
        assert!(protected_cache("com.adobe.acc.AdobeDesktopService"));
        assert!(!protected_cache("com.spotify.client"));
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

    // The fixture paths are the Unix layouts.
    #[cfg(unix)]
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
