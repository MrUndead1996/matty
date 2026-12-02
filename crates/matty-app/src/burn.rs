//! Burn-on-read messages (licensed servers): a reader sees a hidden card
//! until they reveal it, then a countdown; when it runs out the message
//! is gone for them. The author sees their words with a way to delete
//! the message for everyone. Wording follows the official client.

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::channel::{Burn, Post};
use crate::style::{self, TypeStyleExt as _, metrics, scaled};
use crate::t;
use crate::ui::{
    button::{Button, ButtonSize, ButtonVariant},
    embed::MessageEmbed,
    theme::UiTheme,
};

/// What a pane asks the window to do about a burn-on-read post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BurnRequest {
    /// Reveal it, which starts the reader's countdown.
    Reveal(SharedString),
    /// Ask to burn it now: for the reader, or for everyone when `mine`.
    Now { post: SharedString, mine: bool },
    /// Its countdown ran out: drop the local copy.
    Expired(SharedString),
}

/// The revealed posts among `posts` and when each burns.
pub fn revealed<'a>(posts: impl IntoIterator<Item = &'a Post>) -> Vec<(SharedString, i64)> {
    posts
        .into_iter()
        .filter_map(|post| match post.burn {
            Some(Burn::Revealed { expire_at }) => Some((post.id.clone(), expire_at)),
            _ => None,
        })
        .collect()
}

/// A pane's once-a-second redraw while a revealed post counts down.
#[derive(Default)]
pub struct Ticker {
    task: Option<gpui_kit::Task<()>>,
    running: bool,
    /// Posts already reported as run out.
    reported: std::collections::HashSet<SharedString>,
}

impl Ticker {
    /// Starts ticking when `counting` is not empty; each tick has
    /// `refresh` redraw the rows and hands `report` the posts whose time
    /// ran out, once each, until none count down.
    pub fn watch<V: 'static>(
        &mut self,
        counting: &[(SharedString, i64)],
        cx: &mut gpui_kit::Context<V>,
        ticker: fn(&mut V) -> &mut Ticker,
        revealed_of: fn(&V) -> Vec<(SharedString, i64)>,
        refresh: fn(&mut V, &mut gpui_kit::Context<V>),
        report: fn(&mut V, SharedString, &mut gpui_kit::Context<V>),
    ) {
        if self.running || counting.iter().all(|(id, _)| self.reported.contains(id)) {
            return;
        }
        self.running = true;
        self.task = Some(cx.spawn(async move |this, cx| {
            loop {
                let going = this
                    .update(cx, |view, cx| {
                        let now = crate::channel::now_ms();
                        let mut counting = false;
                        for (id, expire_at) in revealed_of(view) {
                            if expire_at > now {
                                counting = true;
                            } else if ticker(view).reported.insert(id.clone()) {
                                report(view, id, cx);
                            }
                        }
                        refresh(view, cx);
                        if !counting {
                            ticker(view).running = false;
                        }
                        counting
                    })
                    .unwrap_or(false);
                if !going {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
            }
        }));
    }
}

/// `secs` as the official client words a burn duration: "10 mins",
/// "1 min", "less than 1 min".
pub fn duration_words(secs: u32) -> SharedString {
    match secs / 60 {
        0 => t!("burn-less-than-a-minute"),
        minutes => t!("burn-minutes", count = minutes),
    }
}

/// The countdown to `expire_at` at `now` (both in milliseconds), as a
/// clock: "4:05", or "1:02:03" from an hour.
pub fn countdown(expire_at: i64, now: i64) -> String {
    let secs = ((expire_at - now).max(0) + 999) / 1000;
    let (hours, minutes, seconds) = (secs / 3600, secs / 60 % 60, secs % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The composer's label for `secs`, as the official client's:
/// "BURN ON READ (5m)", "(1h)", "(1h 30m)".
pub fn composer_label(secs: u32) -> SharedString {
    let (hours, minutes) = (secs / 3600, secs / 60 % 60);
    match (hours, minutes) {
        (0, minutes) => t!("burn-label-minutes", minutes = minutes.max(1)),
        (hours, 0) => t!("burn-label-hours", hours = hours),
        (hours, minutes) => t!("burn-label-hours-minutes", hours = hours, minutes = minutes),
    }
}

/// The composer's flame button, which turns burn-on-read on or off for
/// the next message.
pub fn composer_button(
    id: &'static str,
    on: bool,
    secs: u32,
    toggle: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = UiTheme::read(cx);
    let tip = format!(
        "{}\n{}",
        t!("burn-button-title"),
        t!("burn-button-hint", minutes = (secs / 60).max(1))
    );
    style::tipped(
        gpui_kit::ElementId::Name(format!("{id}.tip").into()),
        SharedString::from(tip),
        Button::new(id)
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::IconSm)
            .aria_label(t!("burn-button-title"))
            .child(
                lucide(LucideIcon::Flame)
                    .size(scaled(theme, metrics::ICON))
                    .text_color(if on {
                        theme.colors.destructive
                    } else {
                        theme.colors.muted_foreground
                    }),
            )
            .on_click(move |_, window, cx| toggle(window, cx)),
    )
    .into_any_element()
}

/// Above the composer while burn-on-read is on: "BURN ON READ (5m)",
/// whose remove button turns it off.
pub fn composer_tag(
    id: &'static str,
    secs: u32,
    clear: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = UiTheme::read(cx);
    div()
        .pb(theme.space(2.))
        .flex()
        .child(
            crate::ui::tag::Tag::new(id, composer_label(secs))
                .icon(LucideIcon::Flame)
                .variant(crate::ui::tag::TagVariant::Destructive)
                .on_remove(move |_, window, cx| clear(window, cx)),
        )
        .into_any_element()
}

/// The hidden card a reader sees in place of the words.
pub fn concealed(
    id: impl Into<gpui_kit::ElementId>,
    button_id: impl Into<gpui_kit::ElementId>,
    author: &SharedString,
    duration: Option<u32>,
    reveal: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = UiTheme::read(cx).clone();
    let subtitle = duration.map(|secs| {
        t!(
            "burn-concealed-subtitle",
            time = duration_words(secs).to_string()
        )
    });
    MessageEmbed::new(id)
        .density(crate::channel::message_density(cx))
        .mt(theme.space(1.))
        .body(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(theme.space(3.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(2.))
                        .child(
                            lucide(LucideIcon::Flame)
                                .size(scaled(&theme, metrics::ICON))
                                .text_color(theme.colors.muted_foreground),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .child(t!("burn-concealed-title")),
                                )
                                .children(subtitle.map(|subtitle| {
                                    div()
                                        .type_style(style::META, &theme)
                                        .text_color(theme.colors.muted_foreground)
                                        .child(subtitle)
                                })),
                        ),
                )
                .child(
                    Button::new(button_id)
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::Sm)
                        .label(t!("burn-view-message"))
                        .aria_label(t!("burn-concealed-aria", author = author.to_string()))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            reveal(window, cx)
                        }),
                ),
        )
        .into_any_element()
}

/// The header chip: the reader's countdown, or the author's flame. A
/// click asks to delete the message now.
pub fn chip(
    id: impl Into<gpui_kit::ElementId>,
    burn: Burn,
    now: i64,
    burn_now: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Option<AnyElement> {
    let theme = UiTheme::read(cx).clone();
    let (label, tip) = match burn {
        Burn::Concealed => return None,
        Burn::Revealed { expire_at } => {
            let left = countdown(expire_at, now);
            (
                Some(left.clone()),
                format!(
                    "{}\n{}",
                    t!("burn-deletes-in", time = left),
                    t!("burn-delete-now-hint")
                ),
            )
        }
        Burn::Mine => (None, t!("burn-sender-delete").to_string()),
    };
    let muted = theme.colors.muted_foreground;
    let hover = theme.colors.destructive;
    let marker = div()
        .flex()
        .items_center()
        .gap(theme.space(1.))
        .type_style(style::META, &theme)
        .text_color(muted)
        .child(
            lucide(LucideIcon::Flame)
                .size(scaled(&theme, metrics::ICON_TINY))
                .text_color(muted),
        )
        .children(label);
    Some(
        style::tipped(id, SharedString::from(tip), marker)
            .cursor_pointer()
            .hover(move |this| this.text_color(hover))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                burn_now(window, cx)
            })
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_countdown_reads_as_a_clock() {
        assert_eq!(countdown(65_000, 0), "1:05");
        assert_eq!(countdown(600_000, 500), "10:00");
        assert_eq!(countdown(3_723_000, 0), "1:02:03");
        assert_eq!(countdown(0, 5_000), "0:00");
    }
}
