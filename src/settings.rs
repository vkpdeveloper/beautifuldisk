//! The app's settings: sound, on macOS the menu bar icon, the Dock icon
//! and opening at login, and on Windows the notification area icon (the
//! same `menu_bar` setting) and opening at login. Every change goes through [`update`], which keeps
//! the app visible somewhere, saves it and applies it.

use std::fs;
use std::path::PathBuf;

use gpui_kit::{App, Global};

use crate::{analytics, disk};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub menu_bar: bool,
    pub hide_dock: bool,
    /// macOS keeps this one, in Login Items, and Windows in the Run key, so
    /// it is read from there and never saved here.
    pub open_at_login: bool,
    pub sound: bool,
    /// Anonymous usage data for [`crate::analytics`]. Feedback goes either way.
    pub share_usage: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            menu_bar: true,
            hide_dock: false,
            open_at_login: false,
            sound: true,
            share_usage: true,
        }
    }
}

impl Global for Settings {}

impl Settings {
    /// The app must show in the Dock or the menu bar, never neither, so the
    /// Dock icon stays while the menu bar icon is off.
    fn visible(mut self) -> Self {
        if !self.menu_bar {
            self.hide_dock = false;
        }
        self
    }

    /// Lines like `sound=off`. Unknown or missing keys keep their default.
    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let on = value.trim() == "on";
            match key.trim() {
                "menu-bar" => settings.menu_bar = on,
                "hide-dock" => settings.hide_dock = on,
                "sound" => settings.sound = on,
                "usage-data" => settings.share_usage = on,
                _ => {}
            }
        }
        settings.visible()
    }

    fn text(&self) -> String {
        let on = |v: bool| if v { "on" } else { "off" };
        format!(
            "menu-bar={}\nhide-dock={}\nsound={}\nusage-data={}\n",
            on(self.menu_bar),
            on(self.hide_dock),
            on(self.sound),
            on(self.share_usage)
        )
    }

    /// Every setting, as person properties for usage analytics.
    pub fn person(&self) -> analytics::Props {
        let mut props = analytics::props! {
            "sound" => self.sound,
            "share_usage" => self.share_usage,
        };
        if cfg!(target_os = "macos") {
            props.extend(analytics::props! {
                "menu_bar_icon" => self.menu_bar,
                "hide_from_dock" => self.hide_dock,
                "open_at_login" => self.open_at_login,
            });
        } else if cfg!(windows) {
            props.extend(analytics::props! {
                "menu_bar_icon" => self.menu_bar,
                "open_at_login" => self.open_at_login,
            });
        }
        props
    }
}

/// The saved settings, with opening at login as the system has it.
pub fn load() -> Settings {
    let mut settings = fs::read_to_string(path())
        .map(|text| Settings::parse(&text))
        .unwrap_or_default();
    settings.open_at_login = login::enabled();
    settings
}

pub fn get(cx: &App) -> Settings {
    *cx.global::<Settings>()
}

/// Makes the settings current at launch. The Dock policy is set before
/// launch instead, so a hidden Dock icon never flashes.
pub fn init(settings: Settings, cx: &mut App) {
    cx.set_global(settings);
    crate::sound::set_enabled(settings.sound);
    #[cfg(target_os = "macos")]
    crate::menubar::update(settings, cx);
    #[cfg(windows)]
    crate::tray::update(settings, cx);
}

/// Changes the settings, saves them and applies them right away.
pub fn update(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let old = get(cx);
    let mut new = old;
    change(&mut new);
    let mut new = new.visible();
    if new.open_at_login != old.open_at_login {
        // What macOS ended up with: an unbundled build can't be a login item.
        new.open_at_login = login::set(new.open_at_login);
    }
    if new != old {
        let path = path();
        let written =
            fs::create_dir_all(path.parent().unwrap()).and_then(|_| fs::write(&path, new.text()));
        if let Err(err) = written {
            eprintln!("could not save settings: {err}");
        }
    }
    cx.set_global(new);
    crate::sound::set_enabled(new.sound);
    // Turned off, this sends nothing; turned on, it records the change.
    analytics::set_sharing(new.share_usage);
    if new != old {
        analytics::set_person(new.person());
    }
    #[cfg(target_os = "macos")]
    {
        if new.hide_dock != old.hide_dock {
            cx.set_activation_policy(dock_policy(new));
            // The policy change deactivates the app; keep the window in front.
            cx.activate(true);
        }
        crate::menubar::update(new, cx);
    }
    #[cfg(windows)]
    crate::tray::update(new, cx);
    cx.refresh_windows();
}

#[cfg(target_os = "macos")]
pub fn dock_policy(settings: Settings) -> gpui_kit::ActivationPolicy {
    if settings.hide_dock {
        gpui_kit::ActivationPolicy::Accessory
    } else {
        gpui_kit::ActivationPolicy::Regular
    }
}

fn path() -> PathBuf {
    let home = disk::home();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/beautifuldisk/settings")
    } else if cfg!(windows) {
        home.join(r"AppData\Local\beautifuldisk\settings")
    } else {
        home.join(".config/beautifuldisk/settings")
    }
}

/// The app as a login item, through `SMAppService` (macOS 13 and later).
#[cfg(target_os = "macos")]
mod login {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};

    /// Only `Beautiful Disk.app` can be a login item. Run from `cargo run`,
    /// macOS would add the bare build output instead.
    fn bundled() -> bool {
        objc2_foundation::NSBundle::mainBundle()
            .bundleIdentifier()
            .is_some()
    }

    pub fn enabled() -> bool {
        if !bundled() {
            return false;
        }
        // SAFETY: plain ServiceManagement calls with no arguments to uphold.
        let status = unsafe { SMAppService::mainAppService().status() };
        status == SMAppServiceStatus::Enabled || status == SMAppServiceStatus::RequiresApproval
    }

    /// Adds or removes the login item and returns whether it is on now.
    pub fn set(on: bool) -> bool {
        if !bundled() {
            eprintln!("open at login needs the bundled app");
            return false;
        }
        // SAFETY: as above.
        unsafe {
            let service = SMAppService::mainAppService();
            let done = if on {
                service.registerAndReturnError()
            } else {
                service.unregisterAndReturnError()
            };
            if let Err(err) = done {
                eprintln!("could not change the login item: {err}");
            }
            // Turned off in System Settings before: the user has to allow it there.
            if service.status() == SMAppServiceStatus::RequiresApproval {
                SMAppService::openSystemSettingsLoginItems();
            }
        }
        enabled()
    }

    /// Whether macOS opened the app as a login item. Only meaningful while
    /// the app finishes launching, when the launch event is current.
    pub fn launched_at_login() -> bool {
        use objc2_foundation::NSAppleEventManager;
        /// `keyAEPropData` and `keyAELaunchedAsLogInItem`.
        const PROP_DATA: u32 = u32::from_be_bytes(*b"prdt");
        const LOGIN_ITEM: u32 = u32::from_be_bytes(*b"lgit");
        NSAppleEventManager::sharedAppleEventManager()
            .currentAppleEvent()
            .and_then(|event| event.paramDescriptorForKeyword(PROP_DATA))
            .is_some_and(|data| data.enumCodeValue() == LOGIN_ITEM)
    }
}

#[cfg(windows)]
use crate::win::login;

#[cfg(target_os = "linux")]
mod login {
    pub fn enabled() -> bool {
        false
    }

    pub fn set(_on: bool) -> bool {
        false
    }
}

#[cfg(any(target_os = "macos", windows))]
pub use login::launched_at_login;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_keep_defaults() {
        let settings = Settings::parse("sound=off\n");
        assert!(!settings.sound);
        assert!(settings.menu_bar);
        assert!(!settings.hide_dock);
        assert!(settings.share_usage);
    }

    #[test]
    fn round_trips() {
        let settings = Settings {
            menu_bar: true,
            hide_dock: true,
            open_at_login: false,
            sound: false,
            share_usage: false,
        };
        assert_eq!(Settings::parse(&settings.text()), settings);
    }

    #[test]
    fn dock_comes_back_without_the_menu_bar_icon() {
        let saved = Settings::parse("menu-bar=off\nhide-dock=on\n");
        assert!(!saved.hide_dock);
    }
}
