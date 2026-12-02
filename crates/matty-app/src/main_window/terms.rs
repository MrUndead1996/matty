//! A licensed server's custom terms of service: until the user accepts
//! them, the workspace gives way to the terms with I Agree and I Disagree,
//! as in the official client. Disagreeing signs out. Required multi-factor
//! setup (#1284) takes the workspace's place the same way.

use std::sync::Arc;

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use matty_api::models::TermsOfService;

use super::MainWindow;
use crate::style::{self, TypeStyleExt as _};
use crate::t;
use crate::ui::{
    button::{Button, ButtonVariant},
    markdown::markdown,
    theme::UiTheme,
};

/// The terms waiting for an answer.
pub(super) struct PendingTerms {
    pub terms: Arc<TermsOfService>,
    /// The server's name, for the note after I Disagree.
    pub site: SharedString,
    /// An answer is on its way.
    pub busy: bool,
}

impl MainWindow {
    /// Takes sync's answer: terms to show, or `None` once accepted.
    pub(super) fn set_terms(
        &mut self,
        terms: Option<(Arc<TermsOfService>, SharedString)>,
        cx: &mut Context<Self>,
    ) {
        self.terms = terms.map(|(terms, site)| PendingTerms {
            terms,
            site,
            busy: false,
        });
        cx.notify();
    }

    fn answer_terms(&mut self, accepted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = &mut self.terms else {
            return;
        };
        pending.busy = true;
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::AnswerTerms {
                terms_id: pending.terms.id.clone(),
                accepted,
            });
        }
        if accepted {
            return cx.notify();
        }
        let site = pending.site.to_string();
        self.terms = None;
        self.sign_out(window, cx);
        if let Some(login) = &self.login {
            login.update(cx, |login, cx| {
                let mut model = login.model().clone();
                model.error = Some(t!("terms-rejected", site = site));
                login.set_model(model, window, cx);
            });
        }
    }

    /// The terms in place of the workspace.
    pub(super) fn terms_page(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let pending = self.terms.as_ref()?;
        let theme = UiTheme::read(cx).clone();
        let busy = pending.busy;
        Some(
            div()
                .id("terms")
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .bg(theme.colors.background)
                .child(
                    div()
                        .id("terms.scroll")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w_full()
                                .max_w(gpui_kit::px(720.))
                                .px(theme.space(6.))
                                .py(theme.space(8.))
                                .flex()
                                .flex_col()
                                .gap(theme.space(4.))
                                .child(
                                    div()
                                        .type_style(style::PAGE_TITLE, &theme)
                                        .text_color(theme.colors.foreground)
                                        .child(t!("terms-title")),
                                )
                                .child(markdown("terms.text", pending.terms.text.clone(), cx)),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .border_t_1()
                        .border_color(theme.colors.border)
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w_full()
                                .max_w(gpui_kit::px(720.))
                                .px(theme.space(6.))
                                .py(theme.space(4.))
                                .flex()
                                .gap(theme.space(2.))
                                .child(
                                    Button::new("terms.agree")
                                        .label(t!("terms-agree"))
                                        .disabled(busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.answer_terms(true, window, cx)
                                        })),
                                )
                                .child(
                                    Button::new("terms.disagree")
                                        .variant(ButtonVariant::Outline)
                                        .label(t!("terms-disagree"))
                                        .disabled(busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.answer_terms(false, window, cx)
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// In place of the workspace while the server requires multi-factor
    /// authentication the user has not set up (#1284), as the official
    /// client's setup page: set it up, or sign out.
    pub(super) fn mfa_setup_page(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = UiTheme::read(cx).clone();
        div()
            .id("mfa-setup")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.colors.background)
            .child(
                div()
                    .w_full()
                    .max_w(gpui_kit::px(440.))
                    .px(theme.space(6.))
                    .flex()
                    .flex_col()
                    .gap(theme.space(4.))
                    .child(
                        div()
                            .type_style(style::PAGE_TITLE, &theme)
                            .text_color(theme.colors.foreground)
                            .child(t!("mfa-setup-title")),
                    )
                    .child(
                        div()
                            .text_color(theme.colors.muted_foreground)
                            .child(t!("mfa-setup-text")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(theme.space(2.))
                            .child(
                                Button::new("mfa-setup.start")
                                    .label(t!("mfa-setup-start"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.security
                                            .update(cx, |view, cx| view.open_mfa_setup(window, cx))
                                    })),
                            )
                            .child(
                                Button::new("mfa-setup.sign-out")
                                    .variant(ButtonVariant::Outline)
                                    .label(t!("mfa-setup-sign-out"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.mfa_setup = false;
                                        this.sign_out(window, cx)
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}
