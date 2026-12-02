//! The channel composer's message priority and scheduling (#220); see
//! [`crate::priority`] and [`crate::scheduled`].

use gpui_kit::{AnyElement, AppContext as _, Context, Entity, SharedString, Window};

use super::{ChannelEvent, ChannelView};
use crate::attachments::{PostFile, SendGate};
use crate::priority::{Choice, Features};
use crate::scheduled::{ScheduleDialog, ScheduleDialogEvent};

/// The schedule dialog for a channel composer, already wired to it.
pub(super) fn schedule_dialog(
    window: &mut Window,
    cx: &mut Context<ChannelView>,
) -> (Entity<ScheduleDialog>, gpui_kit::Subscription) {
    let dialog = cx.new(|cx| ScheduleDialog::new(window, cx));
    let subscription = cx.subscribe_in(
        &dialog,
        window,
        |this: &mut ChannelView, _, event: &ScheduleDialogEvent, window, cx| {
            let ScheduleDialogEvent::Confirm { at, .. } = event;
            this.schedule(*at, window, cx);
        },
    );
    (dialog, subscription)
}

/// The dialog behind "Remind me → Custom…" (#1021): its pick sets the
/// reminder for the post it was opened on.
pub(super) fn remind_dialog(
    window: &mut Window,
    cx: &mut Context<ChannelView>,
) -> (Entity<ScheduleDialog>, gpui_kit::Subscription) {
    let dialog = cx.new(|cx| ScheduleDialog::new(window, cx).for_reminder());
    let subscription = cx.subscribe(
        &dialog,
        |this: &mut ChannelView, _, event: &ScheduleDialogEvent, cx| {
            let ScheduleDialogEvent::Confirm { at, .. } = event;
            if let Some(post) = this.remind_post.take() {
                cx.emit(ChannelEvent::Remind {
                    post,
                    at: crate::channel::RemindAt::At(at / 1000),
                });
            }
        },
    );
    (dialog, subscription)
}

impl ChannelView {
    /// Opens the reminder dialog for `post`.
    pub(super) fn pick_reminder(
        &mut self,
        post: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remind_post = Some(post);
        self.remind_dialog
            .update(cx, |dialog, cx| dialog.open(None, None, window, cx));
    }
}

/// Mattermost asks before a channel-wide mention in a channel with more
/// members than this (`Constants.NOTIFY_ALL_MEMBERS`).
const CHANNEL_WIDE_ASK_ABOVE: usize = 5;

/// Whether `text` says @all, @channel or @here outside code, as the web
/// app's `containsAtChannel` reads it.
pub(crate) fn mentions_channel_wide(text: &str) -> bool {
    outside_code(text).any(channel_wide_in)
}

/// The parts of `text` outside code fences and code spans.
fn outside_code(text: &str) -> impl Iterator<Item = &str> {
    let mut in_fence = false;
    text.lines()
        .filter(move |line| {
            if line.trim_start().starts_with("```") {
                in_fence = !in_fence;
                return false;
            }
            !in_fence
        })
        .flat_map(|line| line.split('`').step_by(2))
}

/// The `@handles` in `text` outside code, lowercase and each once, as
/// group mentions are written: letters, digits, `.`, `-` and `_`, less a
/// sentence's closing dot.
fn mentioned_handles(text: &str) -> Vec<String> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let handle = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    let mut found: Vec<String> = Vec::new();
    for part in outside_code(text) {
        for (at, _) in part.match_indices('@') {
            if part[..at].chars().next_back().is_some_and(word) {
                continue;
            }
            let rest = &part[at + 1..];
            let end = rest.find(|c: char| !handle(c)).unwrap_or(rest.len());
            let name = rest[..end].trim_end_matches('.').to_lowercase();
            if !name.is_empty() && !found.contains(&name) {
                found.push(name);
            }
        }
    }
    found
}

/// The groups `text` mentions, and how many people they have between
/// them, when that is more than Mattermost sends without asking.
fn groups_to_ask_about(
    text: &str,
    groups: &[matty_api::models::Group],
) -> Option<(Vec<String>, i64)> {
    let mentioned: Vec<&matty_api::models::Group> = mentioned_handles(text)
        .iter()
        .filter_map(|handle| {
            groups
                .iter()
                .find(|group| group.name.eq_ignore_ascii_case(handle))
        })
        .collect();
    let members: i64 = mentioned.iter().map(|group| group.member_count).sum();
    (members > CHANNEL_WIDE_ASK_ABOVE as i64).then(|| {
        (
            mentioned
                .iter()
                .map(|group| format!("@{}", group.name))
                .collect(),
            members,
        )
    })
}

/// What sending an urgent post with persistent notifications needs first,
/// as the web app checks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PersistentAsk {
    /// "Send persistent notifications?", naming the person in a DM.
    Confirm { person: Option<SharedString> },
    /// @all, @channel or @here can't be used: the mention as written.
    ChannelWide(String),
    /// Nobody is mentioned.
    TooFew,
    /// More people mentioned than the server allows.
    TooMany { max: u64, count: u64 },
}

/// Who `text` notifies persistently: each mentioned person once, a group
/// as its members.
fn persistent_recipients(text: &str, groups: &[matty_api::models::Group]) -> u64 {
    mentioned_handles(text)
        .iter()
        .filter(|handle| !["all", "channel", "here"].contains(&handle.as_str()))
        .map(|handle| {
            groups
                .iter()
                .find(|group| group.name.eq_ignore_ascii_case(handle))
                .map_or(1, |group| u64::try_from(group.member_count).unwrap_or(0))
        })
        .sum()
}

/// The check for persistent notifications on `text`: in a DM with
/// `person` only the confirmation, elsewhere the mentions decide.
pub(super) fn persistent_ask(
    text: &str,
    person: Option<SharedString>,
    max: u64,
    groups: &[matty_api::models::Group],
) -> PersistentAsk {
    if person.is_some() {
        return PersistentAsk::Confirm { person };
    }
    if let Some(mention) = first_channel_wide(text) {
        return PersistentAsk::ChannelWide(mention);
    }
    match persistent_recipients(text, groups) {
        0 => PersistentAsk::TooFew,
        count if count > max => PersistentAsk::TooMany { max, count },
        _ => PersistentAsk::Confirm { person: None },
    }
}

/// The first @all, @channel or @here in `text` outside code, as written.
fn first_channel_wide(text: &str) -> Option<String> {
    mentioned_handles(text)
        .into_iter()
        .find(|handle| ["all", "channel", "here"].contains(&handle.as_str()))
        .map(|handle| format!("@{handle}"))
}

fn channel_wide_in(text: &str) -> bool {
    // `\B@(all|channel|here)\b` in the web app.
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices('@').any(|(at, _)| {
        if text[..at].chars().next_back().is_some_and(word) {
            return false;
        }
        let rest = &text[at + 1..];
        ["all", "channel", "here"].iter().any(|name| {
            rest.get(..name.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(name))
                && !rest[name.len()..].chars().next().is_some_and(word)
        })
    })
}

impl ChannelView {
    /// Whether sending `text` here first asks "Notify everyone?" (#960),
    /// or, as the web app does, before a mention of groups with more than
    /// five people between them.
    pub(super) fn asks_channel_wide(&self, text: &str, cx: &Context<Self>) -> bool {
        if !Features::read(cx).confirm_channel_wide {
            return false;
        }
        let rights = self
            .model
            .as_ref()
            .map(|channel| channel.rights)
            .unwrap_or_default();
        // Mentions moderation took away notify nobody, so there is nothing
        // to confirm, as in the official client.
        if mentions_channel_wide(text) && !rights.no_channel_mentions {
            return self
                .model
                .as_ref()
                .is_some_and(|channel| channel.members > CHANNEL_WIDE_ASK_ABOVE);
        }
        !rights.no_group_mentions
            && groups_to_ask_about(text, crate::user_groups::UserGroups::read(cx)).is_some()
    }

    /// Whether the post about to go asks for persistent notifications:
    /// then [`persistent_ask`] decides what to say first.
    pub(super) fn asks_persistent(&self, text: &str, cx: &Context<Self>) -> Option<PersistentAsk> {
        let features = Features::read(cx);
        let persistent = self
            .priority
            .to_api(features)
            .is_some_and(|priority| priority.persistent_notifications);
        if !persistent {
            return None;
        }
        let person = self.model.as_ref().and_then(|channel| {
            matches!(channel.kind, super::ChannelKind::Direct { .. }).then(|| channel.name.clone())
        });
        Some(persistent_ask(
            text,
            person,
            features.max_recipients,
            crate::user_groups::UserGroups::read(cx),
        ))
    }

    pub(super) fn persistent_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement + use<> {
        use crate::t;
        use crate::ui::{
            alert_dialog::{alert_dialog, alert_dialog_action, alert_dialog_cancel},
            button::ButtonVariant,
            dialog::{dialog_description, dialog_popup, dialog_title},
            theme::UiTheme,
        };
        use gpui_kit::{ParentElement as _, Styled as _, div, prelude::FluentBuilder as _};
        let theme = UiTheme::read(cx).clone();
        let interval = Features::read(cx).interval_minutes;
        let ask = self.persistent_ask.clone().unwrap_or(PersistentAsk::TooFew);
        let (title, description, sends) = match &ask {
            PersistentAsk::Confirm {
                person: Some(person),
            } => (
                t!("persistent-confirm-title"),
                t!(
                    "persistent-confirm-person",
                    person = person.to_string(),
                    count = interval
                ),
                true,
            ),
            PersistentAsk::Confirm { person: None } => (
                t!("persistent-confirm-title"),
                t!("persistent-confirm-description", count = interval),
                true,
            ),
            PersistentAsk::ChannelWide(mention) => (
                t!("persistent-channel-wide", mention = mention.clone()),
                SharedString::default(),
                false,
            ),
            PersistentAsk::TooFew => (
                t!("persistent-too-few-title"),
                t!("persistent-too-few-description"),
                false,
            ),
            PersistentAsk::TooMany { max, count } => (
                t!("persistent-too-many-title"),
                t!(
                    "persistent-too-many-description",
                    max = *max,
                    count = *count
                ),
                false,
            ),
        };
        let mut buttons = div()
            .flex()
            .justify_end()
            .gap(theme.space(2.))
            .pt(theme.space(2.));
        if sends {
            buttons = buttons
                .child(
                    alert_dialog_cancel("channel.persistent.cancel")
                        .variant(ButtonVariant::Outline)
                        .label(t!("chan-cancel")),
                )
                .child(
                    alert_dialog_action("channel.persistent.confirm").label(t!("persistent-send")),
                );
        } else {
            buttons = buttons.child(
                alert_dialog_action("channel.persistent.confirm").label(t!("persistent-got-it")),
            );
        }
        let popup = dialog_popup("channel.persistent.popup", t!("priority-persistent"), cx)
            .child(dialog_title("channel.persistent.title", cx).child(title))
            .when(!description.is_empty(), |popup| {
                popup.child(
                    dialog_description("channel.persistent.description", cx).child(description),
                )
            })
            .child(buttons);
        let view = cx.entity().downgrade();
        alert_dialog("channel.persistent", &self.persistent, popup, window, cx).on_ok(
            move |_, window, cx| {
                view.update(cx, |this, cx| {
                    let ask = this.persistent_ask.take();
                    let text = this.held_send.take();
                    if let (Some(PersistentAsk::Confirm { .. }), Some(text)) = (ask, text) {
                        this.send_confirmed(text, window, cx);
                    }
                })
                .ok();
                true
            },
        )
    }

    pub(super) fn channel_wide_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement + use<> {
        use crate::t;
        use crate::ui::{
            alert_dialog::{alert_dialog, alert_dialog_action, alert_dialog_cancel},
            button::ButtonVariant,
            dialog::{dialog_description, dialog_popup, dialog_title},
            theme::UiTheme,
        };
        use gpui_kit::{ParentElement as _, Styled as _, div};
        let theme = UiTheme::read(cx).clone();
        let members = self.model.as_ref().map_or(0, |channel| channel.members);
        let timezones = self.model.as_ref().map_or(0, |channel| channel.timezones);
        let groups = self
            .held_send
            .as_ref()
            .filter(|text| !mentions_channel_wide(text))
            .and_then(|text| groups_to_ask_about(text, crate::user_groups::UserGroups::read(cx)));
        let (title, description) = match groups {
            Some((names, people)) => (
                t!(
                    "chan-groups-title",
                    count = names.len(),
                    mention = names.first().cloned().unwrap_or_default()
                ),
                t!(
                    "chan-groups-description",
                    mentions = names.join(", "),
                    count = people
                ),
            ),
            // The web app also says how many time zones they are in, so
            // nobody pings a team that is asleep without knowing.
            None if timezones > 0 => (
                t!("chan-wide-title"),
                t!(
                    "chan-wide-description-zones",
                    count = members,
                    zones = timezones
                ),
            ),
            None => (
                t!("chan-wide-title"),
                t!("chan-wide-description", count = members),
            ),
        };
        let popup = dialog_popup("channel.wide.popup", t!("chan-wide-label"), cx)
            .child(dialog_title("channel.wide.title", cx).child(title))
            .child(dialog_description("channel.wide.description", cx).child(description))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .child(
                        alert_dialog_cancel("channel.wide.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("chan-cancel")),
                    )
                    .child(alert_dialog_action("channel.wide.confirm").label(t!("chan-wide-send"))),
            );
        let view = cx.entity().downgrade();
        alert_dialog("channel.wide", &self.channel_wide, popup, window, cx).on_ok(
            move |_, window, cx| {
                view.update(cx, |this, cx| {
                    if let Some(text) = this.held_send.take() {
                        this.send_confirmed(text, window, cx);
                    }
                })
                .ok();
                true
            },
        )
    }
    /// The priority the next post goes with, as sync sends it.
    pub(super) fn take_priority(
        &mut self,
        cx: &Context<Self>,
    ) -> Option<matty_api::models::PostPriority> {
        let priority = self.priority.to_api(Features::read(cx));
        self.priority = Choice::default();
        priority
    }

    /// The optimistic row's label, until sync's copy replaces it.
    pub(super) fn shown_priority(
        priority: Option<&matty_api::models::PostPriority>,
    ) -> Option<crate::priority::Shown> {
        let metadata = matty_api::models::PostMetadata {
            priority: priority.cloned(),
            ..Default::default()
        };
        crate::priority::Shown::of(&metadata, "", |_| String::new())
    }

    /// The composer's priority button.
    pub(super) fn priority_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = cx.entity().downgrade();
        let choice = self.priority;
        crate::priority::composer_button(
            "composer.priority",
            choice,
            move |at, window, cx| {
                let pick = view.clone();
                let items = crate::priority::menu_items(
                    choice,
                    Features::read(cx),
                    std::rc::Rc::new(move |choice, _, cx| {
                        pick.update(cx, |this, cx| {
                            this.priority = choice;
                            cx.notify();
                        })
                        .ok();
                    }),
                );
                view.update(cx, |this, cx| this.open_menu(items, at, window, cx))
                    .ok();
            },
            cx,
        )
    }

    /// Whether the next message here may be burn-on-read: the server has
    /// them, and this is not a message to oneself or to a bot, which the
    /// server refuses.
    pub(super) fn may_burn(&self, cx: &Context<Self>) -> bool {
        Features::read(cx).burn_on_read.is_some()
            && self.model.as_ref().is_some_and(|model| {
                model.person.as_ref().is_none_or(|person| {
                    !person.own && person.tag != Some(crate::profile::AuthorTag::Bot)
                })
            })
    }

    /// The composer's burn-on-read button.
    pub(super) fn burn_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let secs = Features::read(cx).burn_on_read?;
        if !self.may_burn(cx) {
            return None;
        }
        let view = cx.entity().downgrade();
        Some(crate::burn::composer_button(
            "composer.burn",
            self.burn,
            secs,
            move |_, cx| {
                view.update(cx, |this, cx| {
                    this.burn = !this.burn;
                    cx.notify();
                })
                .ok();
            },
            cx,
        ))
    }

    /// "BURN ON READ (5m)" above the composer while it is on.
    pub(super) fn burn_tag(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let secs = Features::read(cx).burn_on_read?;
        if !self.burn || !self.may_burn(cx) {
            return None;
        }
        let view = cx.entity().downgrade();
        Some(crate::burn::composer_tag(
            "composer.burn.chosen",
            secs,
            move |_, cx| {
                view.update(cx, |this, cx| {
                    this.burn = false;
                    cx.notify();
                })
                .ok();
            },
            cx,
        ))
    }

    /// The chosen priority above the composer, with its remove button.
    pub(super) fn priority_tag(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = cx.entity().downgrade();
        crate::priority::choice_tag(
            "composer.priority.chosen",
            self.priority,
            move |_, cx| {
                view.update(cx, |this, cx| {
                    this.priority = Choice::default();
                    cx.notify();
                })
                .ok();
            },
            cx,
        )
    }

    /// "Schedule message" beside Send: the presets and "Custom time…".
    pub(super) fn schedule_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // A scheduled post goes as a regular one.
        if self.burn {
            return None;
        }
        let view = cx.entity().downgrade();
        let teammate = self.model.as_ref().and_then(|model| model.person.clone());
        crate::scheduled::composer_button(
            "composer.schedule",
            self.can_send() && self.draft_len > 0,
            move |at, window, cx| {
                let pick = view.clone();
                let items = crate::scheduled::menu_items(
                    move |time, window, cx| {
                        pick.update(cx, |this, cx| match time {
                            Some(time) => this.schedule(time, window, cx),
                            None => this
                                .schedule_dialog
                                .update(cx, |dialog, cx| dialog.open(None, None, window, cx)),
                        })
                        .ok();
                    },
                    teammate.as_deref(),
                    cx,
                );
                view.update(cx, |this, cx| this.open_menu(items, at, window, cx))
                    .ok();
            },
            cx,
        )
    }

    /// "Message scheduled for …" or "2 scheduled messages in this channel"
    /// above the composer, with See all.
    pub(super) fn scheduled_hint(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let channel_id = self.model.as_ref()?.id.clone();
        let view = cx.entity().downgrade();
        crate::scheduled::composer_hint(
            "composer.scheduled.all",
            &channel_id,
            "",
            move |_, cx| {
                view.update(cx, |_, cx| cx.emit(ChannelEvent::OpenScheduled))
                    .ok();
            },
            cx,
        )
    }

    /// Acknowledges `post`, or takes the acknowledgement back.
    pub(super) fn acknowledge(
        &mut self,
        post: SharedString,
        acknowledged: bool,
        cx: &mut Context<Self>,
    ) {
        cx.emit(ChannelEvent::Acknowledge { post, acknowledged });
    }

    /// Schedules what the composer holds for `at` (ms) and clears it, as a
    /// send does. Blank text, text over the limit, or files still
    /// uploading stay in the composer.
    pub(super) fn schedule(&mut self, at: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.refused_offline("schedule message", cx) {
            return;
        }
        let text = self.composer.read(cx).value(cx);
        let body: SharedString = text.trim().to_string().into();
        if body.is_empty() || body.chars().count() > self.max_post_size() {
            return;
        }
        if self.tray.request_send(true) != SendGate::Now {
            cx.notify();
            return;
        }
        let files: Vec<SharedString> = self
            .tray
            .take()
            .into_iter()
            .map(PostFile::from_upload)
            .map(|file| file.id)
            .collect();
        self._draft_task = None;
        if let Some(cleared) = self.draft.sent(cx) {
            cx.emit(ChannelEvent::SaveDraft(cleared));
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        self.draft_len = 0;
        let priority = self.take_priority(cx);
        cx.emit(ChannelEvent::Schedule {
            text: body,
            files,
            at,
            priority,
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn channel_wide_mentions_outside_code_only() {
        assert!(mentions_channel_wide("@channel lunch is here"));
        assert!(mentions_channel_wide("heads up @HERE."));
        assert!(mentions_channel_wide("ping @all, thanks"));
        assert!(!mentions_channel_wide("@channels and @hereford"));
        assert!(!mentions_channel_wide("mail ada@all.example"));
        assert!(!mentions_channel_wide("run `@channel` here"));
        assert!(!mentions_channel_wide("```\n@all\n```"));
    }

    #[test]
    fn group_mentions_ask_past_five_people() {
        let group = |name: &str, member_count| matty_api::models::Group {
            name: name.into(),
            member_count,
            allow_reference: true,
            ..Default::default()
        };
        let groups = [group("design-team", 4), group("qa.leads", 3)];
        assert_eq!(groups_to_ask_about("hi @design-team", &groups), None);
        assert_eq!(
            groups_to_ask_about("@Design-Team and @qa.leads.", &groups),
            Some((vec!["@design-team".into(), "@qa.leads".into()], 7))
        );
        assert_eq!(
            groups_to_ask_about("`@design-team` @qa.leads @qa.leads", &groups),
            None
        );
        assert_eq!(
            groups_to_ask_about("ada@design-team.example", &groups),
            None
        );
    }
    use super::*;
    use crate::priority::Level;
    use std::{cell::RefCell, rc::Rc};

    fn channel_view(
        features: Features,
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        Entity<ChannelView>,
        &mut gpui_kit::VisualTestContext,
        Rc<RefCell<Vec<ChannelEvent>>>,
    ) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
            cx.set_global(features);
        });
        let general = crate::preview::channel("general").unwrap();
        let (view, cx) = cx.add_window_view(|window, cx| {
            ChannelView::new(Some(general.clone()), "me", window, cx)
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &ChannelEvent, _| match event {
                ChannelEvent::Send { .. }
                | ChannelEvent::Schedule { .. }
                | ChannelEvent::Acknowledge { .. } => events.borrow_mut().push(event.clone()),
                _ => {}
            })
            .detach();
        });
        (view, cx, events)
    }

    fn type_and(
        view: &Entity<ChannelView>,
        cx: &mut gpui_kit::VisualTestContext,
        text: &str,
        then: impl FnOnce(&mut ChannelView, &mut Window, &mut Context<ChannelView>),
    ) {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.composer
                    .update(cx, |composer, cx| composer.set_value(text, window, cx));
                view.draft_len = text.len();
                then(view, window, cx);
            })
        });
        cx.run_until_parked();
    }

    /// An urgent post asking for acknowledgements goes out with its
    /// priority, and the composer is back to Standard after.
    #[gpui_kit::test]
    fn an_urgent_post_asking_for_acknowledgement_is_sent_with_its_priority(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (view, cx, events) = channel_view(Features::all(), cx);
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                assert!(view.priority_button(cx).is_some());
                view.priority = Choice {
                    level: Level::Urgent,
                    ack: true,
                    persistent: false,
                };
                assert!(view.priority_tag(cx).is_some(), "the choice shows");
            })
        });
        type_and(&view, cx, "the build is red", |view, window, cx| {
            let text = view.composer.read(cx).value(cx);
            view.send(text, window, cx);
        });
        let sent = events.borrow().clone();
        let [ChannelEvent::Send { priority, .. }] = sent.as_slice() else {
            panic!("one send, got {sent:?}");
        };
        let priority = priority.clone().expect("sent with a priority");
        assert_eq!(priority.priority, matty_api::models::PostPriority::URGENT);
        assert!(priority.requested_ack);
        assert!(!priority.persistent_notifications);
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                assert_eq!(view.priority, Choice::default());
                assert!(view.priority_tag(cx).is_none());
            })
        });
    }

    /// Pressing Acknowledge asks sync to acknowledge that post.
    #[gpui_kit::test]
    fn acknowledging_a_post_asks_sync(cx: &mut gpui_kit::TestAppContext) {
        let (view, cx, events) = channel_view(Features::all(), cx);
        let shown = crate::priority::Shown {
            level: Level::Urgent,
            requested_ack: true,
            ..Default::default()
        };
        cx.update(|_, cx| {
            let bar = crate::priority::ack_bar("p1", Some(&shown), true, Rc::new(|_, _, _| {}), cx);
            assert!(bar.is_some(), "the Acknowledge bar shows");
            view.update(cx, |view, cx| view.acknowledge("p1".into(), true, cx));
        });
        assert_eq!(
            events.borrow().as_slice(),
            [ChannelEvent::Acknowledge {
                post: "p1".into(),
                acknowledged: true
            }]
        );
    }

    /// Scheduling clears the composer and asks sync to schedule; deleting
    /// it from the Scheduled tab cancels it.
    #[gpui_kit::test]
    fn a_scheduled_message_can_be_cancelled(cx: &mut gpui_kit::TestAppContext) {
        let (view, cx, events) = channel_view(Features::all(), cx);
        let at = 1_793_869_200_000;
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.priority = Choice {
                    level: Level::Important,
                    ..Default::default()
                };
                assert!(view.schedule_button(cx).is_some());
            })
        });
        type_and(&view, cx, "standup notes", |view, window, cx| {
            view.schedule(at, window, cx);
        });
        let scheduled = events.borrow().clone();
        let [
            ChannelEvent::Schedule {
                text,
                at: when,
                priority,
                ..
            },
        ] = scheduled.as_slice()
        else {
            panic!("one schedule, got {scheduled:?}");
        };
        assert_eq!(text.as_ref(), "standup notes");
        assert_eq!(*when, at);
        assert_eq!(
            priority.as_ref().map(|p| p.priority.as_str()),
            Some(matty_api::models::PostPriority::IMPORTANT)
        );
        cx.update(|_, cx| assert_eq!(view.read(cx).composer.read(cx).value(cx).as_ref(), ""));

        // The Scheduled tab lists it; Delete takes it away and cancels it.
        let post = matty_api::models::ScheduledPost {
            id: "s1".into(),
            channel_id: "general".into(),
            message: text.to_string(),
            scheduled_at: at,
            ..Default::default()
        };
        let list =
            cx.update(|window, cx| cx.new(|cx| crate::scheduled::ScheduledView::new(window, cx)));
        let deleted = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let deleted = deleted.clone();
            cx.subscribe(
                &list,
                move |_, event: &crate::scheduled::ScheduledEvent, _| {
                    deleted.borrow_mut().push(event.clone())
                },
            )
            .detach();
            list.update(cx, |list, cx| {
                list.set_rows(
                    vec![crate::scheduled::Row {
                        post,
                        place: "general".into(),
                        direct: false,
                    }],
                    cx,
                );
                list.delete("s1", cx);
                assert!(list.rows().is_empty());
            });
        });
        assert_eq!(
            deleted.borrow().as_slice(),
            [crate::scheduled::ScheduledEvent::Delete("s1".into())]
        );
    }

    /// With the server's gates off, none of it shows and nothing is sent.
    #[gpui_kit::test]
    fn the_gates_hide_priority_acknowledgements_and_scheduling(cx: &mut gpui_kit::TestAppContext) {
        let (view, cx, events) = channel_view(Features::default(), cx);
        let shown = crate::priority::Shown {
            level: Level::Urgent,
            requested_ack: true,
            ..Default::default()
        };
        cx.update(|_, cx| {
            cx.set_global(crate::scheduled::Scheduled(std::sync::Arc::from([
                matty_api::models::ScheduledPost {
                    id: "s1".into(),
                    channel_id: "general".into(),
                    ..Default::default()
                },
            ])));
            assert!(crate::priority::label(Some(&shown), cx).is_none());
            assert!(
                crate::priority::ack_bar("p1", Some(&shown), true, Rc::new(|_, _, _| {}), cx)
                    .is_none()
            );
            view.update(cx, |view, cx| {
                assert!(view.priority_button(cx).is_none());
                assert!(view.scheduled_hint(cx).is_none());
                // A choice left over from before the gate closed is dropped.
                view.priority = Choice {
                    level: Level::Urgent,
                    ack: true,
                    persistent: true,
                };
            });
        });
        type_and(&view, cx, "hello", |view, window, cx| {
            assert!(view.schedule_button(cx).is_none());
            let text = view.composer.read(cx).value(cx);
            view.send(text, window, cx);
        });
        assert!(matches!(
            events.borrow().as_slice(),
            [ChannelEvent::Send { priority: None, .. }]
        ));
    }

    #[test]
    fn persistent_notifications_need_named_recipients_within_the_limit() {
        let team = matty_api::models::Group {
            name: "team".into(),
            member_count: 8,
            ..Default::default()
        };
        let groups = [team];
        let ask = |text: &str| persistent_ask(text, None, 5, &groups);
        assert_eq!(ask("ping"), PersistentAsk::TooFew);
        assert_eq!(ask("`@ada` in code"), PersistentAsk::TooFew);
        assert_eq!(
            ask("@ada and @Channel"),
            PersistentAsk::ChannelWide("@channel".into())
        );
        assert_eq!(ask("@ada @ken"), PersistentAsk::Confirm { person: None });
        assert_eq!(
            ask("@ada and @team"),
            PersistentAsk::TooMany { max: 5, count: 9 }
        );
        // A DM only confirms, naming the other person.
        assert_eq!(
            persistent_ask("hi", Some("ada".into()), 5, &groups),
            PersistentAsk::Confirm {
                person: Some("ada".into())
            }
        );
    }
}
