//! The account menu behind the title bar avatar (PLAN §3 M1 "Presence and
//! typing": set own status; §4.5: signing out confirms). Presence, a custom
//! status, Preferences, Add a server and Sign out, nothing else.

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

use gpui_icons::{LucideIcon, lucide};

use crate::actions::{AddServer, OpenSettings};
use crate::custom_status::{self, Duration, StatusLine};
use crate::dnd::{self, DURATIONS, DndDuration};
use crate::settings::ClockFormat;
use crate::sidebar::Presence;
use crate::style::{self, Palette, TypeStyleExt as _, metrics, scaled};
use crate::t;
use crate::ui::{
    alert_dialog::{alert_dialog, alert_dialog_action, alert_dialog_cancel},
    avatar::{Avatar, AvatarSize},
    button::{Button, ButtonSize, ButtonVariant, style_button},
    date_time_picker::DateTimePicker,
    dialog::{DialogHandle, dialog, dialog_description, dialog_popup, dialog_title},
    emoji_picker::{EmojiPicker, EmojiPickerEvent, EmojiPickerState},
    field::Field,
    input::{InputEvent, InputState},
    menu::{Menu, MenuItem, MenuState},
    popover::popover,
    select::{Select, SelectItem, SelectState},
    theme::UiTheme,
};

/// The signed-in user as the menu shows them; sync fills it from the
/// session and keeps presence current.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// The user's id, for their profile picture.
    pub user_id: SharedString,
    pub display_name: SharedString,
    pub username: SharedString,
    pub presence: Presence,
    /// The custom status, when set and not expired (#221).
    pub status: Option<StatusLine>,
    /// When Do not disturb ends, in seconds since the epoch; `None` while
    /// it has no end or another presence is set.
    pub dnd_end: Option<i64>,
}

/// What the menu asks of sync; the view already shows the change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountEvent {
    /// A presence, and for Do not disturb when it ends.
    SetPresence(Presence, Option<i64>),
    /// A custom status, or `None` to clear it (#221).
    SetStatus(Option<matty_api::models::CustomStatus>),
    /// "Edit profile…" (#212).
    EditProfile,
    /// "Security…" (#964).
    Security,
    /// "Custom emoji…" (#209).
    CustomEmoji,
    /// "User groups…" (#1063), on a server with user groups.
    UserGroups,
    /// "Turn off automatic replies", shown while Out of office.
    TurnOffAutoReply,
    SignOut,
}

/// The emoji a status starts with until the user picks one, as in
/// Mattermost.
const DEFAULT_EMOJI: &str = "speech_balloon";

const PRESENCES: [(Presence, &str); 4] = [
    (Presence::Online, "online"),
    (Presence::Away, "away"),
    (Presence::Dnd, "dnd"),
    (Presence::Offline, "offline"),
];

/// The status menu's mark for `presence`, colored like the dot on the
/// user's picture, as in Mattermost's menu.
fn with_presence_mark(item: MenuItem, presence: Presence) -> MenuItem {
    item.leading(move |_, cx| {
        let theme = UiTheme::read(cx);
        let palette = Palette::read(cx);
        let (glyph, color) = match presence {
            Presence::Online => (LucideIcon::CircleCheck, palette.sidebar_online),
            Presence::Away => (LucideIcon::Clock, palette.sidebar_away),
            Presence::Dnd => (LucideIcon::CircleMinus, palette.sidebar_dnd),
            Presence::Offline | Presence::OutOfOffice => {
                (LucideIcon::Circle, theme.colors.muted_foreground)
            }
        };
        lucide(glyph)
            .size(scaled(theme, metrics::ICON_SMALL))
            .text_color(color)
            .into_any_element()
    })
}

pub fn presence_label(presence: Presence) -> SharedString {
    match presence {
        Presence::Online => t!("presence-online"),
        Presence::Away => t!("presence-away"),
        Presence::Dnd => t!("presence-dnd"),
        Presence::Offline => t!("presence-offline"),
        Presence::OutOfOffice => t!("presence-out-of-office"),
    }
}

/// The end Do not disturb has after the server reports `presence`: the
/// reported end, or the one already shown when the report has none.
fn server_dnd_end(shown: &Account, presence: Presence, reported: Option<i64>) -> Option<i64> {
    match presence {
        Presence::Dnd if reported.is_some() => reported,
        Presence::Dnd if shown.presence == Presence::Dnd => shown.dnd_end,
        _ => None,
    }
}

pub struct AccountView {
    account: Account,
    menu: Entity<MenuState>,
    status: DialogHandle,
    status_input: Entity<InputState>,
    /// The emoji the status dialog will set, and its picker.
    status_emoji: SharedString,
    status_picker: Entity<EmojiPickerState>,
    status_picker_open: bool,
    /// When the status clears.
    status_duration: Entity<SelectState>,
    /// When a status with "Choose date and time" clears.
    status_end: Entity<crate::ui::date_time_picker::DateTimeState>,
    /// The statuses the user set lately, newest first, from the server.
    recent: Vec<StatusLine>,
    sign_out: DialogHandle,
    /// The custom Do not disturb picker: a date and time still ahead.
    custom: DialogHandle,
    custom_end: Entity<crate::ui::date_time_picker::DateTimeState>,
    /// Set when the status dialog opens: the next frame moves the cursor
    /// into the field, after the dialog has taken focus for itself.
    focus_status_input: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AccountEvent> for AccountView {}

impl AccountView {
    pub fn new(account: Account, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let menu = cx.new(|cx| MenuState::new([], cx));
        let status_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("status-placeholder")));
        let status_picker =
            cx.new(|cx| EmojiPickerState::new(crate::emoji::categories(), window, cx));
        let status_duration = cx.new(|cx| {
            SelectState::new(
                Duration::ALL
                    .map(|duration| SelectItem::new(duration.server_name(), duration.label())),
                window,
                cx,
            )
        });
        let custom_end = crate::when::state(cx);
        let status_end = crate::when::state(cx);
        let subscriptions = vec![
            // The picker shows while "Choose date and time" is picked.
            cx.observe(&status_duration, |_, _, cx| cx.notify()),
            cx.subscribe(
                &status_end,
                |_, _, _: &crate::ui::date_time_picker::DateTimeEvent, cx| cx.notify(),
            ),
            cx.subscribe_in(
                &status_input,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.save_status(window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &status_picker,
                window,
                |this, _, event: &EmojiPickerEvent, window, cx| match event {
                    EmojiPickerEvent::Pick(name) => {
                        crate::emoji::record_pick(name, cx);
                        this.status_emoji = name.clone();
                        this.close_status_picker(window, cx);
                    }
                    EmojiPickerEvent::Cancel => this.close_status_picker(window, cx),
                    EmojiPickerEvent::SkinTone(tone) => crate::emoji::save_skin_tone(*tone, cx),
                },
            ),
            // The suggestions show while the field is empty.
            cx.subscribe(&status_input, |_, _, _: &InputEvent, cx| cx.notify()),
            // The Done button follows whether the pick is still ahead.
            cx.subscribe(
                &custom_end,
                |_, _, _: &crate::ui::date_time_picker::DateTimeEvent, cx| cx.notify(),
            ),
        ];
        let mut this = Self {
            account,
            menu,
            status: DialogHandle::new(false),
            status_input,
            status_emoji: DEFAULT_EMOJI.into(),
            status_picker,
            status_picker_open: false,
            status_duration,
            recent: Vec::new(),
            sign_out: DialogHandle::new(false),
            custom: DialogHandle::new(false),
            custom_end,
            status_end,
            focus_status_input: false,
            _subscriptions: subscriptions,
        };
        this.refresh_items(cx);
        this
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    /// Replaces the account; sync calls this when presence or the status
    /// changes on the server.
    pub fn set_account(&mut self, account: Account, cx: &mut Context<Self>) {
        if self.account != account {
            self.account = account;
            self.refresh_items(cx);
            cx.notify();
        }
    }

    /// Takes the user's presence from the server. A `status_change` event
    /// carries no end time, so Do not disturb keeps the end it had; the
    /// server's own reply to setting it does carry one.
    pub fn set_server_presence(
        &mut self,
        presence: Presence,
        dnd_end: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let mut account = self.account.clone();
        account.dnd_end = server_dnd_end(&account, presence, dnd_end);
        account.presence = presence;
        if self.account != account {
            self.account = account;
            self.refresh_items(cx);
            cx.notify();
        }
    }

    /// Sets a presence, as the status menu does, and asks sync to save it.
    pub(crate) fn set_presence(
        &mut self,
        presence: Presence,
        dnd_end: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let dnd_end = dnd_end.filter(|_| presence == Presence::Dnd);
        if self.account.presence != presence || self.account.dnd_end != dnd_end {
            self.account.presence = presence;
            self.account.dnd_end = dnd_end;
            self.refresh_items(cx);
            cx.emit(AccountEvent::SetPresence(presence, dnd_end));
            cx.notify();
        }
    }

    fn set_dnd(&mut self, duration: DndDuration, cx: &mut Context<Self>) {
        let end = dnd::end_time(duration, &crate::clock::now());
        self.set_presence(Presence::Dnd, end, cx);
    }

    /// "Until 14:30" while Do not disturb has an end still ahead.
    fn until(&self, cx: &App) -> Option<SharedString> {
        let end = self
            .account
            .dnd_end
            .filter(|_| self.account.presence == Presence::Dnd)?;
        let now = crate::clock::now();
        if end <= now.timestamp().as_second() {
            return None;
        }
        dnd::until_label(end, &now, ClockFormat::current(cx))
    }

    fn open_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = crate::clock::now();
        let clock = ClockFormat::current(cx);
        crate::when::reset(&self.custom_end, None, &now, clock, cx);
        self.custom.open(window, cx);
        cx.notify();
    }

    /// The custom pick in seconds since the epoch, if it is still ahead.
    fn custom_end(&self, cx: &App) -> Option<i64> {
        crate::when::picked(&self.custom_end, &crate::clock::now(), cx)
    }

    /// Takes the user's own custom status and recent ones from the server.
    pub fn set_server_status(
        &mut self,
        status: Option<StatusLine>,
        recent: Vec<StatusLine>,
        cx: &mut Context<Self>,
    ) {
        self.recent = recent;
        if self.account.status != status {
            self.account.status = status;
            self.refresh_items(cx);
        }
        cx.notify();
    }

    fn set_status(
        &mut self,
        status: Option<matty_api::models::CustomStatus>,
        cx: &mut Context<Self>,
    ) {
        self.account.status = status
            .as_ref()
            .and_then(|status| StatusLine::from_server(status, jiff::Timestamp::now()));
        self.refresh_items(cx);
        cx.emit(AccountEvent::SetStatus(status));
        cx.notify();
    }

    pub(crate) fn open_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (emoji, text, duration, until) = match &self.account.status {
            Some(status) => (
                status.emoji.clone(),
                status.text.clone(),
                status.duration,
                status.until,
            ),
            None => (
                DEFAULT_EMOJI.into(),
                SharedString::default(),
                Duration::Today,
                None,
            ),
        };
        self.fill_status(emoji, text, duration, window, cx);
        let now = crate::clock::now();
        let at = until
            .filter(|_| duration == Duration::DateAndTime)
            .and_then(|at| jiff::Timestamp::from_second(at).ok())
            .map(|at| at.to_zoned(now.time_zone().clone()));
        crate::when::reset(
            &self.status_end,
            at.as_ref(),
            &now,
            ClockFormat::current(cx),
            cx,
        );
        self.status.open(window, cx);
        self.focus_status_input = true;
        cx.notify();
    }

    /// Puts a status in the dialog's fields: an opened one, or a picked
    /// suggestion.
    fn fill_status(
        &mut self,
        emoji: SharedString,
        text: SharedString,
        duration: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.status_emoji = emoji;
        self.status_input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
        });
        self.status_duration.update(cx, |select, cx| {
            select.set_value(Some(duration.server_name().into()), window, cx)
        });
    }

    fn close_status_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.status_picker_open {
            self.status_picker_open = false;
            let focus = self.status_input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
            cx.notify();
        }
    }

    fn save_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.status.is_open() {
            return;
        }
        let text = self.status_input.read(cx).value().trim().to_string();
        let duration = self
            .status_duration
            .read(cx)
            .value()
            .map(|name| Duration::from_server(name))
            .unwrap_or_default();
        let now = crate::clock::now();
        let picked = crate::when::picked(&self.status_end, &now, cx);
        if duration == Duration::DateAndTime && picked.is_none() && !text.is_empty() {
            return;
        }
        let status = (!text.is_empty())
            .then(|| custom_status::to_server(&self.status_emoji, &text, duration, picked, &now));
        // An emptied field clears the status, as Clear does.
        if status.is_some() || self.account.status.is_some() {
            self.set_status(status, cx);
        }
        self.status.close(window, cx);
    }

    /// The menu's items follow the account and whether the server has user
    /// groups, so they are rebuilt when either changes rather than on every
    /// frame.
    pub fn refresh_items(&mut self, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let account = self.account.clone();
        let mut items = vec![MenuItem::label(
            "account.who",
            format!("{} · @{}", account.display_name, account.username),
        )];
        // Only the server sets Out of office, from the automatic reply, so
        // the way back is to turn the reply off, as in Mattermost.
        if account.presence == Presence::OutOfOffice {
            let view = view.clone();
            items.push(
                MenuItem::new("account.auto-reply-off", t!("account-auto-reply-off")).on_click(
                    move |_, _, cx| {
                        view.update(cx, |_, cx| cx.emit(AccountEvent::TurnOffAutoReply))
                            .ok();
                    },
                ),
            );
            items.push(MenuItem::separator());
        }
        for (presence, name) in PRESENCES {
            let label = presence_label(presence);
            let id = gpui_kit::ElementId::Name(format!("account.presence.{name}").into());
            if presence == Presence::Dnd {
                items.push(with_presence_mark(
                    self.dnd_submenu(id, &label, cx)
                        .description(t!("dnd-disables-notifications")),
                    presence,
                ));
                continue;
            }
            let view = view.clone();
            items.push(with_presence_mark(
                MenuItem::new(id, label)
                    .radio(account.presence == presence)
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.set_presence(presence, None, cx))
                            .ok();
                    }),
                presence,
            ));
        }
        items.push(MenuItem::separator());
        if !crate::priority::Features::read(cx).no_custom_status {
            let status_view = view.clone();
            items.push(
                MenuItem::new(
                    "account.status",
                    match &account.status {
                        Some(status) => t!("account-status-item", status = status.label()),
                        None => t!("account-set-status-item"),
                    },
                )
                .on_click(move |_, window, cx| {
                    status_view
                        .update(cx, |this, cx| this.open_status(window, cx))
                        .ok();
                }),
            );
            items.push(MenuItem::separator());
        }
        let profile_view = view.clone();
        items.push(
            MenuItem::new("account.profile", t!("account-edit-profile")).on_click(
                move |_, _, cx| {
                    profile_view
                        .update(cx, |_, cx| cx.emit(AccountEvent::EditProfile))
                        .ok();
                },
            ),
        );
        let security_view = view.clone();
        items.push(
            MenuItem::new("account.security", t!("account-security")).on_click(move |_, _, cx| {
                security_view
                    .update(cx, |_, cx| cx.emit(AccountEvent::Security))
                    .ok();
            }),
        );
        let emoji_view = view.clone();
        items.push(
            MenuItem::new("account.emoji", t!("account-custom-emoji")).on_click(move |_, _, cx| {
                emoji_view
                    .update(cx, |_, cx| cx.emit(AccountEvent::CustomEmoji))
                    .ok();
            }),
        );
        if crate::user_groups::UserGroups::available(cx) {
            let groups_view = view.clone();
            items.push(
                MenuItem::new("account.user-groups", t!("account-user-groups")).on_click(
                    move |_, _, cx| {
                        groups_view
                            .update(cx, |_, cx| cx.emit(AccountEvent::UserGroups))
                            .ok();
                    },
                ),
            );
        }
        items.push(
            MenuItem::new("account.preferences", t!("account-preferences")).on_click(
                |_, window, cx| {
                    window.dispatch_action(Box::new(OpenSettings), cx);
                },
            ),
        );
        items.push(MenuItem::separator());
        items.push(
            MenuItem::new("account.add-server", t!("account-add-server")).on_click(
                |_, window, cx| {
                    window.dispatch_action(Box::new(AddServer), cx);
                },
            ),
        );
        // Help left the sidebar footer for this menu
        // (docs/specs/sidebar-places-and-switching.md §5).
        items.push(help_item(cx));
        let sign_out = self.sign_out.clone();
        items.push(
            MenuItem::new("account.sign-out", t!("account-sign-out-item"))
                .on_click(move |_, window, cx| sign_out.open(window, cx)),
        );
        // A menu item's click runs while the menu itself is being updated,
        // so rebuilding it then would lease it twice and panic (#613).
        let menu = self.menu.clone();
        cx.defer(move |cx| menu.update(cx, |menu, cx| menu.set_items(items, cx)));
    }

    /// Do not disturb opens its durations; the label carries the end.
    fn dnd_submenu(
        &self,
        id: gpui_kit::ElementId,
        label: &str,
        cx: &mut Context<Self>,
    ) -> MenuItem {
        let view = cx.entity().downgrade();
        let mut durations: Vec<MenuItem> = DURATIONS
            .iter()
            .map(|(duration, name)| {
                let (view, duration) = (view.clone(), *duration);
                MenuItem::new(
                    gpui_kit::ElementId::Name(format!("account.dnd.{name}").into()),
                    duration.label(),
                )
                .on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| this.set_dnd(duration, cx)).ok();
                })
            })
            .collect();
        durations.push(MenuItem::separator());
        durations.push(
            MenuItem::new("account.dnd.custom", t!("dnd-custom")).on_click(move |_, window, cx| {
                let view = view.clone();
                window.defer(cx, move |window, cx| {
                    view.update(cx, |this, cx| this.open_custom(window, cx))
                        .ok();
                });
            }),
        );
        let label = match self.until(cx) {
            Some(until) => format!("{label} · {until}"),
            None => label.to_string(),
        };
        MenuItem::submenu(id, label, durations).radio(self.account.presence == Presence::Dnd)
    }

    fn custom_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let end = self.custom_end(cx);
        let popup = dialog_popup("account.dnd.custom.popup", t!("dnd-custom-title"), cx)
            .child(dialog_title("account.dnd.custom.title", cx).child(t!("dnd-custom-title")))
            .child(
                dialog_description("account.dnd.custom.description", cx)
                    .child(t!("dnd-custom-hint")),
            )
            .child(
                div().pt(theme.space(2.)).child(
                    DateTimePicker::new("account.dnd.custom.when", &self.custom_end)
                        .aria_label(t!("dnd-custom-end")),
                ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .child(
                        Button::new("account.dnd.custom.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("account-cancel"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.custom.close(window, cx);
                            })),
                    )
                    .child(
                        Button::new("account.dnd.custom.save")
                            .variant(ButtonVariant::Default)
                            .label(t!("account-done"))
                            .disabled(end.is_none())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(end) = this.custom_end(cx) {
                                    this.set_presence(Presence::Dnd, Some(end), cx);
                                    this.custom.close(window, cx);
                                }
                            })),
                    ),
            );
        dialog("account.dnd.custom", &self.custom, popup, window, cx)
    }

    /// The sidebar footer's account button (spec §2.6): the avatar with
    /// its presence dot, the name, and under it the custom status or the
    /// presence word.
    fn trigger(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let palette = Palette::read(cx);
        let dot = match self.account.presence {
            Presence::Online => palette.sidebar_online,
            Presence::Away => palette.sidebar_away,
            Presence::Dnd => palette.sidebar_dnd,
            Presence::Offline | Presence::OutOfOffice => theme.colors.sidebar_muted_foreground(),
        };
        let initial: String = self.account.display_name.chars().take(1).collect();
        let status = self
            .account
            .status
            .as_ref()
            .map(|status| status.text.clone())
            .filter(|text| !text.is_empty());
        let line: SharedString = match (status, self.until(cx)) {
            (Some(text), _) => text,
            (None, Some(until)) => {
                format!("{} · {until}", presence_label(self.account.presence)).into()
            }
            (None, None) => presence_label(self.account.presence),
        };
        let avatar = div()
            .relative()
            .flex_shrink_0()
            .child(crate::avatars::with_picture(
                Avatar::new("account.avatar")
                    .size(AvatarSize::Sm)
                    .w(scaled(&theme, 26.))
                    .h(scaled(&theme, 26.))
                    .fallback(initial),
                &self.account.user_id,
                cx,
            ))
            .child(
                div()
                    .absolute()
                    .bottom(px(-1.))
                    .right(px(-1.))
                    .size(scaled(&theme, 10.))
                    .rounded_full()
                    .bg(dot)
                    .border_2()
                    .border_color(theme.colors.sidebar),
            );
        div()
            .flex()
            .items_center()
            .gap(theme.space(2.5))
            .min_w_0()
            .child(avatar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .text_left()
                    .child(
                        div()
                            .truncate()
                            .type_style(style::UI_STRONG, &theme)
                            .text_color(theme.colors.sidebar_foreground)
                            .child(self.account.display_name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .type_style(style::META, &theme)
                            .text_color(theme.colors.sidebar_muted_foreground())
                            .child(line),
                    ),
            )
    }

    fn status_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let has_status = self.account.status.is_some();
        let picker = self.status_picker.clone();
        let picker_open = self.status_picker_open;
        let emoji_size = scaled(&theme, 18.);
        let emoji_name = self.status_emoji.clone();
        let emoji_popover = popover("account.status.emoji.popover")
            .open(picker_open)
            .offset(px(6.))
            .trigger_with(move |_, _, cx| {
                Button::new("account.status.emoji")
                    .variant(ButtonVariant::Outline)
                    .size(ButtonSize::Icon)
                    .aria_label(t!("status-emoji", name = emoji_name.replace('_', " ")))
                    .child(custom_status::emoji(&emoji_name, emoji_size, cx))
                    .into_any_element()
            })
            .on_open_change(cx.listener(|this, open: &bool, window, cx| {
                if *open {
                    this.status_picker.update(cx, crate::emoji::prepare_picker);
                    this.status_picker_open = true;
                    cx.notify();
                } else {
                    this.close_status_picker(window, cx);
                }
            }))
            .content(move |_, window, cx| {
                picker.update(cx, |picker, cx| picker.open(window, cx));
                let theme = UiTheme::read(cx);
                div()
                    .rounded(theme.radius.xl)
                    .border_1()
                    .border_color(theme.colors.foreground.opacity(0.1))
                    .bg(theme.colors.popover)
                    .shadow(theme.shadows.md.to_vec())
                    .overflow_hidden()
                    .child(EmojiPicker::new(&picker).bordered(false))
            });
        let picks_date = self
            .status_duration
            .read(cx)
            .value()
            .is_some_and(|name| Duration::from_server(name) == Duration::DateAndTime);
        let picked_end = crate::when::picked(&self.status_end, &crate::clock::now(), cx);
        // With nothing typed, the recent statuses and Mattermost's
        // suggestions offer a one-click start.
        let empty = self.status_input.read(cx).value().trim().is_empty();
        let mut offers: Vec<(SharedString, SharedString, Duration)> = self
            .recent
            .iter()
            .take(5)
            // A recent picked date has passed or means nothing now; it
            // comes back as Today, as a start.
            .map(|status| {
                let duration = match status.duration {
                    Duration::DateAndTime => Duration::Today,
                    duration => duration,
                };
                (status.emoji.clone(), status.text.clone(), duration)
            })
            .collect();
        let recent_count = offers.len();
        for (emoji, text, duration) in custom_status::suggestions() {
            if !offers.iter().any(|(_, shown, _)| *shown == text) {
                offers.push((emoji.into(), text, duration));
            }
        }
        let offer = |index: usize,
                     (emoji, text, duration): (SharedString, SharedString, Duration),
                     cx: &mut Context<Self>| {
            let theme = UiTheme::read(cx).clone();
            let label = t!(
                "status-offer",
                text = text.to_string(),
                duration = duration.label().to_lowercase()
            );
            let (fill_emoji, fill_text) = (emoji.clone(), text.clone());
            Button::new(gpui_kit::ElementId::NamedInteger(
                "account.status.offer".into(),
                index as u64,
            ))
            .variant(ButtonVariant::Ghost)
            .aria_label(label)
            .w_full()
            .justify_start()
            .gap(theme.space(2.))
            .child(custom_status::emoji(&emoji, scaled(&theme, 16.), cx))
            .child(div().flex_1().min_w_0().truncate().text_left().child(text))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(theme.colors.muted_foreground)
                    .child(duration.label()),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.fill_status(fill_emoji.clone(), fill_text.clone(), duration, window, cx);
                let focus = this.status_input.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
                cx.notify();
            }))
        };
        let heading = |label: SharedString| {
            div()
                .pt(theme.space(2.))
                .px(theme.space(3.))
                .type_style(crate::style::LABEL, &theme)
                .text_color(theme.colors.muted_foreground)
                .child(label.to_uppercase())
        };
        let mut suggestions = div().flex().flex_col();
        if empty {
            for (index, item) in offers.into_iter().enumerate() {
                if index == 0 && recent_count > 0 {
                    suggestions = suggestions.child(heading(t!("status-recent")));
                }
                if index == recent_count {
                    suggestions = suggestions.child(heading(t!("status-suggestions")));
                }
                suggestions = suggestions.child(offer(index, item, cx));
            }
        }
        let popup = dialog_popup("account.status.popup", t!("status-title"), cx)
            .child(dialog_title("account.status.title", cx).child(t!("status-title")))
            .child(dialog_description("account.status.description", cx).child(t!("status-hint")))
            .child(
                div()
                    .pt(theme.space(2.))
                    .flex()
                    .items_end()
                    .gap(theme.space(2.))
                    .child(emoji_popover)
                    .child(
                        div().flex_1().child(
                            Field::new("account.status.input", &self.status_input)
                                .label(t!("status-field")),
                        ),
                    ),
            )
            .child(suggestions)
            .child(
                div()
                    .pt(theme.space(2.))
                    .flex()
                    .items_center()
                    .gap(theme.space(2.))
                    .child(
                        div()
                            .type_style(crate::style::UI, &theme)
                            .child(t!("status-clear-after")),
                    )
                    .child(div().w(scaled(&theme, metrics::FIELD_NARROW_WIDTH)).child(
                        Select::new(&self.status_duration).aria_label(t!("status-clear-after")),
                    )),
            )
            .when(picks_date, |popup| {
                popup.child(
                    DateTimePicker::new("account.status.when", &self.status_end)
                        .aria_label(t!("status-clears-at")),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .when(has_status, |row| {
                        row.child(
                            Button::new("account.status.clear-button")
                                .variant(ButtonVariant::Ghost)
                                .label(t!("status-clear"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.set_status(None, cx);
                                    this.status.close(window, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("account.status.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("account-cancel"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.status.close(window, cx);
                            })),
                    )
                    .child(
                        Button::new("account.status.save")
                            .variant(ButtonVariant::Default)
                            .label(t!("account-done"))
                            .disabled(picks_date && picked_end.is_none())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_status(window, cx);
                            })),
                    ),
            );
        let element = dialog("account.status", &self.status, popup, window, cx);
        if self.focus_status_input && self.status.is_open() {
            self.focus_status_input = false;
            let focus = self.status_input.read(cx).focus_handle(cx);
            window.on_next_frame(move |window, cx| window.focus(&focus, cx));
        }
        element
    }

    fn sign_out_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let popup = dialog_popup("account.sign-out.popup", t!("account-sign-out"), cx)
            .child(dialog_title("account.sign-out.title", cx).child(sign_out_title(cx)))
            .child(
                dialog_description("account.sign-out.description", cx)
                    .child(t!("account-sign-out-hint")),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .child(
                        alert_dialog_cancel("account.sign-out.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("account-cancel")),
                    )
                    .child(
                        alert_dialog_action("account.sign-out.confirm")
                            .variant(ButtonVariant::Destructive)
                            .label(t!("account-sign-out")),
                    ),
            );
        let view = cx.entity().downgrade();
        alert_dialog("account.sign-out", &self.sign_out, popup, window, cx).on_ok(
            move |_, _, cx| {
                view.update(cx, |_, cx| cx.emit(AccountEvent::SignOut)).ok();
                true
            },
        )
    }
}

impl AccountView {
    /// The "Sign out of {server}?" dialog the menu's Sign out opens, for
    /// the Sign out button in Preferences to open too (#160).
    pub fn sign_out_dialog_handle(&self) -> DialogHandle {
        self.sign_out.clone()
    }
}

/// "Sign out of chat.example.com?", naming the signed-in server, or
/// "Sign out of Matty?" when there is none on file.
fn sign_out_title(cx: &App) -> SharedString {
    let server = crate::settings::SettingsStore::try_global(cx)
        .and_then(|store| store.read(cx).get().account.clone())
        .map(|account| crate::live::url_host(&account.server).to_owned());
    t!(
        "account-sign-out-title",
        server = server.unwrap_or_else(|| "Matty".to_owned()) // i18n-ignore
    )
}

impl Render for AccountView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let name = self.account.display_name.to_string();
        let presence = presence_label(self.account.presence).to_lowercase();
        let label = match self.until(cx) {
            Some(until) => t!(
                "account-trigger-until",
                name = name,
                presence = presence,
                until = until.to_lowercase()
            ),
            None => t!("account-trigger", name = name, presence = presence),
        };
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .child(
                // The whole row up to the footer's buttons opens the menu,
                // not just the avatar and name.
                Menu::new(&self.menu, label)
                    .flex_1()
                    .min_w_0()
                    .trigger(self.trigger(cx))
                    .trigger_style_with(move |button| {
                        style_button(
                            button,
                            false,
                            ButtonVariant::Sidebar,
                            ButtonSize::Sm,
                            &theme,
                        )
                        .w_full()
                        .min_w_0()
                        .h(scaled(&theme, 40.))
                        .px(theme.space(1.5))
                        .justify_start()
                    }),
            )
            .child(self.status_dialog(window, cx))
            .child(self.custom_dialog(window, cx))
            .child(self.sign_out_dialog(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A menu item's click runs inside the menu's own update; choosing a
    /// presence from it must not panic (#613).
    #[gpui_kit::test]
    fn choosing_a_presence_from_the_menu_does_not_crash(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let window =
            cx.add_window(|window, cx| AccountView::new(shown(Presence::Online, None), window, cx));
        let view = window.root(cx).unwrap();
        cx.run_until_parked();
        for presence in [Presence::Away, Presence::Offline, Presence::Online] {
            cx.update(|cx| {
                let menu = view.read(cx).menu.clone();
                menu.update(cx, |_, cx| {
                    view.update(cx, |this, cx| this.set_presence(presence, None, cx));
                });
            });
            cx.run_until_parked();
            cx.update(|cx| assert_eq!(view.read(cx).account.presence, presence));
        }
    }

    fn shown(presence: Presence, dnd_end: Option<i64>) -> Account {
        Account {
            user_id: "u-arya".into(),
            display_name: "Arya".into(),
            username: "arya".into(),
            presence,
            status: None,
            dnd_end,
        }
    }

    #[test]
    fn a_reported_end_wins() {
        let account = shown(Presence::Online, None);
        assert_eq!(server_dnd_end(&account, Presence::Dnd, Some(10)), Some(10));
    }

    #[test]
    fn a_status_change_keeps_the_end() {
        let account = shown(Presence::Dnd, Some(10));
        assert_eq!(server_dnd_end(&account, Presence::Dnd, None), Some(10));
    }

    #[test]
    fn leaving_dnd_drops_the_end() {
        let account = shown(Presence::Dnd, Some(10));
        assert_eq!(server_dnd_end(&account, Presence::Online, None), None);
        let account = shown(Presence::Away, None);
        assert_eq!(server_dnd_end(&account, Presence::Dnd, None), None);
    }
}

/// The help pages the signed-in server links to (#1105).
#[derive(Clone, Default)]
pub struct ServerHelp(pub matty_api::HelpLinks);

impl gpui_kit::Global for ServerHelp {}

/// Help: messaging help, the keyboard shortcuts, and where the server's
/// admin set them, its own help, problem report, terms and privacy pages,
/// as the official client's Help menu offers them.
fn help_item(cx: &App) -> MenuItem {
    let shortcuts = |id: &'static str, label: SharedString| {
        MenuItem::new(id, label).on_click(|_, window, cx| {
            window.dispatch_action(Box::new(crate::actions::ShowShortcuts), cx);
        })
    };
    let links = cx
        .try_global::<ServerHelp>()
        .map(|help| help.0.clone())
        .unwrap_or_default();
    let about = cx.try_global::<crate::about::ServerAbout>();
    let any_link = links.any();
    let mut items = vec![
        MenuItem::new("account.help.messaging", t!("help-label")).on_click(|_, window, cx| {
            window.dispatch_action(Box::new(crate::messaging_help::ShowMessagingHelp), cx);
        }),
        shortcuts("account.help.shortcuts", t!("account-help-shortcuts")),
    ];
    if any_link {
        items.push(MenuItem::separator());
    }
    for (id, label, link) in [
        (
            "account.help.resources",
            t!("account-help-resources"),
            links.help,
        ),
        (
            "account.help.report",
            t!("account-help-report"),
            links.report_problem,
        ),
        ("account.help.terms", t!("account-help-terms"), links.terms),
        (
            "account.help.privacy",
            t!("account-help-privacy"),
            links.privacy,
        ),
    ] {
        if let Some(link) = link {
            items.push(MenuItem::new(id, label).on_click(move |_, _, cx| cx.open_url(&link)));
        }
    }
    if let Some(about) = about {
        items.push(MenuItem::separator());
        items.push(
            MenuItem::new(
                "account.help.about",
                t!("account-help-about", site = about.site.to_string()),
            )
            .on_click(|_, window, cx| {
                window.dispatch_action(Box::new(crate::about::ShowAbout), cx);
            }),
        );
    }
    MenuItem::submenu("account.help", t!("account-help-menu"), items)
}
