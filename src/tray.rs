//! Windows: the notification area icon and its menu, like the macOS menu
//! bar icon. A left click opens the window; a right click shows the menu.

use std::cell::RefCell;

use gpui_kit::{App, AsyncApp};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::settings::{self, Settings};

#[derive(Clone, Copy)]
enum Command {
    Open,
    Rescan,
    Settings,
    Feedback,
    Problem,
    Tray,
    OpenAtLogin,
    Sound,
    Quit,
}

/// Menu items carry their command's index here as their id.
const COMMANDS: [Command; 9] = [
    Command::Open,
    Command::Rescan,
    Command::Settings,
    Command::Feedback,
    Command::Problem,
    Command::Tray,
    Command::OpenAtLogin,
    Command::Sound,
    Command::Quit,
];

thread_local! {
    static ICON: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    static APP: RefCell<Option<AsyncApp>> = const { RefCell::new(None) };
}

/// Runs `command` on the next turn of the app's loop. The icon's events
/// arrive inside its window procedure, possibly while the app is busy, so
/// they never touch it directly.
fn post(command: Command) {
    APP.with_borrow(|app| {
        if let Some(app) = app {
            app.spawn(async move |cx| cx.update(|cx| run(command, cx)))
                .detach();
        }
    });
}

fn run(command: Command, cx: &mut App) {
    match command {
        Command::Open => crate::show_window(cx),
        Command::Rescan => {
            crate::show_window(cx);
            crate::rescan(cx);
        }
        Command::Settings => {
            crate::show_window(cx);
            crate::show_settings(cx);
        }
        Command::Feedback => crate::feedback::open(crate::feedback::Kind::Feedback, cx),
        Command::Problem => crate::feedback::open(crate::feedback::Kind::Problem, cx),
        Command::Tray => {
            settings::update(cx, |s| s.menu_bar = !s.menu_bar);
            // Without the icon, a hidden window would have no way back.
            if !settings::get(cx).menu_bar {
                crate::show_window(cx);
            }
        }
        Command::OpenAtLogin => settings::update(cx, |s| s.open_at_login = !s.open_at_login),
        Command::Sound => settings::update(cx, |s| s.sound = !s.sound),
        Command::Quit => cx.quit(),
    }
}

/// Shows, hides or refreshes the icon to match `settings`.
pub fn update(settings: Settings, cx: &mut App) {
    APP.with_borrow_mut(|app| {
        if app.is_none() {
            *app = Some(cx.to_async());
            // Both handlers run on this thread, from the icon's window.
            TrayIconEvent::set_event_handler(Some(|event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    post(Command::Open);
                }
            }));
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(|event: MenuEvent| {
                let command = event.id.as_ref().parse::<usize>().ok();
                if let Some(&command) = command.and_then(|i| COMMANDS.get(i)) {
                    post(command);
                }
            })));
        }
    });
    ICON.with_borrow_mut(|slot| {
        if !settings.menu_bar {
            // Dropping it removes it.
            slot.take();
            return;
        }
        let menu = Box::new(menu(settings));
        if let Some(icon) = slot {
            icon.set_menu(Some(menu));
            return;
        }
        // The exe's own icon, embedded by build.rs. A cross build has none,
        // and the icon still works, blank.
        let builder = TrayIconBuilder::new()
            .with_tooltip("Beautiful Disk")
            .with_menu(menu)
            .with_menu_on_left_click(false);
        let builder = match Icon::from_resource(1, None) {
            Ok(image) => builder.with_icon(image),
            Err(_) => builder,
        };
        match builder.build() {
            Ok(icon) => *slot = Some(icon),
            Err(err) => eprintln!("could not add the notification area icon: {err}"),
        }
    });
}

fn menu(settings: Settings) -> Menu {
    let menu = Menu::new();
    let id = |command: Command| (command as usize).to_string();
    let item = |command, title: &str| MenuItem::with_id(id(command), title, true, None);
    let check =
        |command, title: &str, on| CheckMenuItem::with_id(id(command), title, true, on, None);
    let separator = PredefinedMenuItem::separator;
    let added = menu.append_items(&[
        &item(Command::Open, "Open Beautiful Disk"),
        &item(Command::Rescan, "Rescan"),
        &separator(),
        &item(Command::Settings, "Settings…"),
        &item(Command::Feedback, "Send Feedback…"),
        &item(Command::Problem, "Report a Problem…"),
        &separator(),
        &check(
            Command::Tray,
            "Show in Notification Area",
            settings.menu_bar,
        ),
        &check(
            Command::OpenAtLogin,
            "Open at Login",
            settings.open_at_login,
        ),
        &check(Command::Sound, "Sound", settings.sound),
        &separator(),
        &item(Command::Quit, "Quit Beautiful Disk"),
    ]);
    if let Err(err) = added {
        eprintln!("could not build the notification area menu: {err}");
    }
    menu
}
