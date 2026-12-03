//! The formatting toolbar (#219): strikethrough, link, quote, lists and
//! headings in a row above the composer, shown with the toolbar's
//! "Formatting" toggle and kept as a setting. Every button runs the same
//! code as its shortcut, so a second press takes the format off again.
//! Preview (Cmd/Ctrl+Alt+P) shows the message as it will post.

use std::ops::Range;

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{ChannelView, unwrap_selection};
use crate::settings::SettingsStore;
use crate::style::{self, metrics, scaled};
use crate::t;
use crate::ui::button::{Button, ButtonSize, ButtonVariant, style_button};
use crate::ui::composer::ComposerState;
use crate::ui::menu::{Menu, MenuItem, MenuState};
use crate::ui::theme::UiTheme;

/// Wraps the composer's selection in `before` and `after`, or takes them
/// off when it is already wrapped (#115). The format shortcuts and the
/// toolbar buttons share it.
pub(crate) fn toggle_format(
    composer: &mut ComposerState,
    before: &str,
    after: &str,
    window: &mut Window,
    cx: &mut Context<ComposerState>,
) {
    let value = composer.value(cx);
    if let Some((wrapped, selection)) =
        unwrap_selection(&value, composer.selection(cx), before, after)
    {
        let inside = value[wrapped.start + before.len()..wrapped.end - after.len()].to_string();
        composer.input().update(cx, |input, cx| {
            input.set_selected_range(wrapped, cx);
            input.replace(inside, window, cx);
            input.set_selected_range(selection, cx);
        });
        return;
    }
    composer.wrap_selection(before, after, window, cx);
    if after == "](url)" {
        // The link's `url` is selected, ready to paste over.
        let end = composer.selection(cx).end;
        composer.set_selection(end + 2..end + 5, cx);
    }
}

/// What pasting `pasted` over `selected` makes, as the web app does: a
/// web address pasted over text that is not one links the text,
/// `[text](address)`. `None` pastes as usual.
pub(crate) fn paste_link(selected: &str, pasted: &str) -> Option<String> {
    let url = pasted.trim();
    let is_url = |text: &str| {
        (text.starts_with("https://") || text.starts_with("http://"))
            && !text.contains(char::is_whitespace)
    };
    if !is_url(url) || selected.trim().is_empty() || selected.contains('\n') {
        return None;
    }
    if is_url(selected.trim()) {
        return None;
    }
    // Spaces at the selection's edges stay outside the link.
    let text = selected.trim();
    let start = selected.len() - selected.trim_start().len();
    let end = start + text.len();
    Some(format!(
        "{}[{text}]({url}){}",
        &selected[..start],
        &selected[end..]
    ))
}

/// Pastes a web address over the composer's selected text as a link to it
/// (see [`paste_link`]); `false` leaves the paste to the composer.
pub(crate) fn paste_link_over_selection(
    composer: &Entity<ComposerState>,
    item: &gpui_kit::ClipboardItem,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(pasted) = item.text() else {
        return false;
    };
    composer.update(cx, |composer, cx| {
        let selection = composer.selection(cx);
        if selection.is_empty() {
            return false;
        }
        let value = composer.value(cx);
        let Some(link) = value
            .get(selection)
            .and_then(|selected| paste_link(selected, &pasted))
        else {
            return false;
        };
        composer
            .input()
            .update(cx, |input, cx| input.replace(link, window, cx));
        true
    })
}

/// A block format that starts each line: a quote or a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineFormat {
    Quote,
    Bullets,
    Numbers,
}

impl LineFormat {
    /// The marker the `index`th selected line starts with.
    fn marker(self, index: usize) -> String {
        match self {
            Self::Quote => "> ".into(),
            Self::Bullets => "- ".into(),
            Self::Numbers => format!("{}. ", index + 1),
        }
    }

    /// The marker `line` already starts with, if it has this format's.
    fn existing(self, line: &str) -> Option<usize> {
        match self {
            Self::Quote => line.starts_with("> ").then_some(2),
            Self::Bullets => line.starts_with("- ").then_some(2),
            Self::Numbers => {
                let digits = line.chars().take_while(char::is_ascii_digit).count();
                (digits > 0 && line[digits..].starts_with(". ")).then_some(digits + 2)
            }
        }
    }
}

/// The lines `selection` touches in `value`, each marked with `format`, or
/// unmarked when every one of them already is: the range of whole lines to
/// replace, its new text, and the selection after, over the same lines.
pub(crate) fn format_lines(
    value: &str,
    selection: Range<usize>,
    format: LineFormat,
) -> (Range<usize>, String, Range<usize>) {
    let Range { start, end } = line_range(value, &selection);
    let lines: Vec<&str> = value[start..end].split('\n').collect();
    let all_marked = lines.iter().all(|line| format.existing(line).is_some());
    let text = lines
        .iter()
        .enumerate()
        .map(|(index, line)| match (all_marked, format.existing(line)) {
            (true, Some(marker)) => line[marker..].to_string(),
            // Lines already marked are not marked twice.
            (false, Some(_)) => (*line).to_string(),
            (_, None) => format!("{}{line}", format.marker(index)),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let after = start..start + text.len();
    (start..end, text, after)
}

/// The whole lines `selection` touches in `value`: their range.
fn line_range(value: &str, selection: &Range<usize>) -> Range<usize> {
    let start = value[..selection.start.min(value.len())]
        .rfind('\n')
        .map_or(0, |at| at + 1);
    let end = value[selection.end.min(value.len())..]
        .find('\n')
        .map_or(value.len(), |at| selection.end + at);
    start..end
}

/// How many `#` start `line` as a Markdown heading, with the space after.
fn heading_marker(line: &str) -> Option<usize> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    ((1..=6).contains(&hashes) && line[hashes..].starts_with(' ')).then_some(hashes + 1)
}

/// The lines `selection` touches in `value` set to heading `level`, or to
/// normal text for 0, whatever they were: the text style menu, as in the
/// official client. The range replaced, its new text, the selection after.
pub(crate) fn heading_lines(
    value: &str,
    selection: Range<usize>,
    level: usize,
) -> (Range<usize>, String, Range<usize>) {
    let range = line_range(value, &selection);
    let marker = if level == 0 {
        String::new()
    } else {
        format!("{} ", "#".repeat(level.min(6)))
    };
    let text = value[range.clone()]
        .split('\n')
        .map(|line| {
            let bare = &line[heading_marker(line).unwrap_or(0)..];
            format!("{marker}{bare}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let after = range.start..range.start + text.len();
    (range, text, after)
}

/// The text style menu's items: normal text and headings 1 to 6, each
/// setting the lines under `composer`'s selection.
pub(crate) fn heading_menu(composer: &Entity<ComposerState>, cx: &mut App) -> Entity<MenuState> {
    let items = (0..=6usize).map(|level| {
        let composer = composer.clone();
        let label = if level == 0 {
            t!("format-normal-text")
        } else {
            t!("format-heading-level", level = level)
        };
        MenuItem::new(
            gpui_kit::ElementId::Name(format!("composer.format.style.{level}").into()),
            label,
        )
        .on_click(move |_, window, cx| {
            composer.update(cx, |composer, cx| {
                let value = composer.value(cx);
                let (range, text, selection) = heading_lines(&value, composer.selection(cx), level);
                composer.input().update(cx, |input, cx| {
                    input.set_selected_range(range, cx);
                    input.replace(text, window, cx);
                    input.set_selected_range(selection.end..selection.end, cx);
                });
                composer.focus(window, cx);
            })
        })
    });
    cx.new(|cx| MenuState::new(items.collect::<Vec<_>>(), cx))
}

/// Marks or unmarks the lines the composer's selection touches.
pub(crate) fn toggle_lines(
    composer: &mut ComposerState,
    format: LineFormat,
    window: &mut Window,
    cx: &mut Context<ComposerState>,
) {
    let value = composer.value(cx);
    let (range, text, selection) = format_lines(&value, composer.selection(cx), format);
    composer.input().update(cx, |input, cx| {
        input.set_selected_range(range, cx);
        input.replace(text, window, cx);
        input.set_selected_range(selection.end..selection.end, cx);
    });
}

/// A toolbar button: an inline format or a line format on `composer`.
fn format_button<F>(
    id: &'static str,
    label: SharedString,
    glyph: LucideIcon,
    composer: &Entity<ComposerState>,
    run: F,
    theme: &UiTheme,
) -> impl IntoElement + use<F>
where
    F: Fn(&mut ComposerState, &mut Window, &mut Context<ComposerState>) + 'static,
{
    let composer = composer.clone();
    style::tipped(
        SharedString::from(format!("{id}.tip")),
        label.clone(),
        Button::new(id)
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::IconSm)
            .aria_label(label)
            .child(
                lucide(glyph)
                    .size(scaled(theme, metrics::ICON))
                    .text_color(theme.colors.muted_foreground),
            )
            .on_click(move |_, window, cx| {
                composer.update(cx, |composer, cx| {
                    run(composer, window, cx);
                    composer.focus(window, cx);
                })
            }),
    )
}

/// The row of formats beyond bold, italic and code over `composer`, when
/// the user turned it on: the channel's and the thread's composers share
/// it (#683).
pub(crate) fn format_row(
    composer: &Entity<ComposerState>,
    heading: &Entity<MenuState>,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    if !SettingsStore::global(cx).read(cx).get().format_bar {
        return None;
    }
    let theme = UiTheme::read(cx).clone();
    let inline = |before: &'static str, after: &'static str| {
        move |composer: &mut ComposerState, window: &mut Window, cx: &mut Context<_>| {
            toggle_format(composer, before, after, window, cx)
        }
    };
    let lines = |format: LineFormat| {
        move |composer: &mut ComposerState, window: &mut Window, cx: &mut Context<_>| {
            toggle_lines(composer, format, window, cx)
        }
    };
    Some(
        div()
            .flex()
            .items_center()
            .gap(theme.space(0.5))
            .pb(theme.space(1.))
            .child(format_button(
                "composer.format.strike",
                t!("format-strikethrough"),
                LucideIcon::Strikethrough,
                composer,
                inline("~~", "~~"),
                &theme,
            ))
            .child(format_button(
                "composer.format.link",
                t!("format-link"),
                LucideIcon::Link,
                composer,
                inline("[", "](url)"),
                &theme,
            ))
            .child({
                let button_theme = theme.clone();
                style::tipped(
                    "composer.format.style.tip",
                    t!("format-text-style"),
                    Menu::new(heading, t!("format-text-style"))
                        .trigger(
                            lucide(LucideIcon::Heading)
                                .size(scaled(&theme, metrics::ICON))
                                .text_color(theme.colors.muted_foreground),
                        )
                        .trigger_style_with(move |button| {
                            style_button(
                                button.aria_label(t!("format-text-style")),
                                false,
                                ButtonVariant::Ghost,
                                ButtonSize::IconSm,
                                &button_theme,
                            )
                        }),
                )
            })
            .child(format_button(
                "composer.format.quote",
                t!("format-quote"),
                LucideIcon::TextQuote,
                composer,
                lines(LineFormat::Quote),
                &theme,
            ))
            .child(format_button(
                "composer.format.bullets",
                t!("format-bullets"),
                LucideIcon::List,
                composer,
                lines(LineFormat::Bullets),
                &theme,
            ))
            .child(format_button(
                "composer.format.numbers",
                t!("format-numbers"),
                LucideIcon::ListOrdered,
                composer,
                lines(LineFormat::Numbers),
                &theme,
            )),
    )
}

impl ChannelView {
    /// The formatting row over the channel's composer.
    pub(super) fn format_bar(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        format_row(&self.composer, &self.heading_menu, cx)
    }
}

impl ChannelView {
    /// The channel composer's preview, see [`preview_box`].
    pub(super) fn preview_box(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        preview_box("composer.preview", self.previewing, &self.composer, cx)
    }
}

/// The message as it will post (#219), above a composer while its preview
/// is on and it holds something: the same Markdown pipeline the transcript
/// draws a sent post with. `id` names the box; its body is `<id>.body`.
pub(crate) fn preview_box(
    id: &'static str,
    previewing: bool,
    composer: &Entity<ComposerState>,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let text = composer.read(cx).value(cx);
    if !previewing || text.is_empty() {
        return None;
    }
    let theme = UiTheme::read(cx).clone();
    {
        Some(
            div()
                .id(id)
                .mb(theme.space(2.))
                .px(theme.space(3.))
                .py(theme.space(2.))
                .max_h(scaled(&theme, 240.))
                .overflow_y_scroll()
                .rounded(theme.radius.lg)
                .border_1()
                .border_color(theme.colors.border)
                .bg(theme.colors.muted)
                .child(
                    div()
                        .pb(theme.space(1.))
                        .text_color(theme.colors.muted_foreground)
                        .child(t!("format-preview")),
                )
                .child(crate::links::markdown_body(
                    format!("{id}.body"),
                    &text,
                    &[],
                    |url, _, cx| cx.open_url(url),
                    None,
                    cx,
                )),
        )
    }
}

/// Shows or hides the formatting row, for every composer.
pub(crate) fn toggle_format_bar(cx: &mut App) {
    SettingsStore::global(cx).update(cx, |store, cx| {
        store.update(cx, |settings| settings.format_bar = !settings.format_bar)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(value: &str, selection: Range<usize>, format: LineFormat) -> String {
        let (range, text, _) = format_lines(value, selection, format);
        format!("{}{text}{}", &value[..range.start], &value[range.end..])
    }

    #[test]
    fn a_link_pasted_over_text_links_it() {
        assert_eq!(
            paste_link("the plan", " https://example.com/plan\n").as_deref(),
            Some("[the plan](https://example.com/plan)")
        );
        assert_eq!(
            paste_link(" is ready ", "https://example.com").as_deref(),
            Some(" [is ready](https://example.com) ")
        );
        // Not an address, nothing selected, several lines, or an address
        // over an address: an ordinary paste.
        assert_eq!(paste_link("the plan", "see the plan"), None);
        assert_eq!(paste_link("the plan", "example.com"), None);
        assert_eq!(paste_link(" ", "https://example.com"), None);
        assert_eq!(paste_link("one\ntwo", "https://example.com"), None);
        assert_eq!(
            paste_link("https://old.example", "https://example.com"),
            None
        );
    }

    #[test]
    fn line_formats_mark_every_selected_line_and_toggle_off() {
        let value = "intro\nfirst\nsecond\noutro";
        // The caret on one line marks only that line.
        assert_eq!(
            apply(value, 7..7, LineFormat::Quote),
            "intro\n> first\nsecond\noutro"
        );
        // A selection across lines marks each of them; numbers count up.
        assert_eq!(
            apply(value, 8..15, LineFormat::Numbers),
            "intro\n1. first\n2. second\noutro"
        );
        assert_eq!(
            apply(value, 8..15, LineFormat::Bullets),
            "intro\n- first\n- second\noutro"
        );
        // Marked already: the same button takes the marks off.
        assert_eq!(apply("- a\n- b", 0..7, LineFormat::Bullets), "a\nb");
        assert_eq!(apply("12. a", 0..0, LineFormat::Numbers), "a");
        // Only some marked: the rest get the mark, none get it twice.
        assert_eq!(apply("- a\nb", 0..5, LineFormat::Bullets), "- a\n- b");
        // An empty composer gets a marker to type after.
        assert_eq!(apply("", 0..0, LineFormat::Quote), "> ");
    }

    #[test]
    fn a_text_style_replaces_any_heading_on_the_lines() {
        let style = |value: &str, selection: Range<usize>, level| {
            let (range, text, _) = heading_lines(value, selection, level);
            format!("{}{text}{}", &value[..range.start], &value[range.end..])
        };
        assert_eq!(style("intro\ntitle", 7..7, 2), "intro\n## title");
        assert_eq!(style("### a\nb", 0..7, 1), "# a\n# b");
        assert_eq!(style("## a\n#tag", 0..9, 0), "a\n#tag");
        assert_eq!(style("", 0..0, 4), "#### ");
    }

    #[test]
    fn the_selection_after_covers_the_new_lines() {
        let (range, text, after) = format_lines("a\nb", 2..3, LineFormat::Quote);
        assert_eq!((range, text.as_str(), after), (2..3, "> b", 2..5));
    }
}
