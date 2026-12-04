//! The feedback form, in its own small window. Only what the user types is
//! sent, with the anonymous device details from [`crate::analytics`].

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::analytics;
use crate::card::{BG, FG, MUTED, OK, WARN};
use crate::ui::z;

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Writing,
    Sending,
    Sent,
    Failed,
}

pub struct Feedback {
    text: Entity<TextareaState>,
    status: Status,
}

/// The open form's window, so asking again brings it forward.
#[derive(Clone, Copy)]
struct Open(AnyWindowHandle);

impl Global for Open {}

/// Opens the form, or brings the open one forward.
pub fn open(cx: &mut App) {
    if let Some(Open(handle)) = cx.try_global::<Open>().copied()
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let window = size(z(420.0), z(300.0));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(window, cx)),
        titlebar: Some(TitlebarOptions {
            title: Some("Send feedback".into()),
            // macOS: the traffic lights sit over the form, like the main window.
            appears_transparent: cfg!(target_os = "macos"),
            ..Default::default()
        }),
        app_id: Some("beautifuldisk".into()),
        is_resizable: false,
        ..Default::default()
    };
    if let Ok((handle, _)) = open_window(options, cx, |window, cx| {
        cx.new(|cx| Feedback::new(window, cx))
    }) {
        cx.set_global(Open(handle));
        cx.activate(true);
    }
}

impl Feedback {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("What's working, what isn't, what's missing")
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        cx.observe(&text, |this: &mut Self, text, cx| {
            // Typing after a send starts a new message. The send empties
            // the field, which also lands here, so wait for text.
            if this.status == Status::Sent && !text.read(cx).value().is_empty() {
                this.status = Status::Writing;
            }
            cx.notify();
        })
        .detach();
        Feedback {
            text,
            status: Status::Writing,
        }
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let message = self.text.read(cx).value().trim().to_string();
        if message.is_empty() || self.status == Status::Sending {
            return;
        }
        self.status = Status::Sending;
        cx.spawn(async move |this, cx| {
            let sent = cx
                .background_executor()
                .spawn(async move { analytics::send_feedback(&message) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.status = if sent { Status::Sent } else { Status::Failed };
                if sent {
                    this.text
                        .update(cx, |text, cx| text.set_value("", window, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Feedback {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let available = analytics::available();
        let empty = self.text.read(cx).value().trim().is_empty();
        let note = if !available {
            Some(("Feedback isn't available in this build.", MUTED))
        } else {
            match self.status {
                Status::Sent => Some(("Sent. Thank you!", OK)),
                Status::Failed => {
                    Some(("Couldn't send. Check your connection and try again.", WARN))
                }
                Status::Writing | Status::Sending => None,
            }
        };
        v_flex()
            .key_context("Feedback")
            .on_action(|_: &crate::Dismiss, window, _| window.remove_window())
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .text_size(z(13.0))
            .px_5()
            // Room for the traffic lights on macOS.
            .pt(if cfg!(target_os = "macos") {
                z(36.0)
            } else {
                z(20.0)
            })
            .pb_5()
            .gap_3()
            .child(
                div()
                    .text_size(z(20.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Send feedback"),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Textarea::new(&self.text).h_full().disabled(!available)),
            )
            .child(
                h_flex()
                    .gap_3()
                    .justify_between()
                    .child(div().flex_1().min_w_0().children(
                        note.map(|(text, color)| div().text_color(rgb(color)).child(text)),
                    ))
                    .child(
                        Button::new("send-feedback")
                            .primary()
                            .small()
                            .label("Send")
                            .loading(self.status == Status::Sending)
                            .disabled(!available || empty || self.status == Status::Sending)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(cx);
                                cx.notify();
                            })),
                    ),
            )
    }
}
