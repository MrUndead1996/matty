//! The Drafts view (PLAN §4.3): every unsent message the user left in a
//! composer, newest first, so nothing written gets lost. It replaces the
//! channel view when the sidebar's Drafts row is chosen.

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    App, AppContext as _, Context, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _,
};

use crate::style::{self, TypeStyleExt as _, metrics, scaled};
use crate::t;
use crate::ui::{
    alert_dialog::{alert_dialog, alert_dialog_action, alert_dialog_cancel},
    button::{Button, ButtonSize, ButtonVariant},
    dialog::{DialogHandle, dialog_description, dialog_popup, dialog_title},
    markdown::markdown,
    theme::UiTheme,
};

/// One unsent message, as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub channel_id: SharedString,
    pub channel_name: SharedString,
    /// A direct or group message, which the card names as "To:".
    pub direct: bool,
    /// The thread the draft replies in, when it is a reply.
    pub thread_root: Option<SharedString>,
    /// Markdown, as typed.
    pub body: SharedString,
    /// When it was last edited ("Today 10:12", "Yesterday 16:40").
    pub updated: SharedString,
}

/// The user's drafts, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftsModel {
    pub drafts: Vec<Draft>,
}

/// What the view asks the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftsEvent {
    /// Open the channel (and thread) the draft belongs to, draft in the composer.
    Open(Draft),
    /// Send the draft as it is; the view already removed it.
    Send(Draft),
    /// Throw the draft away; the view already removed it.
    Delete(Draft),
    /// Schedule the draft for `at` (ms); the view already removed it.
    Schedule { draft: Draft, at: i64 },
}

pub struct DraftsView {
    /// Its part in the window's chrome (`crate::chrome`).
    chrome: crate::chrome::PaneChrome,
    model: DraftsModel,
    /// The Scheduled tab's list, where the server allows scheduling
    /// (#220).
    scheduled: Option<gpui_kit::Entity<crate::scheduled::ScheduledView>>,
    /// The Scheduled tab is on screen.
    scheduled_tab: bool,
    /// Send and Delete ask first, as Mattermost's Drafts does.
    confirm: DialogHandle,
    confirming: Option<(Draft, Confirm)>,
    /// Schedule's time picker, made on first use, and the draft it is for.
    schedule: Option<(
        gpui_kit::Entity<crate::scheduled::ScheduleDialog>,
        gpui_kit::Subscription,
    )>,
    scheduling: Option<Draft>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirm {
    Send,
    Delete,
}

impl EventEmitter<DraftsEvent> for DraftsView {}

impl DraftsView {
    pub fn new(model: DraftsModel) -> Self {
        Self {
            chrome: Default::default(),
            model,
            scheduled: None,
            scheduled_tab: false,
            confirm: DialogHandle::new(false),
            confirming: None,
            schedule: None,
            scheduling: None,
        }
    }

    /// Adds the Scheduled tab with this list (#220).
    pub fn set_scheduled(
        &mut self,
        scheduled: gpui_kit::Entity<crate::scheduled::ScheduledView>,
        cx: &mut Context<Self>,
    ) {
        self.scheduled = Some(scheduled);
        cx.notify();
    }

    /// The Scheduled tab's list, once added.
    pub fn scheduled(&self) -> Option<&gpui_kit::Entity<crate::scheduled::ScheduledView>> {
        self.scheduled.as_ref()
    }

    /// Shows the Drafts or the Scheduled tab.
    pub fn show_scheduled(&mut self, scheduled: bool, cx: &mut Context<Self>) {
        self.scheduled_tab = scheduled;
        cx.notify();
    }

    /// The Scheduled tab, while the server allows scheduling.
    fn scheduled_tab(&self, cx: &App) -> Option<gpui_kit::Entity<crate::scheduled::ScheduledView>> {
        self.scheduled
            .clone()
            .filter(|_| crate::priority::Features::read(cx).scheduled)
    }

    pub fn model(&self) -> &DraftsModel {
        &self.model
    }

    pub fn set_model(&mut self, model: DraftsModel, cx: &mut Context<Self>) {
        self.model = model;
        cx.notify();
    }

    fn remove(&mut self, draft: &Draft, cx: &mut Context<Self>) {
        self.model.drafts.retain(|d| d != draft);
        cx.notify();
    }

    fn ask(&mut self, draft: Draft, confirm: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.confirming = Some((draft, confirm));
        self.confirm.open(window, cx);
        cx.notify();
    }

    /// Opens the time picker for `draft`, as Mattermost's "Schedule draft".
    fn pick_time(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = match &self.schedule {
            Some((dialog, _)) => dialog.clone(),
            None => {
                let dialog = cx.new(|cx| crate::scheduled::ScheduleDialog::new(window, cx));
                let subscription = cx.subscribe(
                    &dialog,
                    |this: &mut Self, _, event: &crate::scheduled::ScheduleDialogEvent, cx| {
                        let crate::scheduled::ScheduleDialogEvent::Confirm { at, .. } = event;
                        if let Some(draft) = this.scheduling.take() {
                            this.remove(&draft, cx);
                            cx.emit(DraftsEvent::Schedule { draft, at: *at });
                        }
                    },
                );
                self.schedule = Some((dialog.clone(), subscription));
                dialog
            }
        };
        self.scheduling = Some(draft);
        dialog.update(cx, |dialog, cx| dialog.open(None, None, window, cx));
        cx.notify();
    }

    fn confirmed(&mut self, cx: &mut Context<Self>) {
        let Some((draft, confirm)) = self.confirming.take() else {
            return;
        };
        self.remove(&draft, cx);
        cx.emit(match confirm {
            Confirm::Send => DraftsEvent::Send(draft),
            Confirm::Delete => DraftsEvent::Delete(draft),
        });
    }

    /// "Delete draft" or "Send message now", naming where it goes.
    fn confirm_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let (draft, confirm) = self
            .confirming
            .as_ref()
            .map_or((None, Confirm::Delete), |(draft, confirm)| {
                (Some(draft), *confirm)
            });
        let name = draft
            .map(|draft| draft.channel_name.to_string())
            .unwrap_or_default();
        let (title, text, button, variant) = match confirm {
            Confirm::Delete => (
                t!("drafts-delete-title"),
                t!("drafts-delete-text", name = name),
                t!("drafts-delete-confirm"),
                ButtonVariant::Destructive,
            ),
            Confirm::Send => (
                t!("drafts-send-title"),
                t!("drafts-send-text", name = name),
                t!("drafts-send-confirm"),
                ButtonVariant::Default,
            ),
        };
        let popup = dialog_popup("drafts.confirm.popup", title.clone(), cx)
            .child(dialog_title("drafts.confirm.title", cx).child(title))
            .child(dialog_description("drafts.confirm.description", cx).child(text))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .child(
                        alert_dialog_cancel("drafts.confirm.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("drafts-cancel")),
                    )
                    .child(
                        alert_dialog_action("drafts.confirm.ok")
                            .variant(variant)
                            .label(button),
                    ),
            );
        let view = cx.entity().downgrade();
        alert_dialog("drafts.confirm", &self.confirm, popup, window, cx).on_ok(move |_, _, cx| {
            view.update(cx, |this, cx| this.confirmed(cx)).ok();
            true
        })
    }

    /// Gives the view its part in the window's chrome.
    pub fn set_chrome(&mut self, chrome: crate::chrome::PaneChrome, cx: &mut Context<Self>) {
        if self.chrome != chrome {
            self.chrome = chrome;
            cx.notify();
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let count = self.model.drafts.len();
        let tabs = self.scheduled_tab(cx).map(|scheduled| {
            let scheduled = scheduled.read(cx).rows().len();
            let view = cx.entity().downgrade();
            crate::ui::tabs::Tabs::new("drafts.tabs")
                .aria_label(t!("drafts-tabs"))
                .selected(if self.scheduled_tab {
                    "scheduled"
                } else {
                    "drafts"
                })
                .item(crate::ui::tabs::Tab::new(
                    "drafts.tabs.drafts",
                    "drafts",
                    match count {
                        0 => t!("drafts-title"),
                        n => t!("drafts-tab-count", count = n),
                    },
                ))
                .item(crate::ui::tabs::Tab::new(
                    "drafts.tabs.scheduled",
                    "scheduled",
                    match scheduled {
                        0 => t!("drafts-scheduled"),
                        n => t!("drafts-scheduled-count", count = n),
                    },
                ))
                .on_change(move |value, _, cx| {
                    view.update(cx, |this, cx| this.show_scheduled(value == "scheduled", cx))
                        .ok();
                })
        });
        let tabbed = tabs.is_some();
        div()
            .flex_shrink_0()
            .h(scaled(&theme, metrics::HEADER_HEIGHT))
            .px(scaled(&theme, metrics::GUTTER))
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .border_b(style::hairline())
            .border_color(theme.colors.border)
            .child(
                div()
                    .type_style(style::TITLE, &theme)
                    .text_color(theme.colors.foreground)
                    .child(t!("drafts-title")),
            )
            .when(!tabbed, |header| {
                header.child(
                    div()
                        .type_style(style::META, &theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(match count {
                            0 => SharedString::default(),
                            n => t!("drafts-unsent", count = n),
                        }),
                )
            })
            .children(tabs.map(|tabs| {
                crate::chrome::exclude_from_drag(div())
                    .ml(theme.space(2.))
                    .child(tabs)
            }))
    }

    /// A card per draft: where it goes, the text as it will read, then
    /// Delete on the left and Open and Send on the right.
    fn card(
        &self,
        index: usize,
        draft: &Draft,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let channel = draft.channel_name.to_string();
        // As Mattermost's Drafts heads a card: "In:", "Thread in:", "To:".
        let place = match (draft.direct, draft.thread_root.is_some()) {
            (false, false) => t!("drafts-in", channel = channel),
            (false, true) => t!("drafts-thread-in", channel = channel),
            (true, false) => t!("drafts-to", channel = channel),
            (true, true) => t!("drafts-thread-to", channel = channel),
        };
        let action = |id: String, label: SharedString, variant: ButtonVariant| {
            Button::new(gpui_kit::ElementId::Name(id.into()))
                .variant(variant)
                .size(ButtonSize::Sm)
                .label(label)
        };
        let (open, send, delete, schedule) =
            (draft.clone(), draft.clone(), draft.clone(), draft.clone());
        let can_schedule = crate::priority::Features::read(cx).scheduled;
        div()
            .id(gpui_kit::ElementId::Name(format!("drafts.{index}").into()))
            .mx(scaled(&theme, metrics::GUTTER))
            .p(theme.space(4.))
            .rounded(theme.radius.lg)
            .border(style::hairline())
            .border_color(theme.colors.border)
            .bg(theme.colors.card)
            .flex()
            .flex_col()
            .gap(theme.space(3.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(theme.space(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme.space(1.5))
                            .child(
                                lucide(if draft.thread_root.is_some() {
                                    LucideIcon::MessageSquareReply
                                } else if draft.direct {
                                    LucideIcon::User
                                } else {
                                    LucideIcon::Hash
                                })
                                .size(scaled(&theme, metrics::ICON_SMALL))
                                .text_color(theme.colors.muted_foreground),
                            )
                            .child(
                                div()
                                    .type_style(style::UI_STRONG, &theme)
                                    .text_color(theme.colors.foreground)
                                    .child(place),
                            ),
                    )
                    .child(
                        div()
                            .type_style(style::META, &theme)
                            .text_color(theme.colors.muted_foreground)
                            .child(draft.updated.clone()),
                    ),
            )
            .child(
                div()
                    .type_style(style::BODY, &theme)
                    .text_color(theme.colors.foreground)
                    .child(markdown(
                        gpui_kit::ElementId::Name(format!("drafts.{index}.body").into()),
                        draft.body.clone(),
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt(theme.space(1.))
                    .child(
                        action(
                            format!("drafts.{index}.delete"),
                            t!("drafts-delete"),
                            ButtonVariant::Ghost,
                        )
                        .text_color(theme.colors.destructive)
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.ask(delete.clone(), Confirm::Delete, window, cx);
                            },
                        )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme.space(2.))
                            .when(can_schedule, |row| {
                                row.child(
                                    action(
                                        format!("drafts.{index}.schedule"),
                                        t!("drafts-schedule"),
                                        ButtonVariant::Ghost,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.pick_time(schedule.clone(), window, cx)
                                        },
                                    )),
                                )
                            })
                            .child(
                                action(
                                    format!("drafts.{index}.open"),
                                    t!("drafts-open"),
                                    ButtonVariant::Outline,
                                )
                                .on_click(cx.listener(
                                    move |_, _, _, cx| cx.emit(DraftsEvent::Open(open.clone())),
                                )),
                            )
                            .child(
                                action(
                                    format!("drafts.{index}.send"),
                                    t!("drafts-send"),
                                    ButtonVariant::Default,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.ask(send.clone(), Confirm::Send, window, cx);
                                    },
                                )),
                            ),
                    ),
            )
    }

    fn empty(cx: &App) -> impl IntoElement + use<> {
        style::centered_empty(
            LucideIcon::FilePenLine,
            t!("drafts-empty"),
            t!("drafts-empty-hint"),
            cx,
        )
    }
}

impl Render for DraftsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let drafts = self.model.drafts.clone();
        let root = div()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(theme.colors.background)
            .child(self.confirm_dialog(window, cx))
            .children(self.schedule.as_ref().map(|(dialog, _)| dialog.clone()))
            .child({
                let header = self.header(cx);
                crate::chrome::frame("drafts.header", self.chrome, header, window, cx)
            });
        if self.scheduled_tab
            && let Some(scheduled) = self.scheduled_tab(cx)
        {
            return root.child(scheduled);
        }
        if drafts.is_empty() {
            return root.child(Self::empty(cx));
        }
        root.child(
            div()
                .id("drafts.list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .py(theme.space(4.))
                .flex()
                .flex_col()
                .gap(theme.space(3.))
                .max_w(scaled(&theme, metrics::DRAFTS_MAX_WIDTH))
                .children(
                    drafts
                        .iter()
                        .enumerate()
                        .map(|(index, draft)| self.card(index, draft, cx)),
                ),
        )
    }
}
