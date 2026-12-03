//! Messaging help: how to send, format, mention, attach and use commands,
//! as the official client's help pages explain them, with this platform's
//! own keys filled in.

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::actions::{format_keys, shortcut_for};
use crate::style::{self, TypeStyleExt as _};
use crate::t;
use crate::ui::{
    button::{Button, ButtonVariant},
    dialog::{DialogHandle, dialog_description, dialog_title},
    markdown::markdown,
    theme::UiTheme,
    toggle_group::{ToggleGroup, ToggleGroupItem},
};

gpui_kit::actions!(
    matty,
    [
        /// Explain sending, formatting, mentions, files and commands. (MM)
        ShowMessagingHelp,
    ]
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Messaging,
    Formatting,
    Mentions,
    Files,
    Commands,
}

impl Page {
    const ALL: [Page; 5] = [
        Page::Messaging,
        Page::Formatting,
        Page::Mentions,
        Page::Files,
        Page::Commands,
    ];

    fn key(self) -> &'static str {
        match self {
            Page::Messaging => "messaging",
            Page::Formatting => "formatting",
            Page::Mentions => "mentions",
            Page::Files => "files",
            Page::Commands => "commands",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Page::Messaging => t!("help-page-messaging"),
            Page::Formatting => t!("help-page-formatting"),
            Page::Mentions => t!("help-page-mentions"),
            Page::Files => t!("help-page-files"),
            Page::Commands => t!("help-page-commands"),
        }
    }

    /// The page's Markdown, with the keys this platform uses.
    fn text(self) -> SharedString {
        let key = |label: &str| {
            shortcut_for(label)
                .map(|keys| keys.to_string())
                .unwrap_or_default()
        };
        match self {
            Page::Messaging => t!(
                "help-messaging",
                send = format_keys("cmd-enter", "ctrl-enter").to_string(),
                edit = key("Edit last message"), // i18n-ignore: keymap row label
            ),
            Page::Formatting => t!(
                "help-formatting",
                bar = key("Formatting bar"), // i18n-ignore: keymap row label
                bold = key("Bold"),          // i18n-ignore: keymap row label
                italic = key("Italic"),      // i18n-ignore: keymap row label
                preview = key("Preview message"), // i18n-ignore: keymap row label
            ),
            Page::Mentions => t!("help-mentions"),
            Page::Files => t!("help-files", upload = key("Upload files")),
            Page::Commands => t!("help-commands"),
        }
    }
}

pub struct MessagingHelpView {
    handle: DialogHandle,
    page: Page,
}

impl Default for MessagingHelpView {
    fn default() -> Self {
        Self::new()
    }
}

impl MessagingHelpView {
    pub fn new() -> Self {
        Self {
            handle: DialogHandle::new(false),
            page: Page::default(),
        }
    }

    pub fn handle(&self) -> &DialogHandle {
        &self.handle
    }

    pub fn open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.handle.open(window, cx);
        cx.notify();
    }
}

impl Render for MessagingHelpView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let view = cx.weak_entity();
        let pages = Page::ALL.into_iter().fold(
            ToggleGroup::new("messaging-help.pages")
                .aria_label(t!("help-pages"))
                .segmented(true)
                .value([SharedString::from(self.page.key())]),
            |group, page| {
                group.item(
                    ToggleGroupItem::new(
                        SharedString::from(format!("messaging-help.page.{}", page.key())),
                        page.key(),
                    )
                    .child(page.label()),
                )
            },
        );
        let pages = pages.on_change(move |next, _, cx| {
            let Some(page) = next.first().and_then(|value| {
                Page::ALL
                    .into_iter()
                    .find(|page| page.key() == value.as_ref())
            }) else {
                return;
            };
            view.update(cx, |this, cx| {
                this.page = page;
                cx.notify();
            })
            .ok();
        });
        div()
            .flex()
            .flex_col()
            .gap(theme.space(3.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(dialog_title("messaging-help.title", cx).child(t!("help-title")))
                    .child(
                        dialog_description("messaging-help.description", cx)
                            .child(t!("help-description")),
                    ),
            )
            .child(pages)
            .child(
                div()
                    .id("messaging-help.body")
                    .h(theme.space(110.))
                    .overflow_y_scroll()
                    .type_style(style::UI, &theme)
                    .child(markdown(
                        SharedString::from(format!("messaging-help.{}", self.page.key())),
                        self.page.text(),
                        cx,
                    )),
            )
            .child(
                div().flex().justify_end().child(
                    Button::new("messaging-help.close")
                        .variant(ButtonVariant::Default)
                        .label(t!("help-close"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.handle.close(window, cx);
                        })),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_text_and_keys_filled_in() {
        for page in Page::ALL {
            let text = page.text();
            assert!(!text.is_empty(), "{page:?}");
            assert!(!text.contains('{'), "{page:?} left a placeable: {text}");
        }
        assert!(Page::Formatting.text().contains("**bold**"));
    }
}
