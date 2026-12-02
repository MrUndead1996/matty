//! A user's profile card (PLAN G9, M2 in §3), opened from an avatar in the
//! transcript: who they are, whether they are around, and the two things
//! people do from there: message them or mention them. "View profile"
//! opens the same in the right pane.

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::sidebar::Presence;
use crate::style::{self, Palette, TypeStyleExt as _, metrics, scaled};
use crate::t;
use crate::ui::{
    avatar::{Avatar, AvatarSize},
    button::{Button, ButtonSize, ButtonVariant},
    popover::popover_popup,
    theme::UiTheme,
};

/// What the card knows about a user; sync fills it from the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserProfile {
    /// The server's user id, which sync needs to open a direct message.
    pub user_id: SharedString,
    pub username: SharedString,
    pub display_name: SharedString,
    /// Job title or role, when the user set one.
    pub position: Option<SharedString>,
    pub presence: Presence,
    /// The custom status, when set and not expired (#221).
    pub status: Option<crate::custom_status::StatusLine>,
    /// The user's IANA time zone, such as `Europe/Berlin`, when they
    /// share one; the card shows the time there.
    pub time_zone: Option<SharedString>,
    /// BOT or GUEST beside the name, as in Mattermost (#992).
    pub tag: Option<AuthorTag>,
    /// The email address, when the server shares it (#1012).
    pub email: Option<SharedString>,
    /// When they were last active, in milliseconds since the epoch, while
    /// they are not online and share it; the card says "Last online …"
    /// when the server has `EnableLastActiveTime` on (#1052).
    pub last_active: Option<std::num::NonZeroI64>,
    /// First and last name, when set: the card's title whatever the
    /// name display setting, as in Mattermost.
    pub full_name: Option<SharedString>,
    /// System Admin, Team Admin or Channel Admin beside the username, as Mattermost's
    /// card shows it.
    pub role: Option<AdminRole>,
    /// The signed-in user's own card: Edit profile instead of Mention and
    /// Add to channel, as Mattermost's.
    pub own: bool,
    /// Custom profile attributes an admin defined (Enterprise), in order;
    /// `None` until loaded.
    pub attributes: Option<std::sync::Arc<[matty_api::models::ProfileAttribute]>>,
}

/// An admin role the profile card names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminRole {
    System,
    Team,
    Channel,
}

impl AdminRole {
    pub fn label(self) -> SharedString {
        match self {
            Self::System => t!("profile-role-system-admin"),
            Self::Team => t!("profile-role-team-admin"),
            Self::Channel => t!("profile-role-channel-admin"),
        }
    }
}

/// The kind of account a name belongs to, when it is not a member's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthorTag {
    Bot,
    Guest,
    /// On the server's out-of-office reply.
    AutoReply,
    /// From another server, through a shared channel: a mark, not a chip,
    /// as in Mattermost.
    Remote,
}

impl AuthorTag {
    pub fn of(user: &matty_api::models::User) -> Option<Self> {
        if user.is_bot {
            Some(Self::Bot)
        } else if !user.remote_id.is_empty() {
            Some(Self::Remote)
        } else if user
            .roles
            .split_whitespace()
            .any(|role| role == "system_guest")
        {
            Some(Self::Guest)
        } else {
            None
        }
    }

    /// The tag as shown: none for a guest when the admin turned guest
    /// tags off (`HideGuestTags`).
    pub fn shown(user: &matty_api::models::User, guest_tags: bool) -> Option<Self> {
        Self::of(user).filter(|tag| guest_tags || *tag != Self::Guest)
    }

    pub fn label(self) -> SharedString {
        match self {
            Self::Bot => t!("author-tag-bot"),
            Self::Guest => t!("author-tag-guest"),
            Self::AutoReply => t!("author-tag-auto-reply"),
            Self::Remote => t!("author-tag-remote"),
        }
    }
}

/// The small BOT or GUEST tag after a name.
pub fn author_tag(tag: AuthorTag, cx: &App) -> gpui_kit::AnyElement {
    if tag == AuthorTag::Remote {
        use crate::ui::tooltip::AnchoredTooltip as _;
        let theme = UiTheme::read(cx);
        return div()
            .id("author.remote")
            .flex_shrink_0()
            .flex()
            .child(
                lucide(LucideIcon::Blend)
                    .size(scaled(theme, metrics::ICON_SMALL))
                    .text_color(theme.colors.muted_foreground),
            )
            .anchored_tooltip(move |_, cx| crate::ui::tooltip::text_tooltip(tag.label(), cx))
            .into_any_element();
    }
    tag_chip(tag.label(), cx).into_any_element()
}

fn tag_chip(label: SharedString, cx: &App) -> gpui_kit::Div {
    let theme = UiTheme::read(cx);
    div()
        .flex_shrink_0()
        .px(theme.space(1.))
        .rounded(theme.radius.sm)
        .bg(theme.colors.muted)
        .text_color(theme.colors.muted_foreground)
        .text_size(theme.text(10.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(label)
}

/// The time now in `zone`, the way the user's clock setting prints times;
/// `None` for a zone this system does not know.
pub fn local_time(zone: &str, clock: crate::settings::ClockFormat) -> Option<String> {
    let zone = jiff::tz::TimeZone::get(zone).ok()?;
    let now = jiff::Timestamp::now().to_zoned(zone);
    Some(clock.format(now.hour() as u16 * 60 + now.minute() as u16))
}

/// How far `zone`'s clock runs from the viewer's, as Mattermost's profile
/// card words it: "5.5 hr ahead", "3 hr behind"; `None` when the two clocks
/// agree or `zone` is unknown.
pub fn time_apart(
    zone: &str,
    viewer: &jiff::tz::TimeZone,
    at: jiff::Timestamp,
) -> Option<SharedString> {
    let theirs = jiff::tz::TimeZone::get(zone).ok()?.to_offset(at).seconds();
    let ours = viewer.to_offset(at).seconds();
    let minutes = (theirs - ours) / 60;
    if minutes == 0 {
        return None;
    }
    let hours = minutes.unsigned_abs() as f64 / 60.;
    let hours = if minutes % 60 == 0 {
        format!("{hours:.0}")
    } else {
        format!("{}", (hours * 100.).round() / 100.)
    };
    Some(if minutes > 0 {
        t!("profile-time-ahead", hours = hours)
    } else {
        t!("profile-time-behind", hours = hours)
    })
}

/// The zone this device is set to, by its IANA name.
pub fn device_zone() -> Option<String> {
    jiff::tz::TimeZone::system().iana_name().map(str::to_owned)
}

/// Every zone a user may pick, by IANA name, sorted.
pub fn zones() -> &'static [&'static str] {
    static ZONES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    ZONES.get_or_init(|| {
        let mut zones: Vec<&'static str> = jiff::tz::db()
            .available()
            .map(|name| &*Box::leak(name.as_str().to_owned().into_boxed_str()))
            .filter(|name| name.contains('/') && !name.starts_with("Etc/")) // i18n-ignore: a zone prefix
            .collect();
        zones.sort_unstable();
        zones.dedup();
        zones
    })
}

/// The `timezone` props that tell the server the device's zone, as the
/// official clients send at start (#1016): `None` when the user picked a
/// zone by hand or the server already has this one.
pub fn automatic_zone_update(
    props: &std::collections::HashMap<String, String>,
    device: &str,
) -> Option<std::collections::HashMap<String, String>> {
    let automatic = props.get("useAutomaticTimezone").map(String::as_str);
    if automatic == Some("false") || device.is_empty() {
        return None;
    }
    if automatic == Some("true")
        && props.get("automaticTimezone").map(String::as_str) == Some(device)
    {
        return None;
    }
    let mut next = props.clone();
    next.insert("useAutomaticTimezone".into(), "true".into());
    next.insert("automaticTimezone".into(), device.into());
    next.entry("manualTimezone".into()).or_default();
    Some(next)
}

/// The zone a user's `timezone` props name: the automatic one when they
/// chose it, else the manual one; `None` when neither is set.
pub fn time_zone(props: &std::collections::HashMap<String, String>) -> Option<SharedString> {
    let automatic = props
        .get("useAutomaticTimezone")
        .is_some_and(|v| v == "true");
    let key = if automatic {
        "automaticTimezone"
    } else {
        "manualTimezone"
    };
    props
        .get(key)
        .filter(|zone| !zone.is_empty())
        .map(|zone| SharedString::from(zone.clone()))
}

impl UserProfile {
    pub fn presence_label(&self) -> SharedString {
        crate::account::presence_label(self.presence)
    }
}

/// "Last online 5 min ago", "… 3 hr ago", "… yesterday" or "… on
/// November 20", as Mattermost words it; `None` within the last minute,
/// when Mattermost says nothing.
pub fn last_online(at: i64, now: &jiff::Zoned) -> Option<SharedString> {
    let ago = now.timestamp().as_millisecond() - at;
    let minute = 60 * 1000;
    let hour = 60 * minute;
    if ago <= minute {
        None
    } else if ago < hour {
        Some(t!("profile-last-online-minutes", minutes = ago / minute))
    } else if ago < 24 * hour {
        Some(t!("profile-last-online-hours", hours = ago / hour))
    } else if ago < 48 * hour {
        Some(t!("profile-last-online-yesterday"))
    } else {
        let then = jiff::Timestamp::from_millisecond(at)
            .ok()?
            .to_zoned(now.time_zone().clone());
        let format = if then.year() == now.year() {
            "%B %-d"
        } else {
            "%B %-d, %Y"
        };
        Some(t!(
            "profile-last-online-date",
            date = then.strftime(format).to_string()
        ))
    }
}

/// A card action: the view that opens the card decides what it does.
pub type ProfileAction = Box<dyn Fn(&mut Window, &mut App)>;

/// The card's actions, wired by the view that opens it.
pub struct ProfileActions {
    pub on_message: ProfileAction,
    /// Mention, or on the user's own card Edit profile, which callers do
    /// by closing the card and dispatching [`EditProfile`].
    pub on_mention: ProfileAction,
    /// "View profile", which opens the profile in the right pane; `None`
    /// where the profile is already the pane.
    pub on_view: Option<ProfileAction>,
    /// "Add to channel", which picks one of the team's channels for the
    /// person to join (#212); `None` for the user's own card.
    pub on_add_to_channel: Option<ProfileAction>,
    /// "Set a status" on the user's own card while they have none, which
    /// callers do by closing the card and dispatching [`SetStatus`].
    pub on_set_status: Option<ProfileAction>,
}

gpui_kit::actions!(
    profile,
    [
        /// Open "Edit profile", from the user's own profile card.
        EditProfile,
        /// Open the custom status dialog, from the user's own profile card.
        SetStatus,
    ]
);

/// "Add to channel" as a quiet button, on the card and the pane (#212).
fn add_to_channel(id: &SharedString, on_add: ProfileAction, cx: &App) -> Button {
    let theme = UiTheme::read(cx).clone();
    Button::new(gpui_kit::ElementId::Name(
        format!("profile.{id}.add-to-channel").into(),
    ))
    .variant(ButtonVariant::Ghost)
    .size(ButtonSize::Sm)
    .aria_label(t!("profile-add-to-channel"))
    .child(
        lucide(LucideIcon::UserPlus)
            .size(scaled(&theme, metrics::ICON))
            .text_color(theme.colors.foreground),
    )
    .child(t!("profile-add-to-channel"))
    .on_click(move |_, window, cx| on_add(window, cx))
}

fn presence_color(profile: &UserProfile, theme: &UiTheme, palette: &Palette) -> gpui_kit::Rgba {
    match profile.presence {
        Presence::Online => palette.online,
        Presence::Away => palette.away,
        Presence::Dnd => palette.dnd,
        Presence::Offline | Presence::OutOfOffice => theme.colors.muted_foreground,
    }
}

/// The avatar with its presence dot, the name, the username and, when
/// `position` is set, the position. `surface` is what the dot's ring cuts
/// out of.
fn identity(
    id: &SharedString,
    profile: &UserProfile,
    (surface, foreground): (gpui_kit::Rgba, gpui_kit::Rgba),
    position: bool,
    cx: &App,
) -> gpui_kit::Div {
    let theme = UiTheme::read(cx).clone();
    let dot = presence_color(profile, &theme, &Palette::read(cx));
    let initial: String = profile.display_name.chars().take(1).collect();
    div()
        .flex()
        .items_center()
        .gap(theme.space(3.))
        .child(
            div()
                .relative()
                .flex_shrink_0()
                .child(crate::avatars::with_picture(
                    Avatar::new(gpui_kit::ElementId::Name(
                        format!("profile.{id}.avatar").into(),
                    ))
                    .size(AvatarSize::Lg)
                    .fallback(initial)
                    .aria_label(profile.display_name.clone()),
                    &profile.user_id,
                    cx,
                ))
                .child(
                    div()
                        .absolute()
                        .bottom(px(-1.))
                        .right(px(-1.))
                        .size(scaled(&theme, 12.))
                        .rounded_full()
                        .bg(dot)
                        .border_2()
                        .border_color(surface),
                ),
        )
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme.space(0.5))
                .child(
                    div()
                        .type_style(style::TITLE, &theme)
                        .text_color(foreground)
                        .truncate()
                        .child(
                            profile
                                .full_name
                                .clone()
                                .unwrap_or_else(|| profile.display_name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(1.5))
                        .type_style(style::META, &theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(format!("@{}", profile.username))
                        .children(profile.tag.map(|tag| author_tag(tag, cx)))
                        .children(profile.role.map(|role| tag_chip(role.label(), cx))),
                )
                .children(
                    profile
                        .position
                        .clone()
                        .filter(|_| position)
                        .map(|position| {
                            div()
                                .type_style(style::UI, &theme)
                                .text_color(foreground)
                                .child(position)
                        }),
                ),
        )
}

/// Presence (with the custom status) and local time, one per line.
fn details(profile: &UserProfile, on_set_status: Option<ProfileAction>, cx: &App) -> gpui_kit::Div {
    let theme = UiTheme::read(cx).clone();
    let dot = presence_color(profile, &theme, &Palette::read(cx));
    let detail = |glyph: gpui_kit::AnyElement, text: String| {
        div()
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .child(
                div()
                    .w(scaled(&theme, metrics::ICON_SMALL))
                    .flex()
                    .justify_center()
                    .child(glyph),
            )
            .child(
                div()
                    .type_style(style::UI, &theme)
                    .text_color(theme.colors.foreground)
                    .child(text),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap(theme.space(1.5))
        .child(
            detail(
                div()
                    .size(scaled(&theme, 8.))
                    .rounded_full()
                    .bg(dot)
                    .into_any_element(),
                profile.presence_label().to_string(),
            )
            .children(
                profile
                    .last_active
                    .filter(|_| crate::priority::Features::read(cx).last_active)
                    .and_then(|at| last_online(at.get(), &crate::clock::now()))
                    .map(|label| {
                        div()
                            .type_style(style::UI, &theme)
                            .text_color(theme.colors.muted_foreground)
                            .child(format!("· {label}"))
                    }),
            ),
        )
        .children(profile.status.as_ref().map(|status| {
            let until = status.until_label(
                &crate::clock::now(),
                crate::settings::ClockFormat::current(cx),
            );
            div()
                .flex()
                .items_center()
                .gap(theme.space(2.))
                .child(
                    div()
                        .w(scaled(&theme, metrics::ICON_SMALL))
                        .flex()
                        .justify_center()
                        .child(crate::custom_status::emoji(
                            &status.emoji,
                            scaled(&theme, metrics::ICON_SMALL),
                            cx,
                        )),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .gap(theme.space(1.5))
                        .type_style(style::UI, &theme)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.colors.foreground)
                                .child(status.text.clone()),
                        )
                        .children(until.map(|until| {
                            div()
                                .flex_shrink_0()
                                .text_color(theme.colors.muted_foreground)
                                .child(until)
                        })),
                )
        }))
        .when_some(
            on_set_status.filter(|_| profile.own && profile.status.is_none()),
            |details, on_set_status| {
                // As the webapp's own card, which offers a status when none is set.
                details.child(
                    div()
                        .id("profile.set-status")
                        .role(gpui_kit::Role::Button)
                        .aria_label(t!("profile-set-status"))
                        .cursor_pointer()
                        .on_click(move |_, window, cx| on_set_status(window, cx))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(theme.space(2.))
                                .child(
                                    div()
                                        .w(scaled(&theme, metrics::ICON_SMALL))
                                        .flex()
                                        .justify_center()
                                        .child(
                                            lucide(LucideIcon::FaceSlightlySmilingPlus)
                                                .size(scaled(&theme, metrics::ICON_SMALL))
                                                .text_color(theme.colors.muted_foreground),
                                        ),
                                )
                                .child(
                                    div()
                                        .type_style(style::UI, &theme)
                                        .text_color(theme.colors.primary)
                                        .child(t!("profile-set-status")),
                                ),
                        ),
                )
            },
        )
        .children(profile.email.clone().map(|email| {
            let address = email.clone();
            div()
                .id("profile.email")
                .role(gpui_kit::Role::Link)
                .aria_label(t!("profile-email-send", email = email.to_string()))
                .cursor_pointer()
                .on_click(move |_, _, cx| cx.open_url(&format!("mailto:{address}")))
                .child(detail(
                    lucide(LucideIcon::Mail)
                        .size(scaled(&theme, metrics::ICON_SMALL))
                        .text_color(theme.colors.muted_foreground)
                        .into_any_element(),
                    email.to_string(),
                ))
        }))
        .children(
            profile
                .time_zone
                .as_ref()
                .and_then(|zone| {
                    let time = local_time(zone, crate::settings::ClockFormat::current(cx))?;
                    Some(
                        match time_apart(zone, &crate::clock::zone(), jiff::Timestamp::now()) {
                            Some(apart) => t!(
                                "profile-local-time-apart",
                                time = time,
                                apart = apart.to_string()
                            ),
                            None => t!("profile-local-time", time = time),
                        },
                    )
                })
                .map(|time| {
                    detail(
                        lucide(LucideIcon::Clock)
                            .size(scaled(&theme, metrics::ICON_SMALL))
                            .text_color(theme.colors.muted_foreground)
                            .into_any_element(),
                        time.to_string(),
                    )
                }),
        )
}

/// Message and Mention, side by side; on the user's own profile, Edit
/// profile and Message, as Mattermost's card has no Mention for yourself.
fn buttons(
    id: &SharedString,
    own: bool,
    on_message: ProfileAction,
    on_mention: ProfileAction,
    cx: &App,
) -> gpui_kit::Div {
    let theme = UiTheme::read(cx).clone();
    if own {
        return div()
            .flex()
            .gap(theme.space(2.))
            .pt(theme.space(1.))
            .child(
                Button::new(gpui_kit::ElementId::Name(
                    format!("profile.{id}.edit").into(),
                ))
                .variant(ButtonVariant::Default)
                .size(ButtonSize::Sm)
                .aria_label(t!("profile-edit-title"))
                .flex_1()
                .child(
                    lucide(LucideIcon::Pencil)
                        .size(scaled(&theme, metrics::ICON))
                        .text_color(theme.colors.primary_foreground),
                )
                .child(t!("profile-edit-title"))
                .on_click(move |_, window, cx| on_mention(window, cx)),
            )
            .child(
                Button::new(gpui_kit::ElementId::Name(
                    format!("profile.{id}.message").into(),
                ))
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Sm)
                .aria_label(t!("profile-message-yourself"))
                .flex_1()
                .child(
                    lucide(LucideIcon::MessageSquare)
                        .size(scaled(&theme, metrics::ICON))
                        .text_color(theme.colors.foreground),
                )
                .child(t!("profile-message"))
                .on_click(move |_, window, cx| on_message(window, cx)),
            );
    }
    div()
        .flex()
        .gap(theme.space(2.))
        .pt(theme.space(1.))
        .child(
            Button::new(gpui_kit::ElementId::Name(
                format!("profile.{id}.message").into(),
            ))
            .variant(ButtonVariant::Default)
            .size(ButtonSize::Sm)
            .aria_label(t!("profile-message"))
            .flex_1()
            .child(
                lucide(LucideIcon::MessageSquare)
                    .size(scaled(&theme, metrics::ICON))
                    .text_color(theme.colors.primary_foreground),
            )
            .child(t!("profile-message"))
            .on_click(move |_, window, cx| on_message(window, cx)),
        )
        .child(
            Button::new(gpui_kit::ElementId::Name(
                format!("profile.{id}.mention").into(),
            ))
            .variant(ButtonVariant::Outline)
            .size(ButtonSize::Sm)
            .aria_label(t!("profile-mention"))
            .flex_1()
            .child(
                lucide(LucideIcon::AtSign)
                    .size(scaled(&theme, metrics::ICON))
                    .text_color(theme.colors.foreground),
            )
            .child(t!("profile-mention"))
            .on_click(move |_, window, cx| on_mention(window, cx)),
        )
}

/// The popover body for `profile`.
pub fn profile_card(
    id: &SharedString,
    profile: &UserProfile,
    actions: ProfileActions,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = UiTheme::read(cx).clone();
    let ProfileActions {
        on_message,
        on_mention,
        on_view,
        on_add_to_channel,
        on_set_status,
    } = actions;
    popover_popup(
        gpui_kit::ElementId::Name(format!("profile.{id}").into()),
        t!(
            "profile-card-label",
            name = profile.display_name.to_string()
        ),
        cx,
    )
    .p(theme.space(4.))
    .gap(theme.space(3.))
    .child(identity(
        id,
        profile,
        (theme.colors.popover, theme.colors.popover_foreground),
        true,
        cx,
    ))
    .child(details(profile, on_set_status, cx))
    .children(attributes(id, profile, cx))
    .child(buttons(id, profile.own, on_message, on_mention, cx))
    .when(on_view.is_some() || on_add_to_channel.is_some(), |card| {
        card.child(
            div()
                .flex()
                .gap(theme.space(2.))
                .children(on_view.map(|on_view| {
                    Button::new(gpui_kit::ElementId::Name(
                        format!("profile.{id}.view").into(),
                    ))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .aria_label(t!("profile-view"))
                    .child(t!("profile-view"))
                    .on_click(move |_, window, cx| on_view(window, cx))
                }))
                .children(on_add_to_channel.map(|on_add| add_to_channel(id, on_add, cx))),
        )
    })
}

/// The custom profile attributes an admin defined, each its label over its
/// value, as Mattermost's card lists them; phone numbers, web addresses
/// and email addresses open.
fn attributes(id: &SharedString, profile: &UserProfile, cx: &App) -> Option<gpui_kit::Div> {
    use matty_api::models::ProfileValueKind;
    let attributes = profile
        .attributes
        .as_ref()
        .filter(|list| !list.is_empty())?;
    let theme = UiTheme::read(cx).clone();
    Some(
        div()
            .flex()
            .flex_col()
            .gap(theme.space(2.))
            .children(attributes.iter().enumerate().map(|(index, attribute)| {
                let link = match attribute.kind {
                    _ if attribute.value.is_empty() => None,
                    ProfileValueKind::Text => None,
                    ProfileValueKind::Phone => Some(format!("tel:{}", attribute.value)),
                    ProfileValueKind::Email => Some(format!("mailto:{}", attribute.value)),
                    ProfileValueKind::Url if attribute.value.contains("://") => {
                        Some(attribute.value.clone())
                    }
                    ProfileValueKind::Url => Some(format!("https://{}", attribute.value)),
                };
                let value = match attribute.value.as_str() {
                    "" => "—".to_owned(),
                    value => value.to_owned(),
                };
                div()
                    .id(gpui_kit::ElementId::Name(
                        format!("{id}.attribute.{index}").into(),
                    ))
                    .flex()
                    .flex_col()
                    .gap(theme.space(0.5))
                    .child(
                        div()
                            .type_style(style::META, &theme)
                            .text_color(theme.colors.muted_foreground)
                            .child(attribute.label.clone()),
                    )
                    .child(
                        div()
                            .type_style(style::UI, &theme)
                            .text_color(if link.is_some() {
                                theme.colors.primary
                            } else {
                                theme.colors.foreground
                            })
                            .child(value),
                    )
                    .when_some(link, |row, link| {
                        row.role(gpui_kit::Role::Link)
                            .cursor_pointer()
                            .on_click(move |_, _, cx| cx.open_url(&link))
                    })
            })),
    )
}

/// The profile as the right pane shows it (#212): the card's contents with
/// room to breathe, and the position and time zone as labelled fields.
pub fn profile_pane(
    profile: &UserProfile,
    on_message: ProfileAction,
    on_mention: ProfileAction,
    on_add_to_channel: Option<ProfileAction>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = UiTheme::read(cx).clone();
    let id: SharedString = format!("pane.{}", profile.user_id).into();
    let field = |label: SharedString, value: SharedString| {
        div()
            .flex()
            .flex_col()
            .gap(theme.space(0.5))
            .child(
                div()
                    .type_style(style::META, &theme)
                    .text_color(theme.colors.muted_foreground)
                    .child(label),
            )
            .child(
                div()
                    .type_style(style::UI, &theme)
                    .text_color(theme.colors.foreground)
                    .child(value),
            )
    };
    div()
        .id(gpui_kit::ElementId::Name(id.clone()))
        .size_full()
        .overflow_y_scroll()
        .p(theme.space(4.))
        .flex()
        .flex_col()
        .gap(theme.space(4.))
        .child(identity(
            &id,
            profile,
            (theme.colors.background, theme.colors.foreground),
            false,
            cx,
        ))
        .child(buttons(&id, profile.own, on_message, on_mention, cx))
        .children(
            on_add_to_channel.map(|on_add| div().flex().child(add_to_channel(&id, on_add, cx))),
        )
        .child(details(
            profile,
            Some(Box::new(|window, cx| {
                window.dispatch_action(Box::new(SetStatus), cx)
            })),
            cx,
        ))
        .children(attributes(&id, profile, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(3.))
                .pt(theme.space(3.))
                .border_t(style::hairline())
                .border_color(theme.colors.border)
                .children(
                    profile
                        .position
                        .clone()
                        .map(|position| field(t!("profile-position"), position)),
                )
                .children(
                    profile
                        .time_zone
                        .clone()
                        .map(|zone| field(t!("profile-time-zone"), zone.replace('_', " ").into())),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn bots_guests_and_remote_people_are_tagged() {
        let user = |is_bot: bool, roles: &str| matty_api::models::User {
            is_bot,
            roles: roles.into(),
            ..Default::default()
        };
        assert_eq!(
            AuthorTag::of(&user(true, "system_user")),
            Some(AuthorTag::Bot)
        );
        assert_eq!(
            AuthorTag::of(&user(false, "system_guest")),
            Some(AuthorTag::Guest)
        );
        assert_eq!(
            AuthorTag::of(&user(false, "system_user system_admin")),
            None
        );
        let remote = matty_api::models::User {
            remote_id: "other-server".into(),
            ..user(false, "system_user")
        };
        assert_eq!(AuthorTag::of(&remote), Some(AuthorTag::Remote));
        assert_eq!(AuthorTag::shown(&user(false, "system_guest"), false), None);
        assert_eq!(
            AuthorTag::shown(&user(true, "system_user"), false),
            Some(AuthorTag::Bot)
        );
    }

    #[test]
    fn the_device_zone_is_sent_unless_one_was_picked() {
        let props = |auto: &str, automatic: &str| {
            HashMap::from([
                ("useAutomaticTimezone".to_string(), auto.to_string()),
                ("automaticTimezone".to_string(), automatic.to_string()),
                ("manualTimezone".to_string(), "Asia/Tokyo".to_string()),
            ])
        };
        assert_eq!(
            automatic_zone_update(&props("true", "Europe/Berlin"), "Europe/Berlin"),
            None
        );
        assert_eq!(
            automatic_zone_update(&props("false", ""), "Europe/Berlin"),
            None
        );
        let next = automatic_zone_update(&props("true", "Europe/Berlin"), "Asia/Kolkata").unwrap();
        assert_eq!(next["automaticTimezone"], "Asia/Kolkata");
        assert_eq!(next["manualTimezone"], "Asia/Tokyo");
        let next = automatic_zone_update(&HashMap::new(), "Asia/Kolkata").unwrap();
        assert_eq!(next["useAutomaticTimezone"], "true");
        assert!(zones().contains(&"Europe/Berlin"));
    }

    #[test]
    fn the_zone_is_the_one_the_user_chose() {
        let props = |auto: &str, automatic: &str, manual: &str| {
            HashMap::from([
                ("useAutomaticTimezone".to_string(), auto.to_string()),
                ("automaticTimezone".to_string(), automatic.to_string()),
                ("manualTimezone".to_string(), manual.to_string()),
            ])
        };
        assert_eq!(
            time_zone(&props("true", "Europe/Berlin", "Asia/Tokyo")).as_deref(),
            Some("Europe/Berlin")
        );
        assert_eq!(
            time_zone(&props("false", "Europe/Berlin", "Asia/Tokyo")).as_deref(),
            Some("Asia/Tokyo")
        );
        assert_eq!(time_zone(&props("false", "Europe/Berlin", "")), None);
        assert_eq!(time_zone(&HashMap::new()), None);
    }

    #[test]
    fn last_online_reads_like_mattermost() {
        let now: jiff::Zoned = "2026-11-23T09:00:00+00:00[UTC]".parse().unwrap();
        let at = |minutes: i64| now.timestamp().as_millisecond() - minutes * 60 * 1000;
        let label = |minutes| last_online(at(minutes), &now).map(|label| label.to_string());
        assert_eq!(label(0), None, "nothing within the last minute");
        assert_eq!(label(5).as_deref(), Some("Last online 5 min ago"));
        assert_eq!(label(3 * 60 + 10).as_deref(), Some("Last online 3 hr ago"));
        assert_eq!(label(30 * 60).as_deref(), Some("Last online yesterday"));
        assert_eq!(
            label(3 * 24 * 60).as_deref(),
            Some("Last online November 20")
        );
        assert_eq!(
            label(400 * 24 * 60).as_deref(),
            Some("Last online October 19, 2025")
        );
    }

    #[test]
    fn local_time_follows_the_clock_setting() {
        use crate::settings::ClockFormat;
        let time = local_time("UTC", ClockFormat::TwentyFourHour).unwrap();
        assert_eq!(time.len(), 5, "{time}");
        let time = local_time("UTC", ClockFormat::TwelveHour).unwrap();
        assert!(time.ends_with("AM") || time.ends_with("PM"), "{time}");
        assert_eq!(local_time("Not/AZone", ClockFormat::TwentyFourHour), None);
    }

    #[test]
    fn time_apart_reads_like_mattermost() {
        let utc = jiff::tz::TimeZone::UTC;
        let at = jiff::Timestamp::from_second(1_790_000_000).unwrap();
        let apart = |zone| time_apart(zone, &utc, at).map(|apart| apart.to_string());
        assert_eq!(apart("Asia/Kolkata").as_deref(), Some("5.5 hr ahead"));
        assert_eq!(apart("Asia/Kathmandu").as_deref(), Some("5.75 hr ahead"));
        assert_eq!(apart("America/Chicago").as_deref(), Some("5 hr behind"));
        assert_eq!(apart("Etc/UTC"), None, "same clock");
        assert_eq!(apart("Not/AZone"), None);
    }
}
