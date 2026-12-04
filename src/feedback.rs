//! The feedback survey's forms: "Send feedback" and "Report a problem" in
//! their own small windows, opened only by the user, and the one-time
//! rating prompt after the first clear. Answers go to PostHog as survey
//! responses, with the anonymous device details from [`crate::analytics`].

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::analytics::{self, Response};
use crate::card::{BG, FG, LINE, MUTED, OK, WARN};
use crate::ui::z;

const RATING_QUESTION: &str = "How likely are you to recommend Beautiful Disk?";

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The rating and what to improve, in a window.
    Feedback,
    /// Only a description of the problem, in a window.
    Problem,
    /// The rating, then what to improve, inline in the main window once.
    Prompt,
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Writing,
    Sending,
    Sent,
    Failed,
}

pub struct Feedback {
    kind: Kind,
    rating: Option<u8>,
    text: Entity<TextareaState>,
    status: Status,
    /// Whether the form was answered or turned down, so letting it go
    /// isn't counted as a dismissal too.
    done: bool,
    /// The prompt, turned down with "Not now".
    closed: bool,
}

/// The open form windows, so asking again brings one forward.
#[derive(Default)]
struct Open(Vec<(Kind, AnyWindowHandle)>);

impl Global for Open {}

/// Opens a form window, or brings the open one forward.
pub fn open(kind: Kind, cx: &mut App) {
    let open = cx.try_global::<Open>().map(|open| open.0.clone());
    if let Some((_, handle)) = open
        .unwrap_or_default()
        .into_iter()
        .find(|(open, _)| *open == kind)
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let (title, height) = match kind {
        Kind::Problem => ("Report a problem", 300.0),
        _ => ("Send feedback", 380.0),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(z(460.0), z(height)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            // macOS: the traffic lights sit over the form, like the main window.
            appears_transparent: cfg!(target_os = "macos"),
            ..Default::default()
        }),
        app_id: Some("beautifuldisk".into()),
        is_resizable: false,
        ..Default::default()
    };
    if let Ok((handle, _)) = open_window(options, cx, |window, cx| {
        cx.new(|cx| Feedback::new(kind, window, cx))
    }) {
        let open = &mut cx.default_global::<Open>().0;
        open.retain(|(open, _)| *open != kind);
        open.push((kind, handle));
        cx.activate(true);
    }
}

/// Whether to ask for a rating after a clear: once ever, and only in
/// builds that can send it, with usage data on.
pub fn prompt_due() -> bool {
    analytics::available() && analytics::sharing() && !analytics::survey_asked()
}

/// The one-time rating prompt, marked as asked as soon as it exists.
pub fn prompt<V>(window: &mut Window, cx: &mut Context<V>) -> Entity<Feedback> {
    analytics::mark_survey_asked();
    cx.new(|cx| Feedback::new(Kind::Prompt, window, cx))
}

impl Feedback {
    fn new(kind: Kind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = match kind {
            Kind::Problem => "Describe the problem",
            Kind::Feedback | Kind::Prompt => "What can we do to improve it?",
        };
        let text = cx.new(|cx| TextareaState::new(window, cx).placeholder(placeholder));
        // The prompt shows up uninvited, so it doesn't take the keyboard.
        if kind != Kind::Prompt {
            text.update(cx, |text, cx| text.focus(window, cx));
        }
        cx.observe(&text, |this: &mut Self, text, cx| {
            // Typing after a send starts a new message. The send empties
            // the field, which also lands here, so wait for text.
            if this.status == Status::Sent && !text.read(cx).value().is_empty() {
                this.status = Status::Writing;
            }
            cx.notify();
        })
        .detach();
        analytics::survey_shown();
        cx.on_release(|this, _| {
            if !this.done {
                analytics::survey_dismissed();
            }
        })
        .detach();
        Feedback {
            kind,
            rating: None,
            text,
            status: Status::Writing,
            done: false,
            closed: false,
        }
    }

    /// Picks a rating, or clears it when picked again: it's optional.
    fn rate(&mut self, rating: u8) {
        self.rating = (self.rating != Some(rating)).then_some(rating);
        if self.status == Status::Sent {
            self.status = Status::Writing;
        }
    }

    fn response(&self, cx: &App) -> Response {
        let text = self.text.read(cx).value().trim().to_string();
        match self.kind {
            Kind::Problem => Response {
                problem: text,
                ..Default::default()
            },
            Kind::Feedback | Kind::Prompt => Response {
                rating: self.rating,
                improve: text,
                ..Default::default()
            },
        }
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let response = self.response(cx);
        if response.is_empty() || self.status == Status::Sending {
            return;
        }
        self.status = Status::Sending;
        cx.spawn(async move |this, cx| {
            let sent = cx
                .background_executor()
                .spawn(async move { analytics::send_survey(&response) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.status = if sent { Status::Sent } else { Status::Failed };
                if sent {
                    this.done = true;
                    this.rating = None;
                    this.text
                        .update(cx, |text, cx| text.set_value("", window, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn not_now(&mut self) {
        self.done = true;
        self.closed = true;
        analytics::survey_dismissed();
    }

    /// The rating buttons, the lowest to the highest score.
    fn ratings(&self, available: bool, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex().gap_1().children(analytics::RATINGS.map(|n| {
            let button = Button::new(("rating", n as usize))
                .small()
                // Even widths that shrink to fit, padding included.
                .flex_1()
                .min_w_0()
                .px_0()
                .label(n.to_string())
                .disabled(!available)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rate(n);
                    cx.notify();
                }));
            if self.rating == Some(n) {
                button.primary()
            } else {
                button.outline()
            }
        }))
    }

    /// The note on how sending went, and the Send button.
    fn footer(&self, available: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.response(cx).is_empty();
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
        h_flex()
            .gap_3()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .children(note.map(|(text, color)| div().text_color(rgb(color)).child(text))),
            )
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
            )
    }

    /// Inline in the main window, under the cleared results.
    fn render_prompt(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.closed {
            return div().into_any_element();
        }
        let panel = v_flex()
            .gap_3()
            .p_4()
            .rounded(z(10.0))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(0x1c1c1f));
        if self.done {
            return panel
                .child(
                    h_flex()
                        .gap_1p5()
                        .child(Icon::new(IconName::Check).size_3p5().text_color(rgb(OK)))
                        .child("Sent. Thank you!"),
                )
                .into_any_element();
        }
        panel
            .child(
                h_flex()
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(RATING_QUESTION))
                    .child(
                        Button::new("not-now")
                            .ghost()
                            .small()
                            .label("Not now")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.not_now();
                                cx.notify();
                            })),
                    ),
            )
            .child(self.ratings(true, cx))
            .when(self.rating.is_some(), |panel| {
                panel
                    .child(div().h(z(72.0)).child(Textarea::new(&self.text).h_full()))
                    .child(self.footer(true, cx))
            })
            .into_any_element()
    }
}

impl Render for Feedback {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.kind == Kind::Prompt {
            return self.render_prompt(cx);
        }
        let available = analytics::available();
        let title = match self.kind {
            Kind::Problem => "Report a problem",
            Kind::Feedback | Kind::Prompt => "Send feedback",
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
                    .child(title),
            )
            .when(self.kind == Kind::Feedback, |form| {
                form.child(RATING_QUESTION)
                    .child(self.ratings(available, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Textarea::new(&self.text).h_full().disabled(!available)),
            )
            .child(self.footer(available, cx))
            .into_any_element()
    }
}
