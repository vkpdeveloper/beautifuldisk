// A windowed app on Windows, without a console. Debug builds keep theirs
// for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

/// What the system calls its trash, for UI copy, as a literal for `concat!`.
#[cfg(not(windows))]
macro_rules! trash {
    () => {
        "Trash"
    };
}
#[cfg(windows)]
macro_rules! trash {
    () => {
        "Recycle Bin"
    };
}

mod access;
mod analytics;
mod bar;
mod bulk;
mod card;
mod clutter;
mod disk;
mod docker;
mod feedback;
mod files;
#[cfg(target_os = "macos")]
mod fsevents;
#[cfg(target_os = "macos")]
mod grant;
mod history;
#[cfg(target_os = "macos")]
mod mac_window;
#[cfg(target_os = "macos")]
mod menubar;
mod mosaic;
mod pixel_text;
mod settings;
mod uninstall;
mod update;
#[cfg(windows)]
mod win;
/// Linux and Windows have no change journal this reads, so every scan is
/// full.
#[cfg(not(target_os = "macos"))]
mod fsevents {
    pub struct Change {
        pub path: std::path::PathBuf,
        pub recursive: bool,
    }

    pub fn current_id() -> u64 {
        0
    }

    pub fn changes_since(_since: u64, _roots: &[std::path::PathBuf]) -> Option<Vec<Change>> {
        None
    }
}
mod icons;
mod sound;
#[cfg(windows)]
mod tray;
mod tree;
mod treemap;
mod ui;

use std::borrow::Cow;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

actions!(
    beautifuldisk,
    [
        Quit,
        CloseWindow,
        CheckForUpdates,
        ShowSettings,
        SendFeedback,
        ReportProblem,
        Dismiss,
        ZoomIn,
        ZoomOut,
        ZoomReset
    ]
);

assets::icon_assets!(
    ExtraIcons,
    [RefreshCw, LayoutGrid, ArrowDown, Container, Check, Settings]
);

/// The app's own two-layer icons from `assets/icons`, served as
/// `icons/<name>.base.svg` and `icons/<name>.accent.svg`.
macro_rules! duo_icons {
    ($($name:literal),* $(,)?) => {
        &[$(
            (concat!("icons/", $name, ".base.svg"), include_bytes!(concat!("../assets/icons/", $name, ".base.svg"))),
            (concat!("icons/", $name, ".accent.svg"), include_bytes!(concat!("../assets/icons/", $name, ".accent.svg"))),
        )*]
    };
}

const DUO_ICONS: &[(&str, &[u8])] = duo_icons!(
    "apps",
    "developer",
    "photos",
    "movies",
    "documents",
    "music",
    "system",
    "caches",
    "trash",
    "desktop",
    "downloads",
    "full-disk",
);

/// Component icons plus the handful this app uses.
struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = DUO_ICONS.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.extend(
            DUO_ICONS
                .iter()
                .filter(|(p, _)| p.starts_with(path))
                .map(|(p, _)| SharedString::from(*p)),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

/// The app's typeface. Numbers in tiles stay in Menlo.
pub const FONT: &str = "Figtree";

fn main() {
    // A second launch shows the first copy's window instead.
    #[cfg(windows)]
    if !win::first_instance() {
        return;
    }
    // `--demo` plays a scripted scan and clean with sample data and deletes nothing.
    // `--autoplay` is the demo playing itself: it hovers a few items, then clears.
    let autoplay = std::env::args().any(|arg| arg == "--autoplay");
    let demo = autoplay || std::env::args().any(|arg| arg == "--demo");
    // Where to put an autoplay window ("x,y"), so a recording can keep it
    // clear of the pointer.
    let at = std::env::var("BEAUTIFULDISK_AT")
        .ok()
        .filter(|_| autoplay)
        .and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
        });
    let saved = settings::load();
    // The demo is for recordings, not real use.
    if !demo {
        analytics::init(saved.share_usage);
    }
    let app = application().with_assets(AppAssets);
    // Without a Dock icon from the start, so it never flashes there. GPUI
    // calls this headless on macOS; windows still open as usual.
    #[cfg(target_os = "macos")]
    let app = if saved.hide_dock {
        app.with_windowing(WindowingRequest::Headless)
    } else {
        app
    };
    // The Dock icon clicked, or the app opened again, while the window is
    // hidden.
    app.on_reopen(show_window);
    app.run(move |cx| {
        // Read while the launch event is still current.
        #[cfg(any(target_os = "macos", windows))]
        let at_login = !demo && settings::launched_at_login();
        #[cfg(target_os = "linux")]
        let at_login = false;
        let quiet = saved.menu_bar && at_login;
        init(cx);
        // A launch that waits hidden in the menu bar counts once the user
        // opens the window, in show_window.
        if quiet {
            cx.set_global(OpenedAtLogin);
        } else {
            analytics::app_opened(saved.person(), at_login);
        }
        // Quitting waits briefly for queued events to go.
        cx.on_app_quit(|_| {
            analytics::flush();
            async {}
        })
        .detach();
        Theme::change(ThemeMode::Dark, None, cx);
        // Figtree from Google Fonts, bundled so it looks the same everywhere.
        let fonts = [
            include_bytes!("../assets/fonts/Figtree-Regular.ttf").as_slice(),
            include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
            include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
            include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
        ];
        let _ = cx
            .text_system()
            .add_fonts(fonts.into_iter().map(Cow::Borrowed).collect());
        Theme::global_mut(cx).font_family = FONT.into();
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("cmd-,", ShowSettings, None),
            KeyBinding::new("escape", Dismiss, Some("Card")),
            // The feedback window closes on its own, without quitting.
            KeyBinding::new("escape", Dismiss, Some("Feedback")),
            KeyBinding::new("secondary-w", Dismiss, Some("Feedback")),
            // "secondary" is Cmd on macOS and Ctrl on Linux.
            KeyBinding::new("secondary-=", ZoomIn, None),
            KeyBinding::new("secondary-+", ZoomIn, None),
            KeyBinding::new("secondary--", ZoomOut, None),
            KeyBinding::new("secondary-0", ZoomReset, None),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        // Deferred: these can come from inside the window, which is busy
        // until the action is handled.
        cx.on_action(|_: &CloseWindow, cx| {
            cx.defer(|cx| {
                if let Some(handle) = main_window(cx) {
                    let _ = handle.update(cx, |_, window, cx| {
                        if close_window(window, cx) {
                            window.remove_window();
                        }
                    });
                }
            })
        });
        cx.on_action(|_: &ShowSettings, cx| {
            cx.defer(|cx| {
                show_window(cx);
                show_settings(cx);
            })
        });
        cx.on_action(|_: &SendFeedback, cx| feedback::open(feedback::Kind::Feedback, cx));
        cx.on_action(|_: &ReportProblem, cx| feedback::open(feedback::Kind::Problem, cx));
        cx.on_action(|_: &ZoomIn, cx| ui::change(ui::Change::In, cx));
        cx.on_action(|_: &ZoomOut, cx| ui::change(ui::Change::Out, cx));
        cx.on_action(|_: &ZoomReset, cx| ui::change(ui::Change::Reset, cx));
        #[cfg(target_os = "macos")]
        {
            cx.on_action(|_: &CheckForUpdates, _| update::check());
            cx.set_menus([Menu::new("Beautiful Disk").items([
                MenuItem::action("Settings…", ShowSettings),
                MenuItem::action("Check for Updates…", CheckForUpdates),
                MenuItem::action("Send Feedback…", SendFeedback),
                MenuItem::action("Report a Problem…", ReportProblem),
                MenuItem::separator(),
                MenuItem::action("Quit Beautiful Disk", Quit),
            ])]);
            if !demo {
                update::start();
            }
        }
        settings::init(saved, cx);

        let screen = cx
            .primary_display()
            .map_or(size(px(1440.0), px(900.0)), |d| d.bounds().size);
        ui::set(ui::initial(screen), cx);
        let window = ui::window_size(screen);
        let options = WindowOptions {
            window_bounds: Some(match at {
                Some((x, y)) => WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), window)),
                None => WindowBounds::centered(window, cx),
            }),
            // macOS: no title bar, just the traffic lights inside the card.
            // Linux and Windows: the system's title bar, and the title in
            // the taskbar and app switcher.
            titlebar: Some(TitlebarOptions {
                title: Some("Beautiful Disk".into()),
                appears_transparent: cfg!(target_os = "macos"),
                traffic_light_position: Some(ui::traffic_lights()),
            }),
            // Matches beautifuldisk.desktop, so Linux docks show its icon.
            app_id: Some("beautifuldisk".into()),
            is_resizable: false,
            // Opened at login with the menu bar icon on: wait there, scanning.
            show: !quiet,
            focus: !quiet,
            ..Default::default()
        };
        let (window, card) = open_window(options, cx, |window, cx| {
            window.on_window_should_close(cx, close_window);
            #[cfg(target_os = "macos")]
            mac_window::allow_full_screen(window);
            cx.new(|cx| card::Card::new(demo, autoplay, cx))
        })
        .expect("failed to open window");
        if quiet {
            // Its scan runs with nobody looking.
            card.update(cx, |card, _| card.scan_background = true);
        }
        cx.set_global(MainWindow { window, card });
        if !quiet {
            cx.activate(true);
        }
    });
}

struct MainWindow {
    window: AnyWindowHandle,
    card: Entity<card::Card>,
}

impl Global for MainWindow {}

fn main_window(cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<MainWindow>().map(|w| w.window)
}

fn main_card(cx: &App) -> Option<Entity<card::Card>> {
    cx.try_global::<MainWindow>().map(|w| w.card.clone())
}

/// Closing the window, by its close button or Cmd-W. With the menu bar
/// (or notification area) icon on, the app stays there and the window only
/// hides, keeping the scan for next time. Otherwise the app quits. Returns
/// whether the window may close.
fn close_window(window: &mut Window, cx: &mut App) -> bool {
    #[cfg(target_os = "macos")]
    if settings::get(cx).menu_bar {
        mac_window::hide(window);
        return false;
    }
    #[cfg(windows)]
    if settings::get(cx).menu_bar {
        win::hide(window);
        return false;
    }
    let _ = window;
    cx.quit();
    true
}

/// Launched at login into the menu bar, and the window not opened yet.
struct OpenedAtLogin;

impl Global for OpenedAtLogin {}

/// Brings the window to the front, showing it again if it was hidden.
pub fn show_window(cx: &mut App) {
    if cx.has_global::<OpenedAtLogin>() {
        cx.remove_global::<OpenedAtLogin>();
        analytics::app_opened(settings::get(cx).person(), true);
    }
    if let Some(handle) = main_window(cx) {
        let _ = handle.update(cx, |_, window, _| {
            // GPUI only focuses a window that is showing.
            #[cfg(windows)]
            win::show(window);
            window.activate_window();
        });
    }
    cx.activate(true);
}

pub fn rescan(cx: &mut App) {
    if let Some(card) = main_card(cx) {
        card.update(cx, |card, cx| card.rescan(cx));
    }
}

pub fn show_settings(cx: &mut App) {
    if let Some(card) = main_card(cx) {
        card.update(cx, |card, cx| card.show_settings(cx));
    }
}
