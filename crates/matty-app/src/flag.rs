//! "Quarantine for Review": reports a message to the team's content
//! reviewers with one of the admin's reasons and a comment, as the
//! official client asks on servers with content flagging.

use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};

use crate::t;
use crate::ui::{
    button::{Button, ButtonVariant},
    dialog::{DialogHandle, dialog_description, dialog_title},
    field::Field,
    input::{InputEvent, Textarea, TextareaState},
    select::{Select, SelectEvent, SelectItem, SelectState},
    theme::UiTheme,
};

/// The message the user wants to report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagTarget {
    pub post: SharedString,
    pub author: SharedString,
    pub body: SharedString,
}

/// The report the user confirmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagEvent {
    pub post: SharedString,
    pub reason: String,
    pub comment: String,
}

/// What stops the report from going.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Missing {
    reason: bool,
    comment: bool,
}

fn missing(reason: Option<&str>, comment: &str, comment_required: bool) -> Missing {
    Missing {
        reason: reason.is_none_or(str::is_empty),
        comment: comment_required && comment.trim().is_empty(),
    }
}

/// The dialog's body; the window wraps it in `dialog`.
pub struct FlagView {
    reason: Entity<SelectState>,
    comment: Entity<TextareaState>,
    handle: DialogHandle,
    target: Option<FlagTarget>,
    comment_required: bool,
    /// Shown once the user tried to send without them.
    missing: Missing,
    tried: bool,
    _subscriptions: [gpui_kit::Subscription; 2],
}

impl EventEmitter<FlagEvent> for FlagView {}

impl FlagView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let reason = cx.new(|cx| SelectState::new(Vec::new(), window, cx));
        let comment = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(t!("flag-comment-placeholder"))
                .rows(4)
        });
        let subscription = cx.subscribe(&reason, |this, _, SelectEvent::Change(_), cx| {
            this.check(cx)
        });
        Self {
            reason,
            comment: comment.clone(),
            handle: DialogHandle::new(false),
            target: None,
            comment_required: false,
            missing: Missing::default(),
            tried: false,
            _subscriptions: [
                subscription,
                cx.subscribe(&comment, |this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) && this.tried {
                        this.check(cx);
                    }
                }),
            ],
        }
    }

    /// The dialog's open state, for the window's `dialog` wrapper.
    pub fn handle(&self) -> &DialogHandle {
        &self.handle
    }

    /// Opens the dialog for `target`, with the server's reasons and no
    /// reason picked.
    pub fn open(
        &mut self,
        target: FlagTarget,
        config: Arc<matty_api::models::FlagConfig>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.target = Some(target);
        self.comment_required = config.reporter_comment_required;
        self.missing = Missing::default();
        self.tried = false;
        self.reason.update(cx, |reason, cx| {
            reason.set_items(
                config
                    .reasons
                    .iter()
                    .map(|reason| SelectItem::new(reason.clone(), reason.clone())),
                cx,
            );
            reason.set_value(None, window, cx);
        });
        self.comment
            .update(cx, |comment, cx| comment.set_value("", window, cx));
        self.handle.open(window, cx);
        cx.notify();
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        let reason = self.reason.read(cx).value().map(|value| value.to_string());
        let comment = self.comment.read(cx).value().to_string();
        self.missing = missing(reason.as_deref(), &comment, self.comment_required);
        cx.notify();
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tried = true;
        self.check(cx);
        if self.missing != Missing::default() {
            return;
        }
        let Some(target) = self.target.take() else {
            return;
        };
        let reason = self
            .reason
            .read(cx)
            .value()
            .map(|value| value.to_string())
            .unwrap_or_default();
        let comment = self.comment.read(cx).value().trim().to_owned();
        self.handle.close(window, cx);
        cx.emit(FlagEvent {
            post: target.post,
            reason,
            comment,
        });
    }
}

impl Render for FlagView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let shown = if self.tried {
            self.missing
        } else {
            Missing::default()
        };
        let preview = self.target.as_ref().map(|target| {
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child(t!("flag-preview")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.space(0.5))
                        .p(theme.space(3.))
                        .rounded(theme.radius.md)
                        .border_1()
                        .border_color(theme.colors.border)
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(target.author.clone()),
                        )
                        .child(div().text_sm().line_clamp(4).child(target.body.clone())),
                )
        });
        let mut reason = Field::from_control(
            "flag.reason",
            Select::new(&self.reason).placeholder(t!("flag-reason-placeholder")),
        )
        .label(t!("flag-reason"))
        .required(true);
        if shown.reason {
            reason = reason.error(t!("flag-reason-missing"));
        }
        let mut comment = Field::from_control(
            "flag.comment",
            Textarea::new(&self.comment).bg(theme.colors.popover.blend(theme.control().background)),
        )
        .label(if self.comment_required {
            t!("flag-comment-required")
        } else {
            t!("flag-comment-optional")
        });
        if shown.comment {
            comment = comment.error(t!("flag-comment-missing"));
        }
        div()
            .flex()
            .flex_col()
            .gap(theme.space(3.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(dialog_title("flag.title", cx).child(t!("flag-title")))
                    .child(
                        dialog_description("flag.description", cx).child(t!("flag-description")),
                    ),
            )
            .children(preview)
            .child(reason)
            .child(comment)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(1.))
                    .child(
                        Button::new("flag.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("forward-cancel"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.handle.close(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("flag.send")
                            .label(t!("flag-send"))
                            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_needs_a_reason_and_maybe_a_comment() {
        assert_eq!(
            missing(None, "", false),
            Missing {
                reason: true,
                comment: false
            }
        );
        assert_eq!(missing(Some("Spam"), "", false), Missing::default());
        assert!(missing(Some("Spam"), "  ", true).comment);
        assert_eq!(missing(Some("Spam"), "Ads", true), Missing::default());
    }
}
