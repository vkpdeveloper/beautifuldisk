//! macOS: the menu bar icon and its menu.

use std::cell::RefCell;

use gpui_kit::{App, AsyncApp};
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::NSString;

use crate::feedback::Kind;
use crate::settings::{self, Settings};

#[derive(Clone, Copy)]
enum Command {
    Open,
    Rescan,
    Settings,
    Feedback,
    Problem,
    MenuBar,
    HideDock,
    OpenAtLogin,
    Sound,
    Quit,
}

/// Menu items carry their command as a tag, its index here.
const COMMANDS: [Command; 10] = [
    Command::Open,
    Command::Rescan,
    Command::Settings,
    Command::Feedback,
    Command::Problem,
    Command::MenuBar,
    Command::HideDock,
    Command::OpenAtLogin,
    Command::Sound,
    Command::Quit,
];

struct StatusItem {
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
    app: AsyncApp,
}

thread_local! {
    static ITEM: RefCell<Option<StatusItem>> = const { RefCell::new(None) };
}

define_class!(
    /// Receives the menu's clicks.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BeautifulDiskMenuTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(run:))]
        fn run(&self, sender: &NSMenuItem) {
            let command = usize::try_from(sender.tag())
                .ok()
                .and_then(|i| COMMANDS.get(i).copied());
            // Cloned out first: running a command rebuilds the menu, which
            // needs `ITEM` again.
            let app = ITEM.with_borrow(|item| item.as_ref().map(|item| item.app.clone()));
            if let (Some(command), Some(app)) = (command, app) {
                app.update(|cx| run(command, cx));
            }
        }
    }
);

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
        Command::Feedback => crate::feedback::open(Kind::Feedback, cx),
        Command::Problem => crate::feedback::open(Kind::Problem, cx),
        Command::MenuBar => settings::update(cx, |s| s.menu_bar = !s.menu_bar),
        Command::HideDock => settings::update(cx, |s| s.hide_dock = !s.hide_dock),
        Command::OpenAtLogin => settings::update(cx, |s| s.open_at_login = !s.open_at_login),
        Command::Sound => settings::update(cx, |s| s.sound = !s.sound),
        Command::Quit => cx.quit(),
    }
}

/// Shows, hides or refreshes the icon to match `settings`.
pub fn update(settings: Settings, cx: &mut App) {
    let mtm = MainThreadMarker::new().expect("menu bar icon off the main thread");
    ITEM.with_borrow_mut(|slot| {
        if !settings.menu_bar {
            if let Some(old) = slot.take() {
                NSStatusBar::systemStatusBar().removeStatusItem(&old.item);
            }
            return;
        }
        let status = slot.get_or_insert_with(|| {
            let item =
                NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
            // A template image takes the menu bar's color, light or dark.
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("internaldrive"),
                Some(&NSString::from_str("Beautiful Disk")),
            );
            if let (Some(button), Some(image)) = (item.button(mtm), image) {
                image.setTemplate(true);
                button.setImage(Some(&image));
            }
            let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
            StatusItem {
                item,
                target,
                app: cx.to_async(),
            }
        });
        status
            .item
            .setMenu(Some(&menu(settings, &status.target, mtm)));
    });
}

fn menu(settings: Settings, target: &Target, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    let add = |title: &str, command: Command, checked: Option<bool>| {
        // SAFETY: `run:` is defined on `Target`, which the item keeps as its target.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(run:)),
                &NSString::new(),
            )
        };
        // SAFETY: the target outlives the menu: both live in `ITEM`.
        unsafe { item.setTarget(Some(target)) };
        item.setTag(command as isize);
        if let Some(on) = checked {
            item.setState(if on {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
        menu.addItem(&item);
    };
    let separator = || menu.addItem(&NSMenuItem::separatorItem(mtm));
    add("Open Beautiful Disk", Command::Open, None);
    add("Rescan", Command::Rescan, None);
    separator();
    add("Settings…", Command::Settings, None);
    add("Send Feedback…", Command::Feedback, None);
    add("Report a Problem…", Command::Problem, None);
    separator();
    add(
        "Show in Menu Bar",
        Command::MenuBar,
        Some(settings.menu_bar),
    );
    add(
        "Hide from Dock",
        Command::HideDock,
        Some(settings.hide_dock),
    );
    add(
        "Open at Login",
        Command::OpenAtLogin,
        Some(settings.open_at_login),
    );
    add("Sound", Command::Sound, Some(settings.sound));
    separator();
    add("Quit Beautiful Disk", Command::Quit, None);
    menu
}
