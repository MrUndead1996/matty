//! The Threads view (PLAN §4.4, DESIGN.md §4): every thread the user
//! follows, newest activity first, with the selected one open beside the
//! list. It replaces the channel view when the sidebar's Threads row is
//! chosen and never opens the right pane.

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, px,
};

use crate::channel::ReplySummary;
use crate::right_pane::{RightPaneContent, RightPaneView, ThreadModel};
use crate::settings::{ClockFormat, SettingsChanged, SettingsStore};
use crate::style::{self, TypeStyleExt as _, metrics, scaled};
use crate::t;
use crate::ui::{
    avatar::{Avatar, AvatarSize},
    badge::Badge,
    button::{Button, ButtonSize, ButtonVariant},
    menu::{Menu, MenuItem, MenuState},
    spinner::Spinner,
    theme::UiTheme,
    toggle_group::{ToggleGroup, ToggleGroupItem},
};

/// One followed thread, as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadRow {
    pub channel_id: SharedString,
    pub thread: ThreadModel,
    pub summary: ReplySummary,
}

impl ThreadRow {
    fn id(&self) -> &SharedString {
        &self.thread.root.id
    }
}

/// The user's followed threads, newest reply first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadsModel {
    pub threads: Vec<ThreadRow>,
    pub loading: bool,
    /// The server follows more threads than `threads` lists; reaching the
    /// end of the list pages them in (#122).
    pub more: bool,
    /// The last page failed; the list's last row offers Retry.
    pub failed: bool,
}

impl ThreadsModel {
    /// Threads with replies the user has not read.
    pub fn unread(&self) -> usize {
        self.threads
            .iter()
            .filter(|row| row.summary.unread())
            .count()
    }

    /// Mentions of the user in unread replies, across the threads (#124).
    pub fn mentions(&self) -> usize {
        self.threads
            .iter()
            .map(|row| row.summary.unread_mentions)
            .sum()
    }
}

/// What the view asks the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadsEvent {
    /// The user read every thread; sync marks them on the server.
    MarkAllRead,
    /// The user stopped following `root`.
    Unfollow(SharedString),
    /// The thread under `root` opened beside the list; `unread` when it
    /// had replies the user had not read, which opening reads.
    Open { root: SharedString, unread: bool },
    /// The list reached its last row while the server follows more
    /// threads; sync pages them in (#122).
    LoadMore,
    /// Show the thread's root in its channel (#1014).
    OpenInChannel {
        channel: SharedString,
        root: SharedString,
    },
    /// Open the thread in a window of its own, as the official client's
    /// thread menu offers.
    OpenInWindow {
        channel: SharedString,
        root: SharedString,
    },
    /// Copy the root's permalink (#1014).
    CopyLink {
        channel: SharedString,
        root: SharedString,
    },
    /// Read the thread's replies without opening it (#1014).
    Read(SharedString),
    /// Count the thread's newest reply unread again (#1106).
    Unread(SharedString),
    /// Save or unsave the thread's root post (#1106).
    Save { root: SharedString, saved: bool },
}

/// Groups a row with its options button, which shows on hover.
const ROW_GROUP: &str = "threads-row";

/// How close to the end of the list, in pixels, the next page is asked for.
const LOAD_MORE_WITHIN: f32 = 240.;

pub struct ThreadsView {
    /// Its part in the window's chrome (`crate::chrome`).
    chrome: crate::chrome::PaneChrome,
    model: ThreadsModel,
    selected: Option<SharedString>,
    unread_only: bool,
    /// The open thread, drawn by the same view as the right pane.
    detail: Entity<RightPaneView>,
    /// Where the list is scrolled, to ask for more threads near its end.
    scroll: gpui_kit::ScrollHandle,
    /// A page of threads is on its way (#122).
    loading_more: bool,
    /// A row's options, from its ⋯ button or a right click (#1014).
    row_menu: Entity<MenuState>,
    /// Whether the user saved a post, for a row menu's Save or Unsave.
    is_saved: Option<SavedLookup>,
}

/// Answers whether the user saved the post with this id.
pub type SavedLookup = std::rc::Rc<dyn Fn(&str, &gpui_kit::App) -> bool>;

impl EventEmitter<ThreadsEvent> for ThreadsView {}

impl ThreadsView {
    pub fn new(
        model: ThreadsModel,
        me: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(
            &SettingsStore::global(cx),
            |_, _, _: &SettingsChanged, cx| cx.notify(),
        )
        .detach();
        let detail = cx.new(|cx| RightPaneView::new(me, window, cx));
        let mut this = Self {
            chrome: Default::default(),
            model: ThreadsModel::default(),
            selected: None,
            unread_only: false,
            detail,
            scroll: gpui_kit::ScrollHandle::new(),
            loading_more: false,
            row_menu: cx.new(|cx| MenuState::new([], cx)),
            is_saved: None,
        };
        this.set_model(model, cx);
        this
    }

    /// Where a row menu learns whether the thread's root is saved.
    pub fn set_saved_lookup(&mut self, lookup: SavedLookup) {
        self.is_saved = Some(lookup);
    }

    pub fn model(&self) -> &ThreadsModel {
        &self.model
    }

    /// Replaces the list and keeps the selection when its thread is still
    /// there. Nothing opens by itself: a thread opens, and its replies are
    /// read, only when the user picks it
    /// (docs/specs/sidebar-places-and-switching.md §1).
    pub fn set_model(&mut self, model: ThreadsModel, cx: &mut Context<Self>) {
        self.model = model;
        self.loading_more = false;
        let keep = self
            .selected
            .as_ref()
            .filter(|id| self.model.threads.iter().any(|row| row.id() == *id))
            .cloned();
        self.select(keep, cx);
    }

    /// Arriving at Threads starts with no thread open, so nothing is read
    /// before the user picks one.
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.select(None, cx);
    }

    fn select(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        let changed = self.selected != id;
        self.selected = id.clone();
        let row = id.and_then(|id| self.model.threads.iter_mut().find(|row| *row.id() == id));
        let Some(row) = row else {
            self.detail
                .update(cx, |pane, cx| pane.set_content(None, cx));
            cx.notify();
            return;
        };
        // Opening a thread reads its replies.
        let unread = row.summary.unread();
        row.summary.mark_read();
        let root = row.id().clone();
        if changed {
            let content = Some(RightPaneContent::Thread(Box::new(row.thread.clone())));
            self.detail
                .update(cx, |pane, cx| pane.set_content(content, cx));
        }
        if changed || unread {
            cx.emit(ThreadsEvent::Open { root, unread });
        }
        cx.notify();
    }

    /// The open thread's root, for the window to open it in sync again
    /// when the view comes back.
    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    /// The pane the open thread is drawn in, for the window to handle its
    /// replies and actions as it does the right pane's.
    pub fn detail(&self) -> &Entity<RightPaneView> {
        &self.detail
    }

    /// Sync's latest of the open thread, with its replies.
    pub fn set_thread(&mut self, thread: ThreadModel, cx: &mut Context<Self>) {
        if self.selected.as_ref() == Some(&thread.root.id) {
            self.detail
                .update(cx, |pane, cx| pane.set_thread(thread, cx));
        }
    }

    /// Asks for the next page when the list's end is in reach and nothing
    /// stops it (#122). Before the list is laid out its scroll is unknown,
    /// so the check waits a frame.
    fn request_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.more || self.model.failed || self.loading_more {
            return;
        }
        if self.scroll.bounds().size.height <= px(0.) {
            window.request_animation_frame();
            return;
        }
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        if left > px(LOAD_MORE_WITHIN) {
            return;
        }
        self.loading_more = true;
        cx.emit(ThreadsEvent::LoadMore);
    }

    /// The list's last row while more threads are on the server: the next
    /// page's progress, or its failure with Retry.
    fn more_row(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        if !self.model.more {
            return None;
        }
        let theme = UiTheme::read(cx).clone();
        let row = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.space(2.))
            .px(theme.space(3.))
            .py(theme.space(3.))
            .text_size(theme.text(12.))
            .text_color(theme.colors.muted_foreground)
            .debug_selector(|| "threads.more".into());
        Some(if self.model.failed {
            row.child(t!("threads-more-failed"))
                .child(
                    div().debug_selector(|| "threads.more.retry".into()).child(
                        Button::new("threads.more.retry")
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .label(t!("threads-retry"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.failed = false;
                                this.loading_more = true;
                                cx.emit(ThreadsEvent::LoadMore);
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element()
        } else {
            row.child(
                Spinner::new("threads.more.spinner")
                    .label(t!("threads-loading-more"))
                    .size(px(14.)),
            )
            .child(t!("threads-loading-more-text"))
            .into_any_element()
        })
    }

    /// Under the last thread once none are left to load: where older
    /// conversations are, as the web app's Threads list ends.
    fn end_row(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        if self.model.more || self.unread_only {
            return None;
        }
        let theme = UiTheme::read(cx).clone();
        let search = "Search"; // i18n-ignore: the action's name
        let hint = match crate::actions::shortcut_for(search) {
            Some(keys) => t!("threads-end-hint", keys = keys.to_string()),
            None => t!("threads-end-search"),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(theme.space(1.))
                .px(theme.space(3.))
                .py(theme.space(4.))
                .text_size(theme.text(12.))
                .text_color(theme.colors.muted_foreground)
                .debug_selector(|| "threads.end".into())
                .child(
                    div()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(t!("threads-end")),
                )
                .child(hint)
                .into_any_element(),
        )
    }

    fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        for row in &mut self.model.threads {
            row.summary.mark_read();
        }
        cx.emit(ThreadsEvent::MarkAllRead);
        cx.notify();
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
        let unread = self.model.unread();
        let filter: SharedString = if self.unread_only { "unread" } else { "all" }.into();
        let item = |id: &'static str, value: &'static str, text: SharedString| {
            ToggleGroupItem::new(id, value)
                .aria_label(text.clone())
                .px(theme.space(2.5))
                .child(text)
        };
        div()
            .flex_shrink_0()
            .h(scaled(&theme, metrics::HEADER_HEIGHT))
            .px(scaled(&theme, metrics::GUTTER))
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.space(3.))
            .border_b(style::hairline())
            .border_color(theme.colors.border)
            .child(
                crate::chrome::exclude_from_drag(div())
                    .flex()
                    .items_center()
                    .gap(theme.space(3.))
                    .child(
                        div()
                            .type_style(style::TITLE, &theme)
                            .text_color(theme.colors.foreground)
                            .child(t!("threads-title")),
                    )
                    .child(
                        ToggleGroup::new("threads.filter")
                            .aria_label(t!("threads-filter"))
                            .segmented(true)
                            .value([filter])
                            .item(item("threads.filter.all", "all", t!("threads-filter-all")))
                            .item(item(
                                "threads.filter.unread",
                                "unread",
                                if unread > 0 {
                                    t!("threads-filter-unread-count", count = unread)
                                } else {
                                    t!("threads-filter-unread")
                                },
                            ))
                            .on_change({
                                let view = cx.entity().downgrade();
                                move |values: &[SharedString], _, cx| {
                                    let unread_only =
                                        values.first().is_some_and(|value| value == "unread");
                                    view.update(cx, |this, cx| {
                                        this.unread_only = unread_only;
                                        cx.notify();
                                    })
                                    .ok();
                                }
                            }),
                    ),
            )
            .when(unread > 0, |this| {
                // An icon, so the header fits beside a thread in longer
                // languages (#568); the words are in its tooltip and name.
                let label = t!("threads-mark-all-read");
                let button = style::tipped(
                    "threads.mark-all-read.tip",
                    label.clone(),
                    Button::new("threads.mark-all-read")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Icon)
                        .aria_label(label)
                        .child(
                            lucide(LucideIcon::CheckCheck)
                                .size(scaled(&theme, metrics::ICON))
                                .text_color(theme.colors.muted_foreground),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.mark_all_read(cx))),
                );
                this.child(crate::chrome::exclude_from_drag(div()).child(button))
            })
    }

    /// What the detail side shows before a thread is picked: like the
    /// official client, it says how many threads have unread replies and
    /// offers to show only those.
    fn pick_a_thread(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let unread = self.model.unread();
        if unread == 0 || self.unread_only {
            // The pane is not a flex column, so the empty state is given
            // the full height to center in.
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(style::centered_empty(
                    LucideIcon::MessageSquareText,
                    t!("threads-pick"),
                    t!("threads-pick-hint"),
                    cx,
                ))
                .into_any_element();
        }
        let theme = UiTheme::read(cx).clone();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(theme.space(6.))
            .child(
                style::empty_state(
                    LucideIcon::MessageSquareText,
                    t!("threads-catch-up"),
                    t!("threads-catch-up-hint", count = unread),
                    cx,
                )
                .content(
                    gpuicn::empty::EmptyContent::new().child(
                        Button::new("threads.show-unread")
                            .variant(ButtonVariant::Outline)
                            .size(ButtonSize::Sm)
                            .label(t!("threads-show-unread"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.unread_only = true;
                                cx.notify();
                            })),
                    ),
                ),
            )
            .into_any_element()
    }

    /// Opens the options of the thread under `root` at `at`.
    fn open_row_menu(
        &mut self,
        root: &SharedString,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.model.threads.iter().find(|row| row.id() == root) else {
            return;
        };
        let view = cx.entity().downgrade();
        let emit = |id: &'static str, label: SharedString, event: ThreadsEvent| {
            let view = view.clone();
            MenuItem::new(id, label).on_click(move |_, _, cx| {
                view.update(cx, |this, cx| this.on_row_menu(event.clone(), cx))
                    .ok();
            })
        };
        let (channel, root) = (row.channel_id.clone(), row.id().clone());
        let mut items = vec![
            emit(
                "threads.row.open-in-channel",
                t!("threads-open-in-channel"),
                ThreadsEvent::OpenInChannel {
                    channel: channel.clone(),
                    root: root.clone(),
                },
            ),
            emit(
                "threads.row.open-in-window",
                t!("threads-open-in-window"),
                ThreadsEvent::OpenInWindow {
                    channel: channel.clone(),
                    root: root.clone(),
                },
            ),
            emit(
                "threads.row.copy-link",
                t!("threads-copy-link"),
                ThreadsEvent::CopyLink {
                    channel,
                    root: root.clone(),
                },
            ),
        ];
        items.push(if row.summary.unread() {
            emit(
                "threads.row.read",
                t!("threads-mark-read"),
                ThreadsEvent::Read(root.clone()),
            )
        } else {
            emit(
                "threads.row.unread",
                t!("threads-mark-unread"),
                ThreadsEvent::Unread(root.clone()),
            )
        });
        let saved = self
            .is_saved
            .as_ref()
            .is_some_and(|is_saved| is_saved(&root, cx));
        items.push(emit(
            "threads.row.save",
            if saved {
                t!("threads-unsave")
            } else {
                t!("threads-save")
            },
            ThreadsEvent::Save {
                root: root.clone(),
                saved: !saved,
            },
        ));
        items.push(MenuItem::separator());
        items.push(emit(
            "threads.row.unfollow",
            t!("threads-unfollow"),
            ThreadsEvent::Unfollow(root),
        ));
        self.row_menu.update(cx, |menu, cx| {
            menu.set_items(items, cx);
            menu.open_at(Some(at), window, cx);
        });
    }

    fn on_row_menu(&mut self, event: ThreadsEvent, cx: &mut Context<Self>) {
        match &event {
            ThreadsEvent::Read(root) => {
                if let Some(row) = self.model.threads.iter_mut().find(|row| row.id() == root) {
                    row.summary.unread_replies = 0;
                    row.summary.unread_mentions = 0;
                }
            }
            ThreadsEvent::Unread(root) => {
                if let Some(row) = self.model.threads.iter_mut().find(|row| row.id() == root) {
                    row.summary.unread_replies = row.summary.unread_replies.max(1);
                }
            }
            ThreadsEvent::Unfollow(root) => {
                self.model.threads.retain(|row| row.id() != root);
                if self.selected.as_ref() == Some(root) {
                    self.selected = None;
                }
            }
            _ => {}
        }
        cx.emit(event);
        cx.notify();
    }

    fn row(&self, row: &ThreadRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let clock = ClockFormat::current(cx);
        let root = &row.thread.root;
        let selected = self.selected.as_ref() == Some(row.id());
        let id = row.id().clone();
        let id_for_badge = id.clone();
        let (menu_id, context_id) = (id.clone(), id.clone());
        let initial: String = root.author.chars().take(1).collect();
        let channel = row.thread.place().to_string();
        let replies = replies_label(&row.summary);
        let unread = row.summary.unread();
        let mentions = row.summary.unread_mentions;
        div()
            .id(gpui_kit::ElementId::Name(format!("threads.{id}").into()))
            .role(gpui_kit::Role::Button)
            .aria_label(t!(
                "threads-row-label",
                author = root.author.to_string(),
                replies = replies.to_string(),
                mentions = mentions,
                channel = channel.clone()
            ))
            .mx(theme.space(2.))
            .px(theme.space(3.))
            .py(theme.space(2.5))
            .rounded(theme.radius.md)
            .flex()
            .gap(theme.space(3.))
            .cursor_pointer()
            .when(selected, |this| this.bg(theme.colors.accent))
            .when(!selected, |this| {
                this.hover(|style| style.bg(theme.colors.accent.opacity(0.6)))
            })
            .group(ROW_GROUP)
            .relative()
            .on_mouse_down(
                gpui_kit::MouseButton::Right,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.open_row_menu(&context_id, event.position, window, cx)
                }),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(Some(id.clone()), cx)))
            .child(
                div()
                    .absolute()
                    .top(theme.space(1.))
                    .right(theme.space(2.))
                    .invisible()
                    .group_hover(ROW_GROUP, |style| style.visible())
                    .child(
                        Button::new(gpui_kit::ElementId::Name(
                            format!("threads.{}.options", row.id()).into(),
                        ))
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::IconSm)
                        .aria_label(t!("threads-options"))
                        .child(
                            lucide(LucideIcon::Ellipsis)
                                .size(scaled(&theme, metrics::ICON_SMALL))
                                .text_color(theme.colors.foreground),
                        )
                        .on_click(cx.listener(
                            move |this, event: &gpui_kit::ClickEvent, window, cx| {
                                cx.stop_propagation();
                                this.open_row_menu(&menu_id, event.position(), window, cx)
                            },
                        )),
                    ),
            )
            .child(crate::avatars::with_picture(
                Avatar::new(gpui_kit::ElementId::Name(
                    format!("threads.{}.avatar", row.id()).into(),
                ))
                .size(AvatarSize::Default)
                .fallback(initial)
                .aria_label(root.author.clone()),
                &root.author_id,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(theme.space(1.5))
                            .child(
                                div()
                                    .type_style(style::UI_STRONG, &theme)
                                    .text_color(theme.colors.foreground)
                                    .child(root.author.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .type_style(style::META, &theme)
                                    .text_color(theme.colors.muted_foreground)
                                    .child(t!("threads-in-channel", channel = channel.clone())),
                            )
                            .child(
                                // The options button takes its place on hover.
                                div()
                                    .type_style(style::META, &theme)
                                    .text_color(theme.colors.muted_foreground)
                                    .group_hover(ROW_GROUP, |style| style.invisible())
                                    .child(last_reply_ago(
                                        &row.summary,
                                        &crate::clock::now(),
                                        clock,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .max_h(theme.space(9.))
                            .overflow_hidden()
                            .type_style(style::UI, &theme)
                            .text_color(theme.colors.muted_foreground)
                            .child(snippet(&root.body)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme.space(2.))
                            .pt(theme.space(0.5))
                            .child(
                                crate::avatars::group(
                                    &format!("threads.{}.people", row.id()),
                                    row.summary.participants.iter().zip(
                                        row.summary
                                            .participant_ids
                                            .iter()
                                            .map(SharedString::as_ref)
                                            .chain(std::iter::repeat("")),
                                    ),
                                    cx,
                                )
                                .max(3),
                            )
                            .child(
                                div()
                                    .type_style(
                                        if unread {
                                            style::UI_STRONG
                                        } else {
                                            style::META
                                        },
                                        &theme,
                                    )
                                    .text_color(if unread {
                                        theme.colors.primary
                                    } else {
                                        theme.colors.muted_foreground
                                    })
                                    .child(replies),
                            ),
                    ),
            )
            .when(mentions > 0, |this| {
                // Mentions show as a channel row shows them: a count pill
                // in place of the unread dot.
                this.child(
                    div()
                        .flex_shrink_0()
                        .group_hover(ROW_GROUP, |style| style.invisible())
                        .debug_selector(move || format!("threads.{}.mentions", id_for_badge))
                        .child(
                            Badge::count(mentions, 99)
                                .h(theme.space(4.5))
                                .min_w(theme.space(4.5))
                                .px(theme.space(1.5))
                                .text_size(theme.text(11.))
                                .line_height(theme.text(11.)),
                        ),
                )
            })
            .when(unread && mentions == 0, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .group_hover(ROW_GROUP, |style| style.invisible())
                        .mt(theme.space(1.5))
                        .size(theme.space(2.))
                        .rounded_full()
                        .bg(theme.colors.primary),
                )
            })
    }

    fn empty(&self, cx: &App) -> impl IntoElement + use<> {
        let (title, description) = if self.unread_only {
            (t!("threads-empty-unread"), t!("threads-empty-unread-hint"))
        } else {
            (t!("threads-empty"), t!("threads-empty-hint"))
        };
        style::centered_empty(LucideIcon::MessagesSquare, title, description, cx)
    }
}

/// What a row says of its replies: how many are unread, or how many
/// there are once all are read (#124).
fn replies_label(summary: &ReplySummary) -> SharedString {
    match summary.unread_replies {
        0 => t!("threads-replies", count = summary.count),
        n => t!("threads-new-replies", count = n),
    }
}

/// When a thread last moved, the way Mattermost's Threads list says it:
/// "5 minutes ago", "yesterday", "last week". Falls back to the reply
/// footer's time or day when the moment is unknown.
fn last_reply_ago(summary: &ReplySummary, now: &jiff::Zoned, clock: ClockFormat) -> SharedString {
    ago(summary.last_at, now).unwrap_or_else(|| summary.last_reply_label(clock))
}

/// How long before `now` the moment `millis` (Unix milliseconds) was, as
/// Mattermost's lists say it: "now", "5 minutes ago", "yesterday", "last
/// week". `None` when the moment is unknown.
pub(crate) fn ago(millis: i64, now: &jiff::Zoned) -> Option<SharedString> {
    if millis <= 0 {
        return None;
    }
    let at = jiff::Timestamp::from_millisecond(millis).ok()?;
    let seconds = now.timestamp().as_second() - at.as_second();
    if seconds < 60 {
        return Some(t!("threads-ago-now"));
    }
    if seconds < 60 * 60 {
        return Some(t!("threads-ago-minutes", count = seconds / 60));
    }
    if seconds < 24 * 60 * 60 {
        return Some(t!("threads-ago-hours", count = seconds / (60 * 60)));
    }
    let then = at.to_zoned(now.time_zone().clone()).date();
    let days = i64::from(
        now.date()
            .since(then)
            .map(|span| span.get_days())
            .unwrap_or_default(),
    );
    Some(if days < 7 {
        t!("threads-ago-days", count = days.max(1))
    } else if days < 30 {
        t!("threads-ago-weeks", count = days / 7)
    } else if days < 365 {
        t!("threads-ago-months", count = (days / 30).max(1))
    } else {
        t!("threads-ago-years", count = days / 365)
    })
}

/// The first line of a Markdown body as plain text, for a list row.
fn snippet(body: &str) -> String {
    let line = body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("```"))
        .unwrap_or("");
    // Rendered as the message would be, so entities read as characters and
    // HTML stays text, as in Mattermost.
    crate::channel::plain_text(line).trim().to_string()
}

impl Render for ThreadsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.request_more(window, cx);
        let theme = UiTheme::read(cx).clone();
        let rows: Vec<ThreadRow> = self
            .model
            .threads
            .iter()
            .filter(|row| !self.unread_only || row.summary.unread())
            .cloned()
            .collect();
        let list = div()
            .w(scaled(&theme, metrics::THREADS_LIST_WIDTH))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .border_r(style::hairline())
            .border_color(theme.colors.border)
            .child({
                let header = self.header(cx);
                crate::chrome::frame("threads.header", self.chrome, header, window, cx)
            })
            .child(if rows.is_empty() {
                self.empty(cx).into_any_element()
            } else {
                div()
                    .id("threads.list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .py(theme.space(2.))
                    .flex()
                    .flex_col()
                    .gap(theme.space(0.5))
                    .children(rows.iter().map(|row| self.row(row, cx)))
                    .children(self.more_row(cx))
                    .children(self.end_row(cx))
                    .into_any_element()
            });
        div()
            .size_full()
            .min_w_0()
            .flex()
            .bg(theme.colors.background)
            .child(list)
            .child(
                Menu::new(&self.row_menu, t!("threads-options"))
                    .context_area(div())
                    .disabled(true),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(if self.selected.is_some() {
                        self.detail.clone().into_any_element()
                    } else {
                        self.pick_a_thread(cx)
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn rows_say_how_long_ago_the_thread_moved() {
        let now: jiff::Zoned = "2026-12-01T12:00:00+00:00[UTC]".parse().unwrap();
        let ago = |at: &str| {
            let at: jiff::Zoned = at.parse().unwrap();
            let summary = ReplySummary {
                count: 1,
                last_time: 0,
                last_day: "Monday".into(),
                last_at: at.timestamp().as_millisecond(),
                participants: Vec::new(),
                participant_ids: Vec::new(),
                following: true,
                unread_replies: 0,
                unread_mentions: 0,
            };
            last_reply_ago(&summary, &now, ClockFormat::TwentyFourHour).to_string()
        };
        assert_eq!(ago("2026-12-01T11:59:30+00:00[UTC]"), "now");
        assert_eq!(ago("2026-12-01T11:55:00+00:00[UTC]"), "5 minutes ago");
        assert_eq!(ago("2026-12-01T09:00:00+00:00[UTC]"), "3 hours ago");
        assert_eq!(ago("2026-11-30T09:00:00+00:00[UTC]"), "yesterday");
        assert_eq!(ago("2026-11-27T09:00:00+00:00[UTC]"), "4 days ago");
        assert_eq!(ago("2026-11-22T09:00:00+00:00[UTC]"), "last week");
        assert_eq!(ago("2026-11-10T09:00:00+00:00[UTC]"), "3 weeks ago");
        assert_eq!(ago("2026-09-01T09:00:00+00:00[UTC]"), "3 months ago");
    }

    /// #122: a list that ends short of the server's threads asks for the
    /// next page once, shows its progress, and after a failure waits for
    /// Retry.
    #[gpui_kit::test]
    fn the_end_of_the_list_asks_for_more_threads(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let model = |more, failed| ThreadsModel {
            more,
            failed,
            ..crate::preview::threads()
        };
        let window =
            cx.add_window(|window, cx| ThreadsView::new(model(true, false), "me", window, cx));
        let view = window.root(cx).unwrap();
        let events = Rc::new(RefCell::new(0));
        cx.update(|cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &ThreadsEvent, _| {
                if matches!(event, ThreadsEvent::LoadMore) {
                    *events.borrow_mut() += 1;
                }
            })
            .detach();
        });
        let mut cx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        let draw = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        };
        for _ in 0..3 {
            draw(&mut cx);
        }
        assert_eq!(*events.borrow(), 1, "asked once");
        assert!(cx.debug_bounds("threads.more").is_some());
        assert!(cx.debug_bounds("threads.end").is_none(), "more are coming");

        cx.update(|_, cx| view.update(cx, |view, cx| view.set_model(model(true, true), cx)));
        draw(&mut cx);
        assert_eq!(*events.borrow(), 1, "a failed page waits for Retry");
        let retry = cx.debug_bounds("threads.more.retry").expect("Retry shows");
        cx.simulate_click(retry.center(), Default::default());
        draw(&mut cx);
        assert_eq!(*events.borrow(), 2);

        cx.update(|_, cx| view.update(cx, |view, cx| view.set_model(model(false, false), cx)));
        draw(&mut cx);
        assert_eq!(*events.borrow(), 2, "every thread is listed");
        assert!(cx.debug_bounds("threads.more").is_none());
        assert!(cx.debug_bounds("threads.end").is_some(), "the end says so");
    }

    /// #124: a row counts its unread replies, not all of them, and shows
    /// its mentions as a badge.
    #[gpui_kit::test]
    fn rows_count_unread_replies_and_badge_mentions(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let model = crate::preview::threads();
        let summary = |root: &str| {
            model
                .threads
                .iter()
                .find(|row| row.id().as_ref() == root)
                .map(|row| row.summary.clone())
                .unwrap()
        };
        // 12 replies, 3 of them unread.
        assert_eq!(replies_label(&summary("p5")), "3 new replies");
        assert_eq!(replies_label(&summary("p2")), "1 new reply");
        assert_eq!(replies_label(&summary("p8")), "3 replies");
        assert_eq!((model.unread(), model.mentions()), (3, 1));

        let window = cx.add_window(|window, cx| ThreadsView::new(model, "me", window, cx));
        let view = window.root(cx).unwrap();
        let mut cx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        let draw = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        };
        draw(&mut cx);
        // Nothing opens by itself, so nothing is read on arrival
        // (docs/specs/sidebar-places-and-switching.md §1).
        assert_eq!(
            view.read_with(&cx, |view, _| view.selected().cloned()),
            None
        );
        assert_eq!(view.read_with(&cx, |view, _| view.model().unread()), 3);
        assert!(cx.debug_bounds("threads.p6.mentions").is_some());
        assert!(cx.debug_bounds("threads.p5.mentions").is_none());

        // Opening the mentioned thread reads its mentions too.
        cx.update(|_, cx| view.update(cx, |view, cx| view.select(Some("p6".into()), cx)));
        draw(&mut cx);
        assert!(cx.debug_bounds("threads.p6.mentions").is_none());
        assert_eq!(view.read_with(&cx, |view, _| view.model().mentions()), 0);
    }

    #[test]
    fn snippet_takes_the_first_plain_line() {
        assert_eq!(
            snippet("Two small **comments**.\n\nMore"),
            "Two small comments."
        );
        assert_eq!(snippet("```rust\nlet x = 1;\n```"), "let x = 1;");
        assert_eq!(snippet(""), "");
        assert_eq!(snippet("> quoted"), "quoted");
        assert_eq!(
            snippet("<b>HTML is shown as text</b> & entities &amp; &lt;"),
            "<b>HTML is shown as text</b> & entities & <"
        );
        assert_eq!(snippet("# Heading with a_b"), "Heading with a_b");
    }
}
