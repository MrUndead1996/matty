//! Editing a channel from its header menu (PLAN §3 M1 channel management):
//! rename, header and purpose share one small dialog, as does naming the
//! private channel a group message becomes. A licensed server's channel
//! banner has its own.

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};

use crate::channel::{ChannelNotifications, NotifyLevel};
use crate::style::{self, TypeStyleExt as _, metrics, scaled};
use crate::t;
use crate::ui::{
    alert::{Alert, AlertVariant},
    button::{Button, ButtonVariant},
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState, ColorSwatch, Oklch},
    dialog::{DialogHandle, dialog_description, dialog_title},
    field::Field,
    input::{Input, InputEvent, InputState},
    input_group::{InputGroup, InputGroupAddon, InputGroupText},
    radio_group::{RadioGroup, RadioItem},
    select::{Select, SelectEvent, SelectItem, SelectState},
    switch::Switch,
    theme::UiTheme,
};

/// Which channel text the dialog edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelField {
    Name,
    Header,
    Purpose,
    /// Names the private channel a group message becomes.
    ConvertGroup,
}

impl ChannelField {
    pub fn title(self) -> SharedString {
        match self {
            Self::Name => t!("channel-edit-name-title"),
            Self::Header => t!("channel-edit-header-title"),
            Self::Purpose => t!("channel-edit-purpose-title"),
            Self::ConvertGroup => t!("channel-convert-group-title"),
        }
    }

    fn needs_text(self) -> bool {
        matches!(self, Self::Name | Self::ConvertGroup)
    }

    fn save_label(self) -> SharedString {
        match self {
            Self::ConvertGroup => t!("channel-convert-group-save"),
            _ => t!("channel-settings-save"),
        }
    }

    fn description(self) -> SharedString {
        match self {
            Self::Name => t!("channel-edit-name-description"),
            Self::Header => t!("channel-edit-header-description"),
            Self::Purpose => t!("channel-edit-purpose-description"),
            Self::ConvertGroup => t!("channel-convert-group-description"),
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::Name => t!("channel-edit-name-label"),
            Self::Header => t!("channel-edit-header-label"),
            Self::Purpose => t!("channel-edit-purpose-label"),
            Self::ConvertGroup => t!("channel-convert-group-label"),
        }
    }

    /// Mattermost's limits.
    pub fn max_len(self) -> usize {
        match self {
            Self::Name | Self::ConvertGroup => 64,
            Self::Header => 1024,
            Self::Purpose => 250,
        }
    }

    fn placeholder(self) -> SharedString {
        match self {
            Self::Name => t!("channel-edit-name-placeholder"),
            Self::Header => t!("channel-edit-header-placeholder"),
            Self::Purpose => t!("channel-edit-purpose-placeholder"),
            Self::ConvertGroup => t!("channel-convert-group-placeholder"),
        }
    }
}

/// What the dialog decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelEditEvent {
    Save {
        field: ChannelField,
        value: SharedString,
        /// For [`ChannelField::ConvertGroup`], the team it moves to.
        team: Option<SharedString>,
        /// For [`ChannelField::Name`], a new handle for the address.
        url: Option<SharedString>,
    },
}

/// What is wrong with `handle` as the end of a channel's address, as
/// Mattermost's Rename channel checks it; `None` when it will do.
pub fn url_problem(handle: &str) -> Option<SharedString> {
    let len = handle.chars().count();
    if !(2..=64).contains(&len) {
        return Some(t!("channel-edit-url-length"));
    }
    if !handle
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Some(t!("channel-edit-url-characters"));
    }
    let alphanumeric = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    if !alphanumeric(handle.chars().next()) || !alphanumeric(handle.chars().last()) {
        return Some(t!("channel-edit-url-ends"));
    }
    if handle.contains("__") {
        return Some(t!("channel-edit-url-underscores"));
    }
    None
}

/// The rename / header / purpose dialog body.
pub struct ChannelEditView {
    field: ChannelField,
    input: Entity<InputState>,
    handle: DialogHandle,
    focus_input: bool,
    /// For [`ChannelField::ConvertGroup`]: the teams everyone is in as
    /// (id, name), `None` until the server says.
    teams: Option<Vec<(SharedString, SharedString)>>,
    team: Option<SharedString>,
    /// The end of the channel's address, editable while renaming.
    url: Entity<InputState>,
    /// The address up to `url`, when Rename channel knows it.
    url_prefix: Option<SharedString>,
    url_initial: String,
    /// Town Square's address never changes, as in Mattermost.
    url_locked: bool,
    _subscriptions: [gpui_kit::Subscription; 2],
}

impl EventEmitter<ChannelEditEvent> for ChannelEditView {}

impl ChannelEditView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let url = cx.new(|cx| InputState::new(window, cx));
        let on_input = |this: &mut Self,
                        _: &Entity<InputState>,
                        event: &InputEvent,
                        window: &mut Window,
                        cx: &mut Context<Self>| {
            if let InputEvent::PressEnter { .. } = event {
                this.save(window, cx);
            } else {
                cx.notify();
            }
        };
        let subscriptions = [
            cx.subscribe_in(&input, window, on_input),
            cx.subscribe_in(&url, window, on_input),
        ];
        Self {
            field: ChannelField::Header,
            input,
            handle: DialogHandle::new(false),
            focus_input: false,
            teams: None,
            team: None,
            url,
            url_prefix: None,
            url_initial: String::new(),
            url_locked: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn handle(&self) -> &DialogHandle {
        &self.handle
    }

    pub fn field(&self) -> ChannelField {
        self.field
    }

    /// Opens the dialog on `field` with its current value selected for
    /// typing over.
    pub fn open(
        &mut self,
        field: ChannelField,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.field = field;
        self.teams = None;
        self.team = None;
        self.url_prefix = None;
        self.input.update(cx, |input, cx| {
            input.set_value(current, window, cx);
            input.set_placeholder(field.placeholder(), window, cx);
        });
        self.handle.open(window, cx);
        self.focus_input = true;
        cx.notify();
    }

    /// Offers the end of `link`, the channel's address, for editing
    /// beside the name.
    pub fn set_link(&mut self, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((prefix, handle)) = link.rsplit_once('/') else {
            return;
        };
        self.url_prefix = Some(format!("{prefix}/").into());
        self.url_initial = handle.to_owned();
        self.url_locked = handle == crate::sidebar::DEFAULT_CHANNEL;
        self.url
            .update(cx, |url, cx| url.set_value(handle, window, cx));
        cx.notify();
    }

    /// The new handle for the address, when the user changed it.
    fn changed_url(&self, cx: &App) -> Option<String> {
        self.url_prefix.as_ref()?;
        let url = self.url.read(cx).value().trim().to_string();
        (url != self.url_initial).then_some(url)
    }

    fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_string()
    }

    /// The teams a group message may move to, `current` picked when it
    /// is one of them.
    pub fn set_teams(
        &mut self,
        teams: Vec<(SharedString, SharedString)>,
        current: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.team = teams
            .iter()
            .find(|(id, _)| Some(id.as_ref()) == current)
            .or(teams.first())
            .map(|(id, _)| id.clone());
        self.teams = Some(teams);
        cx.notify();
    }

    fn can_save(&self, cx: &App) -> bool {
        let value = self.value(cx);
        let len = value.chars().count();
        len <= self.field.max_len()
            && (!self.field.needs_text() || len >= 2)
            && (self.field != ChannelField::ConvertGroup || self.team.is_some())
            && self
                .changed_url(cx)
                .is_none_or(|url| url_problem(&url).is_none())
    }

    /// The address box under the name while renaming, as Mattermost's.
    fn url_field(&self, theme: &UiTheme, cx: &App) -> Option<gpui_kit::AnyElement> {
        use gpui_kit::IntoElement as _;
        let prefix = self.url_prefix.clone()?;
        let problem = self.changed_url(cx).and_then(|url| url_problem(&url));
        let group = InputGroup::new("channel.edit.url.group", Input::new(&self.url))
            .addon(
                InputGroupAddon::new("channel.edit.url.prefix").child(
                    InputGroupText::new()
                        .min_w_0()
                        .max_w(theme.space(64.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(div().truncate().child(prefix)),
                ),
            )
            .read_only(self.url_locked);
        let field =
            Field::from_control("channel.edit.url", group).label(t!("channel-edit-url-label"));
        Some(
            match problem {
                Some(problem) => field.error(problem),
                None if self.url_locked => field.description(t!("channel-edit-url-locked")),
                None => field.description(t!("channel-edit-url-hint")),
            }
            .into_any_element(),
        )
    }

    fn team_choice(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        use gpui_kit::IntoElement as _;
        if self.field != ChannelField::ConvertGroup {
            return None;
        }
        let theme = UiTheme::read(cx).clone();
        let note = |text: SharedString| {
            div()
                .type_style(style::META, &theme)
                .text_color(theme.colors.muted_foreground)
                .child(text)
                .into_any_element()
        };
        let Some(teams) = self.teams.as_ref() else {
            return Some(note(t!("channel-convert-group-finding-teams")));
        };
        match teams.as_slice() {
            [] => Some(
                div()
                    .type_style(style::META, &theme)
                    .text_color(theme.colors.destructive)
                    .child(t!("channel-convert-group-no-team"))
                    .into_any_element(),
            ),
            [(_, name)] => Some(note(t!(
                "channel-convert-group-one-team",
                team = name.to_string()
            ))),
            teams => {
                let label = t!("channel-convert-group-team");
                let mut group = RadioGroup::new("channel.convert.team")
                    .aria_label(label.clone())
                    .value(self.team.clone().unwrap_or_default());
                for (id, name) in teams {
                    group = group.item(
                        RadioItem::new(
                            gpui_kit::ElementId::Name(format!("channel.convert.team.{id}").into()),
                            id.clone(),
                        )
                        .label(name.clone()),
                    );
                }
                let view = cx.weak_entity();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.space(2.))
                        .child(
                            div()
                                .type_style(style::UI_STRONG, &theme)
                                .text_color(theme.colors.foreground)
                                .child(label),
                        )
                        .child(group.on_change(move |next, _, cx| {
                            view.update(cx, |this, cx| {
                                this.team = Some(next.clone());
                                cx.notify();
                            })
                            .ok();
                        }))
                        .into_any_element(),
                )
            }
        }
    }

    /// The header as the channel will show it, under the box, as
    /// Mattermost's Preview shows it: headers are Markdown.
    fn header_preview(&self, theme: &UiTheme, cx: &App) -> Option<gpui_kit::AnyElement> {
        use gpui_kit::IntoElement as _;
        if self.field != ChannelField::Header {
            return None;
        }
        let value = self.value(cx);
        if value.is_empty() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    div()
                        .type_style(style::META, theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(t!("channel-edit-preview")),
                )
                .child(
                    div()
                        .max_h(theme.space(24.))
                        .overflow_hidden()
                        .rounded(theme.radius.md)
                        .border_1()
                        .border_color(theme.colors.border)
                        .px(theme.space(3.))
                        .py(theme.space(2.))
                        .type_style(style::UI, theme)
                        .text_color(theme.colors.foreground)
                        .child(crate::links::markdown_body(
                            "channel.edit.preview.body",
                            &value,
                            &[],
                            |url, _, cx| cx.open_url(url),
                            None,
                            cx,
                        )),
                )
                .into_any_element(),
        )
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        let value: SharedString = self.value(cx).into();
        let url = self.changed_url(cx).map(SharedString::from);
        self.handle.close(window, cx);
        cx.emit(ChannelEditEvent::Save {
            field: self.field,
            value,
            team: self.team.clone(),
            url,
        });
    }
}

impl Render for ChannelEditView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        if self.focus_input {
            self.focus_input = false;
            let focus = self.input.read(cx).focus_handle(cx);
            window.on_next_frame(move |window, cx| window.focus(&focus, cx));
        }
        let field = self.field;
        let len = self.value(cx).chars().count();
        let over = len > field.max_len();
        let count = t!("channel-edit-count", len = len, max = field.max_len());
        let mut input = Field::new("channel.edit.input", &self.input).label(field.label());
        if over {
            input = input.error(t!("channel-edit-too-long", max = field.max_len()));
        } else {
            input = input.description(count);
        }
        div()
            .flex()
            .flex_col()
            .gap(theme.space(4.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(dialog_title("channel.edit.title", cx).child(field.title()))
                    .child(
                        dialog_description("channel.edit.description", cx)
                            .child(field.description()),
                    ),
            )
            .child(input)
            .children(self.url_field(&theme, cx))
            .children(self.header_preview(&theme, cx))
            .children(self.team_choice(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt(theme.space(2.))
                    .child(
                        div()
                            .type_style(style::META, &theme)
                            .text_color(theme.colors.muted_foreground)
                            .child(if field == ChannelField::ConvertGroup {
                                t!("channel-convert-group-enter-hint")
                            } else {
                                t!("channel-edit-enter-hint")
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(theme.space(2.))
                            .child(
                                Button::new("channel.edit.cancel")
                                    .variant(ButtonVariant::Outline)
                                    .label(t!("channel-settings-cancel"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.handle.close(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("channel.edit.save")
                                    .variant(ButtonVariant::Default)
                                    .disabled(!self.can_save(cx))
                                    .label(field.save_label())
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                                    ),
                            ),
                    ),
            )
    }
}

/// What the banner dialog decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BannerEvent {
    Save(matty_api::models::ChannelBanner),
}

/// Mattermost's limit on a banner's text.
pub const BANNER_MAX_LEN: usize = 1024;

/// The color a banner starts with, as in the official client.
const BANNER_DEFAULT_COLOR: &str = "#dddddd";

/// Colors offered beside the sliders, by name: gray, then the hues a
/// banner usually carries.
const BANNER_SWATCHES: [(&str, &str); 6] = [
    ("channel-banner-swatch-gray", "#dddddd"),
    ("channel-banner-swatch-red", "#d24b4e"),
    ("channel-banner-swatch-orange", "#ec8832"),
    ("channel-banner-swatch-yellow", "#ffbc1f"),
    ("channel-banner-swatch-green", "#3db887"),
    ("channel-banner-swatch-blue", "#1c58d9"),
];

/// `typed` as `#rrggbb` when it is a whole hex color, with or without `#`.
fn banner_hex(typed: &str) -> Option<String> {
    let digits = typed.trim().trim_start_matches('#').to_ascii_lowercase();
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("#{digits}"))
}

fn oklch_of(hex: &str) -> Option<Oklch> {
    crate::mattermost_theme::parse_color(hex).map(Oklch::from_rgba)
}

/// The channel banner dialog (Mattermost's Channel Settings,
/// Configuration): on or off, its text and its color, with a preview.
pub struct BannerView {
    handle: DialogHandle,
    saved: matty_api::models::ChannelBanner,
    enabled: bool,
    text: Entity<InputState>,
    hex: Entity<InputState>,
    picker: Entity<ColorPickerState>,
    /// The color to save, `#rrggbb`: typed whole or picked.
    color: String,
    focus_text: bool,
    _subscriptions: [gpui_kit::Subscription; 3],
}

impl EventEmitter<BannerEvent> for BannerView {}

impl BannerView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_placeholder(t!("channel-banner-text-placeholder"), window, cx);
            input
        });
        let hex = cx.new(|cx| InputState::new(window, cx));
        let start = oklch_of(BANNER_DEFAULT_COLOR).unwrap_or(Oklch::new(0.9, 0., 0.));
        let picker = cx.new(|cx| ColorPickerState::new(start, cx));
        let subscriptions = [
            cx.subscribe_in(&text, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.save(window, cx);
                } else {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&hex, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.save(window, cx);
                    return;
                }
                let typed = this.hex.read(cx).value().to_string();
                if let Some(hex) = banner_hex(&typed)
                    && hex != this.color
                {
                    this.color = hex;
                    if let Some(color) = oklch_of(&this.color) {
                        this.picker
                            .update(cx, |picker, cx| picker.set_value(color, window, cx));
                    }
                }
                cx.notify();
            }),
            cx.subscribe_in(
                &picker,
                window,
                |this, _, event: &ColorPickerEvent, window, cx| {
                    let ColorPickerEvent::Change(picked) = *event;
                    // Setting the sliders from a typed color comes back
                    // here a hair off; the typed color stands.
                    if oklch_of(&this.color).is_some_and(|color| near(color, picked)) {
                        return;
                    }
                    this.color = crate::style::palette::css_hex(picked.to_rgba());
                    let color = this.color.clone();
                    this.hex
                        .update(cx, |hex, cx| hex.set_value(color, window, cx));
                    cx.notify();
                },
            ),
        ];
        Self {
            handle: DialogHandle::new(false),
            saved: matty_api::models::ChannelBanner::default(),
            enabled: false,
            text,
            hex,
            picker,
            color: BANNER_DEFAULT_COLOR.to_owned(),
            focus_text: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn handle(&self) -> &DialogHandle {
        &self.handle
    }

    /// Opens the dialog on the channel's saved `banner`.
    pub fn open(
        &mut self,
        banner: matty_api::models::ChannelBanner,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enabled = banner.enabled;
        self.color =
            banner_hex(&banner.background_color).unwrap_or_else(|| BANNER_DEFAULT_COLOR.to_owned());
        let text = banner.text.clone();
        self.text
            .update(cx, |input, cx| input.set_value(text, window, cx));
        let color = self.color.clone();
        self.hex
            .update(cx, |hex, cx| hex.set_value(color.clone(), window, cx));
        if let Some(picked) = oklch_of(&color) {
            self.picker
                .update(cx, |picker, cx| picker.set_value(picked, window, cx));
        }
        self.saved = banner;
        self.handle.open(window, cx);
        self.focus_text = self.enabled;
        cx.notify();
    }

    /// The banner the dialog would save.
    fn banner(&self, cx: &App) -> matty_api::models::ChannelBanner {
        matty_api::models::ChannelBanner {
            enabled: self.enabled,
            text: self.text.read(cx).value().trim().to_owned(),
            background_color: self.color.clone(),
        }
    }

    /// What stops a save: an on banner needs its text, within the limit.
    fn problem(&self, cx: &App) -> Option<SharedString> {
        let len = self.text.read(cx).value().trim().chars().count();
        if len > BANNER_MAX_LEN {
            return Some(t!("channel-edit-too-long", max = BANNER_MAX_LEN));
        }
        (self.enabled && len == 0).then(|| t!("channel-banner-text-required"))
    }

    fn can_save(&self, cx: &App) -> bool {
        self.problem(cx).is_none() && self.banner(cx) != self.saved
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        let banner = self.banner(cx);
        self.handle.close(window, cx);
        cx.emit(BannerEvent::Save(banner));
    }

    fn preview(&self, theme: &UiTheme, cx: &App) -> Option<gpui_kit::AnyElement> {
        let text = self.text.read(cx).value().trim().to_string();
        if !self.enabled || text.is_empty() {
            return None;
        }
        let (background, foreground) = crate::channel::banner_colors(&self.color)?;
        let (plain, _) = crate::main_window::announcement_text(&text);
        Some(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    div()
                        .type_style(style::UI_STRONG, theme)
                        .text_color(theme.colors.foreground)
                        .child(t!("channel-edit-preview")),
                )
                .child(
                    div()
                        .px(theme.space(3.))
                        .py(theme.space(1.5))
                        .rounded(theme.radius.md)
                        .flex()
                        .justify_center()
                        .bg(background)
                        .text_color(foreground)
                        .type_style(style::UI_STRONG, theme)
                        .child(div().min_w_0().truncate().child(plain)),
                )
                .into_any_element(),
        )
    }
}

/// Two colors a slider step or less apart.
fn near(a: Oklch, b: Oklch) -> bool {
    let hue = (a.hue - b.hue).rem_euclid(360.);
    (a.lightness - b.lightness).abs() < 0.02
        && (a.chroma - b.chroma).abs() < 0.01
        && (hue.min(360. - hue) < 2. || a.chroma < 0.01)
}

impl Render for BannerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        if self.focus_text {
            self.focus_text = false;
            let focus = self.text.read(cx).focus_handle(cx);
            window.on_next_frame(move |window, cx| window.focus(&focus, cx));
        }
        let view = cx.weak_entity();
        let len = self.text.read(cx).value().trim().chars().count();
        let mut text = Field::new("channel.banner-edit.text", &self.text)
            .label(t!("channel-banner-text-label"));
        text = match self.problem(cx) {
            Some(problem) => text.error(problem),
            _ => text.description(t!("channel-edit-count", len = len, max = BANNER_MAX_LEN)),
        };
        let swatches = BANNER_SWATCHES.iter().filter_map(|(key, hex)| {
            Some(ColorSwatch::new(
                crate::i18n::text(key, &[]),
                oklch_of(hex)?,
            ))
        });
        let switch_title = t!("channel-banner-enable");
        div()
            .flex()
            .flex_col()
            .gap(theme.space(4.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(
                        dialog_title("channel.banner-edit.title", cx)
                            .child(t!("channel-banner-title")),
                    )
                    .child(
                        dialog_description("channel.banner-edit.description", cx)
                            .child(t!("channel-banner-description")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(4.))
                    .child(
                        div()
                            .type_style(style::UI, &theme)
                            .text_color(theme.colors.foreground)
                            .child(switch_title.clone()),
                    )
                    .child(
                        Switch::new("channel.banner-edit.enabled")
                            .checked(self.enabled)
                            .aria_label(switch_title)
                            .on_change(move |&next, _, cx| {
                                view.update(cx, |this, cx| {
                                    this.enabled = next;
                                    this.focus_text = next;
                                    cx.notify();
                                })
                                .ok();
                            }),
                    ),
            )
            .when(self.enabled, |body| {
                body.child(text).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.space(2.))
                        .child(
                            Field::new("channel.banner-edit.color", &self.hex)
                                .label(t!("channel-banner-color-label")),
                        )
                        .child(ColorPicker::new(&self.picker).swatches(swatches)),
                )
            })
            .children(self.preview(&theme, cx))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .child(
                        Button::new("channel.banner-edit.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("channel-settings-cancel"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.handle.close(window, cx);
                            })),
                    )
                    .child(
                        Button::new("channel.banner-edit.save")
                            .variant(ButtonVariant::Default)
                            .disabled(!self.can_save(cx))
                            .label(t!("channel-settings-save"))
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}

/// What the notification dialog decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationsEvent {
    Save {
        muted: bool,
        notifications: ChannelNotifications,
    },
}

/// The per-channel notification preferences dialog body.
/// The account settings a channel's "Use my default" stands for, kept
/// current by the main window from the user's `notify_props`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotifyDefaults {
    pub desktop: NotifyLevel,
    pub mobile: NotifyLevel,
    pub desktop_threads: bool,
    pub mobile_threads: bool,
    /// Collapsed reply threads are on; without them nobody follows threads.
    pub threads_on: bool,
    pub sound: bool,
    pub sound_name: matty_notify::Sound,
}

impl gpui_kit::Global for NotifyDefaults {}

impl Default for NotifyDefaults {
    fn default() -> Self {
        Self::of(&std::collections::HashMap::new(), true)
    }
}

impl NotifyDefaults {
    /// Reads the user's `notify_props`, with Mattermost's defaults.
    pub fn of(props: &std::collections::HashMap<String, String>, threads_on: bool) -> Self {
        let level = |key: &str| match props.get(key).map(String::as_str) {
            Some("all") => NotifyLevel::All,
            Some("none") => NotifyLevel::None,
            _ => NotifyLevel::Mentions,
        };
        let threads = |key: &str| props.get(key).is_none_or(|value| value == "all");
        Self {
            desktop: level("desktop"),
            mobile: level("push"),
            desktop_threads: threads("desktop_threads"),
            mobile_threads: threads("push_threads"),
            threads_on,
            sound: props
                .get("desktop_sound")
                .is_none_or(|value| value != "false"),
            sound_name: matty_notify::Sound::from_prop(
                props.get("desktop_notification_sound").map(String::as_str),
            ),
        }
    }

    /// Whether the thread replies switch applies: Mattermost asks about
    /// followed threads only where a channel notifies for mentions alone.
    fn asks_threads(self, level: NotifyLevel, account: NotifyLevel) -> bool {
        let level = if level == NotifyLevel::Default {
            account
        } else {
            level
        };
        self.threads_on && level == NotifyLevel::Mentions
    }
}

pub struct NotificationsView {
    channel: SharedString,
    muted: bool,
    prefs: ChannelNotifications,
    /// Mobile follows the desktop choices, as Mattermost's "Use the same
    /// notification settings as desktop"; on while they already match.
    mobile_same: bool,
    handle: DialogHandle,
    /// The sound picker, made the first time the dialog opens.
    sounds: Option<(Entity<SelectState>, gpui_kit::Subscription)>,
}

impl EventEmitter<NotificationsEvent> for NotificationsView {}

impl Default for NotificationsView {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationsView {
    pub fn new() -> Self {
        Self {
            channel: SharedString::default(),
            muted: false,
            prefs: ChannelNotifications::default(),
            mobile_same: true,
            handle: DialogHandle::new(false),
            sounds: None,
        }
    }

    pub fn handle(&self) -> &DialogHandle {
        &self.handle
    }

    pub fn open(
        &mut self,
        channel: SharedString,
        muted: bool,
        prefs: ChannelNotifications,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.channel = channel;
        self.muted = muted;
        self.prefs = prefs;
        self.mobile_same = Self::mobile_matches(prefs);
        let sounds = self.sounds(window, cx);
        let name = SharedString::from(self.sound_name(cx).prop());
        sounds.update(cx, |state, cx| state.set_value(Some(name), window, cx));
        self.handle.open(window, cx);
        cx.notify();
    }

    /// The sound this channel plays, its own or the account's.
    fn sound_name(&self, cx: &App) -> matty_notify::Sound {
        self.prefs.sound_name.unwrap_or_else(|| {
            cx.try_global::<NotifyDefaults>()
                .copied()
                .unwrap_or_default()
                .sound_name
        })
    }

    fn sounds(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<SelectState> {
        if let Some((state, _)) = &self.sounds {
            return state.clone();
        }
        let items = matty_notify::Sound::ALL
            .iter()
            .map(|sound| SelectItem::new(sound.prop(), sound.prop()));
        let state = cx.new(|cx| SelectState::new(items, window, cx));
        let subscription = cx.subscribe(&state, |this, _, event: &SelectEvent, cx| {
            let SelectEvent::Change(Some(value)) = event else {
                return;
            };
            let sound = matty_notify::Sound::from_prop(Some(value.as_ref()));
            // Opening the dialog sets the current sound; only a pick plays.
            if sound == this.sound_name(cx) {
                return;
            }
            matty_notify::play_sound(sound);
            this.prefs.sound_name = Some(sound);
            cx.notify();
        });
        self.sounds = Some((state.clone(), subscription));
        state
    }

    /// The notification levels, thread replies and sound back to the
    /// account's, as Mattermost's "Reset to default"; mute and the other
    /// switches stay.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prefs = Self::reset_prefs(self.prefs);
        self.mobile_same = true;
        let name = SharedString::from(self.sound_name(cx).prop());
        if let Some((sounds, _)) = &self.sounds {
            sounds.update(cx, |state, cx| state.set_value(Some(name), window, cx));
        }
        cx.notify();
    }

    fn mobile_matches(prefs: ChannelNotifications) -> bool {
        prefs.mobile == prefs.desktop && prefs.mobile_threads == prefs.desktop_threads
    }

    /// What Save stores: with the same-as-desktop switch on, mobile takes
    /// the desktop choices.
    fn saved_prefs(&self) -> ChannelNotifications {
        let mut prefs = self.prefs;
        if self.mobile_same {
            prefs.mobile = prefs.desktop;
            prefs.mobile_threads = prefs.desktop_threads;
        }
        prefs
    }

    fn reset_prefs(prefs: ChannelNotifications) -> ChannelNotifications {
        let default = ChannelNotifications::default();
        ChannelNotifications {
            desktop: default.desktop,
            mobile: default.mobile,
            desktop_threads: default.desktop_threads,
            mobile_threads: default.mobile_threads,
            sound: default.sound,
            sound_name: default.sound_name,
            ..prefs
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.handle.close(window, cx);
        cx.emit(NotificationsEvent::Save {
            muted: self.muted,
            notifications: self.saved_prefs(),
        });
    }

    fn level_group(
        &self,
        id: &'static str,
        label: SharedString,
        value: NotifyLevel,
        write: fn(&mut ChannelNotifications, NotifyLevel),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let view = cx.weak_entity();
        let mut group = RadioGroup::new(id)
            .aria_label(label.clone())
            .disabled(self.muted)
            .value(value.id());
        for level in NotifyLevel::ALL {
            group = group.item(
                RadioItem::new(
                    gpui_kit::ElementId::Name(format!("{id}.{}", level.id()).into()),
                    level.id(),
                )
                .label(level.label()),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(theme.space(2.))
            .child(
                div()
                    .type_style(style::UI_STRONG, &theme)
                    .text_color(theme.colors.foreground)
                    .child(label),
            )
            .child(group.on_change(move |next, _, cx| {
                view.update(cx, |this, cx| {
                    write(&mut this.prefs, NotifyLevel::from_id(next));
                    cx.notify();
                })
                .ok();
            }))
    }

    #[allow(clippy::too_many_arguments)]
    fn switch_row(
        &self,
        id: &'static str,
        title: SharedString,
        detail: SharedString,
        checked: bool,
        disabled: bool,
        write: fn(&mut Self, bool),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let view = cx.weak_entity();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.space(4.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(theme.space(0.5))
                    .child(
                        div()
                            .type_style(style::UI, &theme)
                            .text_color(theme.colors.foreground)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .type_style(style::META, &theme)
                            .text_color(theme.colors.muted_foreground)
                            .child(detail),
                    ),
            )
            .child(
                Switch::new(id)
                    .checked(checked)
                    .disabled(disabled)
                    .aria_label(title)
                    .on_change(move |&next, _, cx| {
                        view.update(cx, |this, cx| {
                            write(this, next);
                            cx.notify();
                        })
                        .ok();
                    }),
            )
    }
}

impl Render for NotificationsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let prefs = self.prefs;
        let defaults = cx
            .try_global::<NotifyDefaults>()
            .copied()
            .unwrap_or_default();
        let muted = self.muted;
        let saved = self.saved_prefs();
        // Sounds go with desktop notifications, so not where none show.
        let desktop = if prefs.desktop == NotifyLevel::Default {
            defaults.desktop
        } else {
            prefs.desktop
        };
        let sound_shown = desktop != NotifyLevel::None;
        let sound_on = prefs.sound.unwrap_or(defaults.sound);
        let sounds = self.sounds.as_ref().map(|(state, _)| state.clone());
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(theme.space(5.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(
                        dialog_title("channel.notifications.title", cx)
                            .child(t!("channel-notifications-title")),
                    )
                    .child(
                        dialog_description("channel.notifications.description", cx).child(t!(
                            "channel-notifications-description",
                            channel = self.channel.to_string()
                        )),
                    ),
            )
            .child(
                div()
                    .id("channel.notifications.body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(theme.space(5.))
                    .child(self.switch_row(
                        "channel.notifications.mute",
                        t!("channel-notifications-mute"),
                        t!("channel-notifications-mute-detail"),
                        self.muted,
                        false,
                        |this, next| this.muted = next,
                        cx,
                    ))
                    .when(muted, |this| {
                        this.child(
                            Alert::new("channel.notifications.muted")
                                .variant(AlertVariant::Info)
                                .icon(gpui_icons::LucideIcon::BellOff)
                                .title(t!("channel-notifications-muted"))
                                .description(t!("channel-notifications-muted-detail")),
                        )
                    })
                    .child(self.level_group(
                        "channel.notifications.desktop",
                        t!("channel-notifications-desktop"),
                        prefs.desktop,
                        |prefs, level| prefs.desktop = level,
                        cx,
                    ))
                    .when(
                        defaults.asks_threads(prefs.desktop, defaults.desktop),
                        |this| {
                            this.child(self.switch_row(
                                "channel.notifications.desktop-threads",
                                t!("channel-notifications-threads"),
                                t!("channel-notifications-threads-detail"),
                                prefs.desktop_threads.unwrap_or(defaults.desktop_threads),
                                muted,
                                |this, next| this.prefs.desktop_threads = Some(next),
                                cx,
                            ))
                        },
                    )
                    .when(sound_shown, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(theme.space(2.))
                                .child(self.switch_row(
                                    "channel.notifications.sound",
                                    t!("channel-notifications-sound"),
                                    t!("channel-notifications-sound-detail"),
                                    sound_on,
                                    muted,
                                    |this, next| this.prefs.sound = Some(next),
                                    cx,
                                ))
                                .when_some(sounds, |this, sounds| {
                                    this.child(
                                        div().w(scaled(&theme, metrics::FIELD_NARROW_WIDTH)).child(
                                            Select::new(&sounds)
                                                .aria_label(t!("channel-notifications-sound-name"))
                                                .disabled(muted || !sound_on),
                                        ),
                                    )
                                }),
                        )
                    })
                    .child(self.switch_row(
                        "channel.notifications.mobile-same",
                        t!("channel-notifications-mobile-same"),
                        t!("channel-notifications-mobile-same-detail"),
                        self.mobile_same,
                        muted,
                        |this, next| this.mobile_same = next,
                        cx,
                    ))
                    .when(!self.mobile_same, |this| {
                        this.child(self.level_group(
                            "channel.notifications.mobile",
                            t!("channel-notifications-mobile"),
                            prefs.mobile,
                            |prefs, level| prefs.mobile = level,
                            cx,
                        ))
                    })
                    .when(
                        !self.mobile_same && defaults.asks_threads(prefs.mobile, defaults.mobile),
                        |this| {
                            this.child(self.switch_row(
                                "channel.notifications.mobile-threads",
                                t!("channel-notifications-threads"),
                                t!("channel-notifications-threads-detail"),
                                prefs.mobile_threads.unwrap_or(defaults.mobile_threads),
                                muted,
                                |this, next| this.prefs.mobile_threads = Some(next),
                                cx,
                            ))
                        },
                    )
                    .child(self.switch_row(
                        "channel.notifications.ignore-channel-mentions",
                        t!("channel-notifications-ignore-everyone"),
                        t!("channel-notifications-ignore-everyone-detail"),
                        prefs.ignore_channel_mentions,
                        muted,
                        |this, next| this.prefs.ignore_channel_mentions = next,
                        cx,
                    ))
                    .child(self.switch_row(
                        "channel.notifications.mentions-only",
                        t!("channel-notifications-mentions-only"),
                        t!("channel-notifications-mentions-only-detail"),
                        prefs.mark_unread_mentions_only,
                        muted,
                        |this, next| this.prefs.mark_unread_mentions_only = next,
                        cx,
                    ))
                    .child(self.switch_row(
                        "channel.notifications.auto-follow",
                        t!("channel-notifications-auto-follow"),
                        t!("channel-notifications-auto-follow-detail"),
                        prefs.auto_follow_threads,
                        muted,
                        |this, next| this.prefs.auto_follow_threads = next,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(1.))
                    .when(!muted && Self::reset_prefs(saved) != saved, |row| {
                        row.child(
                            Button::new("channel.notifications.reset")
                                .variant(ButtonVariant::Ghost)
                                .label(t!("channel-notifications-reset"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.reset(window, cx)),
                                ),
                        )
                        .child(div().flex_1())
                    })
                    .child(
                        Button::new("channel.notifications.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("channel-settings-cancel"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.handle.close(window, cx);
                            })),
                    )
                    .child(
                        Button::new("channel.notifications.save")
                            .variant(ButtonVariant::Default)
                            .label(t!("channel-settings-save"))
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{BANNER_SWATCHES, NotifyDefaults, banner_hex, near, oklch_of, url_problem};
    use crate::channel::NotifyLevel;

    #[test]
    fn thread_replies_are_asked_about_where_only_mentions_notify() {
        let props = std::collections::HashMap::from([
            ("push".to_string(), "all".to_string()),
            ("desktop_threads".to_string(), "mention".to_string()),
        ]);
        let defaults = NotifyDefaults::of(&props, true);
        assert_eq!(defaults.desktop, NotifyLevel::Mentions);
        assert!(!defaults.desktop_threads && defaults.mobile_threads);
        assert!(defaults.asks_threads(NotifyLevel::Default, defaults.desktop));
        assert!(!defaults.asks_threads(NotifyLevel::Default, defaults.mobile));
        assert!(defaults.asks_threads(NotifyLevel::Mentions, defaults.mobile));
        assert!(!defaults.asks_threads(NotifyLevel::None, defaults.desktop));
        let off = NotifyDefaults::of(&props, false);
        assert!(!off.asks_threads(NotifyLevel::Mentions, off.desktop));
    }

    #[test]
    fn mobile_can_follow_desktop() {
        let mut view = super::NotificationsView::new();
        view.prefs.desktop = NotifyLevel::All;
        view.prefs.desktop_threads = Some(true);
        view.prefs.mobile = NotifyLevel::None;
        view.mobile_same = true;
        let saved = view.saved_prefs();
        assert_eq!(saved.mobile, NotifyLevel::All);
        assert_eq!(saved.mobile_threads, Some(true));
        view.mobile_same = false;
        assert_eq!(view.saved_prefs().mobile, NotifyLevel::None);
        assert!(super::NotificationsView::mobile_matches(saved));
    }

    #[test]
    fn addresses_follow_mattermosts_rules() {
        assert_eq!(url_problem("release-2"), None);
        assert_eq!(url_problem("ops_team"), None);
        for bad in ["a", "Ops", "ops team", "-ops", "ops_", "ops__team"] {
            assert!(url_problem(bad).is_some(), "{bad} should be refused");
        }
        assert!(url_problem(&"a".repeat(65)).is_some());
    }

    #[test]
    fn a_banner_color_is_a_whole_hex_color() {
        assert_eq!(banner_hex("#1C58D9").as_deref(), Some("#1c58d9"));
        assert_eq!(banner_hex(" 3db887 ").as_deref(), Some("#3db887"));
        assert_eq!(banner_hex("#1c58d").as_deref(), None);
        assert_eq!(banner_hex("#1c58dz").as_deref(), None);
        assert_eq!(banner_hex("red"), None);
    }

    #[test]
    fn every_banner_swatch_round_trips_through_the_picker() {
        for (_, hex) in BANNER_SWATCHES {
            let color = oklch_of(hex).expect("a swatch parses");
            assert_eq!(crate::style::palette::css_hex(color.to_rgba()), hex);
            assert!(near(color, color));
        }
    }
}
