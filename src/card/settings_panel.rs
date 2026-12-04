//! Settings: one row per option, a label and its control.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Card, LINE, overlay};
use crate::feedback::Kind;
use crate::settings::{self, Settings};
use crate::ui::z;

impl Card {
    pub fn show_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_shown = true;
        cx.notify();
    }

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings_shown {
            return None;
        }
        let s = settings::get(cx);
        let mut rows = Vec::new();
        if cfg!(target_os = "macos") {
            rows.push(toggle("Show in menu bar", s.menu_bar, true, |s, on| {
                s.menu_bar = on
            }));
            // The app has to show somewhere, so the Dock icon can only go
            // while the menu bar icon is on.
            rows.push(toggle(
                "Hide from Dock",
                s.hide_dock,
                s.menu_bar,
                |s, on| s.hide_dock = on,
            ));
            rows.push(toggle("Open at login", s.open_at_login, true, |s, on| {
                s.open_at_login = on
            }));
        } else if cfg!(windows) {
            rows.push(toggle(
                "Show in notification area",
                s.menu_bar,
                true,
                |s, on| s.menu_bar = on,
            ));
            rows.push(toggle("Open at login", s.open_at_login, true, |s, on| {
                s.open_at_login = on
            }));
        }
        rows.push(toggle("Sound", s.sound, true, |s, on| s.sound = on));
        rows.push(toggle(
            "Share anonymous usage data",
            s.share_usage,
            true,
            |s, on| s.share_usage = on,
        ));
        rows.push(row(
            "Send feedback",
            Button::new("settings-feedback")
                .ghost()
                .small()
                .icon(IconName::ChevronRight)
                .on_click(|_, _, cx| crate::feedback::open(Kind::Feedback, cx)),
        ));
        rows.push(row(
            "Report a problem",
            Button::new("settings-problem")
                .ghost()
                .small()
                .icon(IconName::ChevronRight)
                .on_click(|_, _, cx| crate::feedback::open(Kind::Problem, cx)),
        ));

        let panel = v_flex()
            .w_full()
            .max_w(z(420.0))
            .max_h_full()
            .p_5()
            .gap_3()
            .rounded(z(12.0))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(0x1c1c1f))
            .child(
                h_flex()
                    .child(
                        div()
                            .flex_1()
                            .text_size(z(20.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child("Settings"),
                    )
                    .child(
                        Button::new("settings-close")
                            .ghost()
                            .small()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_shown = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(v_flex().children(rows));
        Some(overlay("settings").child(panel).into_any_element())
    }
}

/// A row with a switch that changes one setting.
fn toggle(
    label: &'static str,
    on: bool,
    enabled: bool,
    set: fn(&mut Settings, bool),
) -> AnyElement {
    row(
        label,
        Switch::new(label)
            .checked(on)
            .disabled(!enabled)
            .on_click(move |on, _, cx| {
                let on = *on;
                settings::update(cx, |s| set(s, on));
            }),
    )
}

fn row(label: &'static str, control: impl IntoElement) -> AnyElement {
    h_flex()
        .py_2p5()
        .gap_3()
        .border_t_1()
        .border_color(rgb(LINE))
        .child(div().flex_1().child(label))
        .child(control)
        .into_any_element()
}
