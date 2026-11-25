//! The main window frame from PLAN §4.1 and DESIGN.md §4: a title bar that
//! holds navigation and the quick switcher, then the team rail, sidebar,
//! channel view and right pane. In M0 the rail and right pane stay hidden
//! (the rail appears with a second team, the right pane with threads and
//! search), the sidebar shows its loading rows and the channel view shows an
//! empty state until sync lands.

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};

use crate::account::{Account, AccountEvent, AccountView};
use crate::actions::{
    self, AllUnreads, BrowseChannels, ChannelInfo, CreateChannel, DirectMessagesMenu,
    ExpandRightPane, FocusComposer, FocusSearch, HistoryBack, HistoryForward, MarkAllRead,
    MarkChannelRead, NextChannel, NextUnreadChannel, OpenInNewWindow, OpenSettings,
    PreviousChannel, PreviousUnreadChannel, QuickSwitcher, ReactToLastMessage, RecentMentions,
    ResetZoom, SavedMessages, Search, ShowShortcuts, ToggleRightPane, ToggleSidebar, UnreadsFilter,
    UploadFiles, ZoomIn, ZoomOut,
};
use crate::channel::{ChannelEvent, ChannelView};
use crate::directory::{BrowseView, CreateChannelView, DirectoryEvent, NewMessageView};
use crate::drafts::{DraftsEvent, DraftsModel, DraftsView};
use crate::live::{ChannelUpdate, Live};
use crate::login::{LoginEvent, LoginModel, LoginStep, LoginView, SignInMethods, SsoProvider};
use crate::right_pane::{RightPaneContent, RightPaneEvent, RightPaneView, SearchModel};
use crate::settings::{
    LogLevel, RIGHT_PANE_MAX, RIGHT_PANE_MIN, RemoteImages, SIDEBAR_MAX, SIDEBAR_MIN,
    SettingsChanged, SettingsStore, WindowGeometry, ZOOM_STEP,
};
use crate::sidebar::{SidebarEvent, SidebarModel, SidebarView, Step};
use crate::style::{self, TypeStyleExt as _, metrics, scaled};
use crate::switcher::{Switcher, SwitcherEvent};
use crate::teams::TeamsModel;
use crate::threads::{ThreadsEvent, ThreadsModel, ThreadsView};
use crate::ui::{
    button::{Button, ButtonSize, ButtonVariant},
    dialog::{DialogHandle, dialog, dialog_popup},
    drawer::{Drawer, DrawerContent, DrawerHandle, DrawerSide},
    input::{InputEvent, InputState},
    markdown::selection_root,
    resizable::{PaneLimits, Resizable},
    select::SelectState,
    theme::{UiTheme, transition_value},
    title_bar::TitleBar,
    toast::{Notice, ToastState},
};

/// Channel info loads the member list as it opens up to this many members.
const MEMBERS_AT_OPEN: usize = 200;

/// The log detail choices: the setting, the picker's value and its label.
const LOG_LEVELS: [(LogLevel, &str, &str); 5] = [
    (LogLevel::Error, "error", "Errors only"),
    (LogLevel::Warn, "warn", "Warnings"),
    (LogLevel::Info, "info", "Normal"),
    (LogLevel::Debug, "debug", "Detailed"),
    (LogLevel::Trace, "trace", "Everything"),
];

/// Whether Matty can reach the server (PLAN §4.5: network errors become a
/// banner, never a dialog). Sync sets it; the window only draws it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ConnectionState {
    #[default]
    Online,
    /// Trying again on its own; `attempt` counts from 1.
    Reconnecting { attempt: u32 },
    /// Gave up until asked; cached content stays usable.
    Offline,
    /// The web demo's sample workspace: no server, nothing leaves the page.
    Demo,
}

/// An announcement's words for the banner, with where its links are: the
/// banner is one line in the server's colors, so it keeps Markdown's links
/// and drops the rest of the markup.
pub(crate) fn announcement_text(text: &str) -> (String, Vec<(std::ops::Range<usize>, String)>) {
    static LINK: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\[([^\]]+)\]\(([^)\s]+)\)|<?(https?://[^\s>]+[^\s>.,;:!?)])>?")
            .expect("a valid pattern")
    });
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut plain = String::new();
    let mut links = Vec::new();
    let mut rest = 0;
    let strip = |words: &str| words.replace("**", "").replace("__", "").replace('`', "");
    for found in LINK.captures_iter(&text) {
        let Some(whole) = found.get(0) else { continue };
        plain.push_str(&strip(&text[rest..whole.start()]));
        let (label, url) = match (found.get(1), found.get(2), found.get(3)) {
            (Some(label), Some(url), _) => (strip(label.as_str()), url.as_str()),
            (_, _, Some(url)) => (url.as_str().to_string(), url.as_str()),
            _ => continue,
        };
        let begin = plain.len();
        plain.push_str(&label);
        links.push((begin..plain.len(), url.to_string()));
        rest = whole.end();
    }
    plain.push_str(&strip(&text[rest..]));
    (plain, links)
}

/// What the connection banner says for `state` with `queued` messages
/// waiting, and whether it is the offline one (with Retry now); `None`
/// when online (#162).
fn banner_text(state: &ConnectionState, queued: usize) -> Option<(SharedString, bool)> {
    let (text, offline): (SharedString, bool) = match state {
        ConnectionState::Online => return None,
        ConnectionState::Reconnecting { attempt } if *attempt <= 1 => {
            ("Connection lost. Reconnecting…".into(), false)
        }
        ConnectionState::Reconnecting { attempt } => (
            format!("Connection lost. Reconnecting (attempt {attempt})…").into(),
            false,
        ),
        ConnectionState::Offline => (
            "You're offline. Matty shows what it has and sends when you're back.".into(),
            true,
        ),
        ConnectionState::Demo => (
            "This is a demo workspace with sample data. Nothing you do here leaves your browser."
                .into(),
            false,
        ),
    };
    // What is waiting goes when the connection is back (#195).
    let text = match queued {
        0 => text,
        1 => format!("{text} 1 message waiting to send.").into(),
        n => format!("{text} {n} messages waiting to send.").into(),
    };
    Some((text, offline))
}

/// `chat.example.com` from `https://chat.example.com`.
fn host(url: &str) -> String {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .to_string()
}

fn event_url(event: &LoginEvent) -> String {
    match event {
        LoginEvent::CheckServer(url) => url.clone(),
        _ => String::new(),
    }
}

/// The channel view's minimum width beside the sidebar.
const CONTENT_MIN: f32 = 260.;
/// How long the open channel waits after a post before it checks whether
/// the user saw it (#145).
const VIEW_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(1);

/// What decides whether the open channel counts as viewed (#145).
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// A Matty window has focus.
    focused: bool,
    /// The channel is on screen, not Threads or Drafts.
    channel_shown: bool,
    /// A drawer covers the channel.
    covered: bool,
    /// The list is at its newest post.
    at_newest: bool,
    /// The sidebar marks the channel unread.
    unread: bool,
    /// The user marked it unread and has not left it since.
    kept_unread: bool,
}

impl Seen {
    fn views(self) -> bool {
        self.unread
            && !self.kept_unread
            && self.focused
            && self.channel_shown
            && !self.covered
            && self.at_newest
    }
}

/// Below this window width the right pane overlays the channel as a drawer
/// instead of splitting it (PLAN §4.1 narrow windows).
const NARROW_RIGHT_PANE: f32 = 900.;
/// Below this window width the sidebar collapses to a drawer opened from the
/// title bar (PLAN §4.1 narrow windows).
const NARROW_SIDEBAR: f32 = 640.;
/// The width of gpuicn's Resizable handle, counted when turning the
/// persisted right-pane width into the channel width the split wants.
const SPLIT_HANDLE: f32 = 8.;
/// The text size presets the Preferences sheet offers, within the
/// 0.8–1.5 range settings accept.
const TEXT_SIZES: &[(&str, f32)] = &[
    ("small", 0.9),
    ("default", 1.),
    ("large", 1.15),
    ("larger", 1.3),
];

/// The server the preview's links point at, as its Copy link writes them.
const PREVIEW_SERVER: &str = "https://chat.example.com";

/// What a toast's Retry button runs.
type Retry = Box<dyn Fn(&mut Window, &mut gpui_kit::App)>;

mod background;
pub(crate) use background::start_early;
mod drafts;
mod font_menus;
mod other_servers;
mod popouts;
mod priority;
mod quick_switch;
mod servers;
mod settings_pages;
mod settings_view;
mod slash;
mod sounds;
mod split;
mod sso;
mod style_editor;
mod style_library;
mod style_preview;
#[cfg(target_os = "windows")]
mod taskbar;
mod teams;
mod terms;
mod triage;
#[cfg(target_os = "windows")]
mod window_geometry;

/// A thread the user is about to move, once the switcher picked where.
#[derive(Clone, Debug)]
struct MoveThread {
    post: SharedString,
    to: SharedString,
    /// The destination's sidebar name.
    name: SharedString,
    /// Either side is private or a conversation, so who can read it
    /// changes.
    access_changes: bool,
}

pub struct MainWindow {
    settings: Entity<SettingsStore>,
    /// Shown until a session exists; sync replaces it with the workspace.
    login: Option<Entity<LoginView>>,
    sidebar: Entity<SidebarView>,
    channel: Entity<ChannelView>,
    switcher: Entity<Switcher>,
    right_pane: Entity<RightPaneView>,
    /// The title bar avatar and its menu: presence, status, sign out.
    account: Entity<AccountView>,
    focus: FocusHandle,
    /// The channel the sidebar selected; the channel view follows it in M1.
    selected_channel: Option<gpui_kit::SharedString>,
    /// Cmd+Shift+D hides the sidebar for this session.
    sidebar_visible: bool,
    /// Settings, while open (#732).
    settings_host: settings_view::SettingsHost,
    /// This window, for what Settings' pages do in it.
    window_handle: gpui_kit::AnyWindowHandle,
    /// The cache limit last sent to sync.
    cache_limit_sent: Option<u32>,
    /// Preferences' field for a new mention keyword, added on Enter or
    /// when the field loses focus (#192).
    keywords: Entity<InputState>,
    /// Preferences' field for a new highlight-only keyword (#192).
    highlight_keywords: Entity<InputState>,
    /// The automatic reply's message (#969).
    auto_reply: Entity<InputState>,
    /// The server takes `highlight_keys`: it is licensed (#192).
    highlight_keys: bool,
    /// Preferences' interface and code font menus (#706).
    ui_font: Entity<SelectState>,
    code_font: Entity<SelectState>,
    /// Why the last font file could not be added.
    font_error: Option<SharedString>,
    /// The user's `notify_props` as the server last sent them.
    notify_props: Option<std::collections::HashMap<String, String>>,
    /// The server was told this device's time zone this session (#1016).
    zone_checked: bool,
    /// A test notification was asked for this session.
    test_notification_sent: bool,
    /// Whether the user may choose collapsed reply threads, and whether
    /// they are on (#157).
    collapsed_threads: Option<(bool, bool)>,
    /// The account has its own `name_format`, so the server's default
    /// (`TeammateNameDisplay`) does not apply unless the server locks it.
    account_chose_names: bool,
    /// Where notifications go on this platform (#141).
    notifier: Box<dyn matty_notify::Notifier>,
    #[cfg(target_os = "windows")]
    taskbar_badge: Option<taskbar::TaskbarBadge>,
    /// What the dock badge shows now (#141).
    badge: matty_notify::Badge,
    /// The Browse channels dialog, opened from the sidebar's plus menu.
    browse: Entity<BrowseView>,
    /// The Join a team dialog (#745), and the team joined that the window
    /// shows once it is in the team list.
    join_team_view: Entity<crate::directory::JoinTeamView>,
    /// Invite people to a team (#962), and the team it is open for.
    team_invite_view: Entity<crate::directory::AddMembersView>,
    inviting_team: Option<SharedString>,
    team_settings: Entity<crate::team_settings::TeamSettingsView>,
    integrations: Entity<crate::integrations::IntegrationsView>,
    file_preview: Entity<crate::file_preview::FilePreviewView>,
    about: Entity<crate::about::AboutView>,
    messaging_help: Entity<crate::messaging_help::MessagingHelpView>,
    team_members: Entity<crate::team_members::TeamMembersView>,
    user_groups: Entity<crate::user_groups::UserGroupsView>,
    group_editor: Entity<crate::user_groups::GroupEditorView>,
    joining: Option<SharedString>,
    /// "Leave {team}?" from a team tab's menu, for the team in `leaving`.
    leave_team_dialog: DialogHandle,
    leaving: std::rc::Rc<std::cell::RefCell<Option<(SharedString, SharedString)>>>,
    new_message: Entity<NewMessageView>,
    create_channel: Entity<CreateChannelView>,
    /// Name, rename and delete dialogs for sidebar categories (#208).
    categories: Entity<crate::categories::CategoryDialogs>,
    /// "Edit profile…" from the account menu (#212).
    profile_editor: Entity<crate::profile_editor::ProfileEditor>,
    /// "Security…" (#964).
    security: Entity<crate::security::SecurityView>,
    emoji_manager: Entity<crate::emoji_manager::EmojiManager>,
    /// Channels joined from Browse while in preview, so they open with an
    /// empty transcript until sync owns joining.
    joined: Vec<crate::channel::ChannelModel>,
    /// The teams and saved servers, behind the sidebar header's switcher.
    teams_model: Entity<TeamsModel>,
    /// Where the user last was in each team they left, by its sidebar id,
    /// to go back there when they switch back (#89).
    team_places: std::collections::HashMap<SharedString, SharedString>,
    /// Holds threads, search results and the other right-pane views (M1).
    right_pane_open: bool,
    /// The open right pane takes the channel's place instead of sitting
    /// beside it (Expand, Cmd/Ctrl+Shift+.), until it closes.
    right_pane_expanded: bool,
    /// In a narrow window the right pane is this drawer over the channel;
    /// `right_drawer_shown` says whether the handle was opened for the
    /// current `right_pane_open`, so a dismissal from the drawer (Escape,
    /// the backdrop) closes the pane too.
    right_drawer: DrawerHandle,
    right_drawer_shown: bool,
    /// In a narrow window the sidebar is this drawer from the left edge,
    /// opened from the title bar or Cmd/Ctrl+Shift+D and closed by picking a
    /// channel.
    sidebar_drawer: DrawerHandle,
    sidebar_drawer_open: bool,
    /// The hidden sidebar slid in over the content from the left edge
    /// (spec §3), what the pointer rests on that keeps it there, and the
    /// pending slide out after the pointer left them all.
    sidebar_peek: bool,
    peek_hover: PeekHover,
    peek_hide: Option<gpui_kit::Task<()>>,
    sidebar_drawer_shown: bool,
    /// The Threads view stands in for the channel while the sidebar's
    /// Threads row is chosen.
    threads: Entity<ThreadsView>,
    /// The notification queue, mounted once above the page (PLAN §4.5:
    /// results and failures of background work are toasts, never dialogs).
    toasts: Entity<ToastState>,
    /// An integration's interactive dialog (#211).
    interactive_dialog: Entity<crate::interactive_dialog::InteractiveDialogView>,
    /// Update checks and the "Restart to update" toast (#180).
    updater: Entity<crate::updater::UpdatePrompt>,
    threads_open: bool,
    drafts: Entity<DraftsView>,
    drafts_open: bool,
    connection: ConnectionState,
    /// What the banner last said, kept while it slides away after reconnecting.
    banner_last: ConnectionState,
    /// Messages waiting to send, for the banner (#195).
    queued: usize,
    /// The system console's announcement banner, when an admin set one.
    announcement: Option<matty_api::capabilities::Announcement>,
    /// The banner text the user closed, so it stays closed until an admin
    /// changes it.
    announcement_closed: Option<String>,
    /// The file whose public link this window asked for, to copy when it
    /// comes; another window's ask leaves the clipboard alone.
    asked_public_link: Option<SharedString>,
    /// Channels opened in order, for Back and Forward; `history_at` is the
    /// one shown now.
    history: Vec<SharedString>,
    history_at: usize,
    /// The sync engine, once there is an account to show.
    live: Option<Live>,
    _live_task: Option<gpui_kit::Task<()>>,
    /// Reads the computer's idle time and tells the servers, for their
    /// automatic Away.
    _idle_task: gpui_kit::Task<()>,
    /// Every saved server's sync, the shown one's included (#206).
    watches: background::Watches,
    /// The signed-out account's database and media folder, deleted once
    /// sync has ended the session (#160).
    forget: Option<(std::path::PathBuf, Option<std::path::PathBuf>)>,
    /// Clears typing notices as they run out.
    _typing_task: Option<gpui_kit::Task<()>>,
    /// Views the open channel a moment after a post arrives in it, if the
    /// user can see it then (#145).
    _view_task: Option<gpui_kit::Task<()>>,
    /// Urgent posts whose notification repeats until read or
    /// acknowledged (#220).
    persistent: matty_notify::Persistent,
    _persistent_task: Option<gpui_kit::Task<()>>,
    /// The open channel the user marked unread: it is not viewed again
    /// until they switch away and back (#146).
    kept_unread: Option<gpui_kit::SharedString>,
    /// The channel Alt+Shift+Up/Down last reached: while it is open,
    /// Escape reads it and moves on to the next unread (#223).
    triaging: Option<gpui_kit::SharedString>,
    /// Triage moved to another server: its first (or last) unread channel
    /// opens once its sidebar is here (#223).
    triage_on_load: Option<crate::sidebar::Step>,
    /// The server the sign-in card checked, for its next step.
    login_server: Option<String>,
    /// The browser sign-in the card waits on (#75).
    sso: Option<sso::PendingSso>,
    /// Split view's second pane and which pane has focus (#222).
    split: split::Split,
    /// The link sync is finding, with the permalink's post (#85, #103).
    link_asked: Option<(matty_sync::LinkQuery, Option<SharedString>)>,
    /// The team whose public channels `~` asked for (Browse's list).
    others_asked: Option<SharedString>,
    /// A link to a server being added, opened once signed in (#206).
    pending_page: Option<crate::server_links::PendingPage>,
    /// The web build's address named a channel at load or on Back: it
    /// opens once the server's teams are known.
    web_path: Option<String>,
    /// The join prompt for a link to a public channel the user is not in.
    link_join: DialogHandle,
    /// "Forward to …" with an optional comment, once the switcher picked
    /// where (#213).
    forward: Entity<crate::forward::ForwardView>,
    /// "Quarantine for Review": a reason and a comment for the content
    /// reviewers.
    flag: Entity<crate::flag::FlagView>,
    /// "Delete Message Now?" for a burn-on-read post, and which post and
    /// whether it is the user's own.
    burn_dialog: DialogHandle,
    /// "Mark all messages as read?" before Shift+Esc clears the team,
    /// and its "Don't ask me again" box.
    mark_all_dialog: DialogHandle,
    mark_all_quiet: bool,
    burning: std::rc::Rc<std::cell::RefCell<Option<(SharedString, bool)>>>,
    /// "Move thread to …?", for the post and the channel the switcher
    /// picked, with that channel's name and whether access changes.
    move_thread_dialog: DialogHandle,
    /// The server's custom terms of service, until the user accepts them.
    terms: Option<terms::PendingTerms>,
    /// The server requires multi-factor authentication, which the user
    /// has not turned on yet (#1284).
    mfa_setup: bool,
    moving: std::rc::Rc<std::cell::RefCell<Option<MoveThread>>>,
    link_join_offer: Option<crate::links::JoinOffer>,
    /// A permalink's post to show once its channel, just joined, opens.
    link_jump: Option<(SharedString, SharedString)>,
    sidebar_shown: bool,
}

impl MainWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = SettingsStore::global(cx);
        cx.observe_window_appearance(window, |_, window, cx| crate::apply_theme(window, cx))
            .detach();
        cx.subscribe_in(
            &settings,
            window,
            |this, store, _: &SettingsChanged, window, cx| {
                crate::apply_theme(window, cx);
                this.send_cache_limit(cx);
                this.refresh_servers(cx);
                this.update_badge(cx);
                let names = store.read(cx).get().name_format;
                let ask_images = store.read(cx).get().load_remote_images == RemoteImages::Ask;
                if let Some(live) = this.live.as_mut() {
                    let update = live.set_names(names);
                    this.apply_update(update, window, cx);
                }
                if let Some(live) = this.live.as_mut() {
                    let update = live.set_ask_remote_images(ask_images);
                    this.apply_update(update, window, cx);
                } else if crate::preview::enabled() {
                    cx.global::<crate::remote_images::RemoteImages>()
                        .set_ask_first(ask_images);
                }
                cx.notify();
            },
        )
        .detach();
        cx.observe_window_bounds(window, |this, window, cx| this.remember_bounds(window, cx))
            .detach();
        // The GIF picker's searches go to this window's sync (#958).
        let gif_search = crate::gifs::GifSearch::global(cx);
        cx.subscribe(&gif_search, |this, _, ask: &crate::gifs::Ask, _| {
            if let Some(live) = &this.live {
                live.send(matty_sync::Command::SearchGifs {
                    query: ask.query.clone(),
                    offset: ask.offset,
                    // Matty speaks English only so far.
                    lang: "en".into(),
                });
            }
        })
        .detach();
        // Settings goes with the window it sets.
        cx.on_release(|this: &mut Self, cx| {
            if let Some(handle) = this.settings_host.window.take() {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        })
        .detach();
        // Coming back to the window views the open channel if its newest
        // posts are on screen (#145).
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.view_if_seen(window, cx);
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // Closing a menu, popover or the channel that held focus leaves
        // nothing focused, and then no MainWindow shortcut (Cmd+, and the
        // rest) reaches the window until a click on a field. The window
        // takes focus back instead, as Zed's workspace does.
        cx.on_focus_lost(window, |this: &mut Self, window, cx| {
            window.focus(&this.focus, cx);
        })
        .detach();
        // The red button hides Matty where closing should keep it running
        // (#929); Cmd+W does the same through `CloseWindow` below.
        #[cfg(target_family = "wasm")]
        {
            // Files dropped or pasted in the browser go to the reply box
            // when it has the caret, else to the channel's.
            let incoming = crate::web_files::incoming();
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(files) = incoming.recv().await {
                    let added = this.update_in(cx, |this, window, cx| {
                        if this.right_pane.read(cx).reply_focused(window, cx) {
                            this.right_pane
                                .update(cx, |pane, cx| pane.add_sources(files, cx));
                        } else {
                            this.channel
                                .update(cx, |channel, cx| channel.add_sources(files, cx));
                        }
                    });
                    if added.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        {
            // Back, Forward or an edited address open the channel it names.
            let changes = crate::web_route::changes();
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(path) = changes.recv().await {
                    let opened = this.update_in(cx, |this, window, cx| {
                        this.web_path = Some(path);
                        this.open_pending_page(window, cx);
                    });
                    if opened.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        window.on_window_should_close(cx, |window, cx| {
            if crate::close_hides(cx) {
                crate::hide_for_close(cx);
                return false;
            }
            // The window owns every server's sync and the notifier (#932),
            // and GPUI cannot hide one window on Linux or Windows: with the
            // tray icon up, closing minimizes it, so messages keep coming
            // and notifying until Quit.
            if crate::tray_up(cx) {
                crate::minimize_for_close(window, cx);
                return false;
            }
            true
        });
        if crate::preview::enabled() {
            // Nothing to fetch in preview: its cards bring their images,
            // and "Ask" shows the placeholders (#159).
            let ask = settings.read(cx).get().load_remote_images == RemoteImages::Ask;
            cx.set_global(crate::remote_images::RemoteImages::new(
                std::rc::Rc::new(|_: &str| {}),
                ask,
            ));
        }
        let model = if crate::preview::enabled() {
            crate::preview::sidebar()
        } else {
            SidebarModel::loading()
        };
        let selected_channel = model.selected.clone();
        let switcher = cx.new(|cx| Switcher::new(&model, window, cx));
        cx.subscribe_in(
            &switcher,
            window,
            |this, _, event: &SwitcherEvent, window, cx| this.on_switcher_event(event, window, cx),
        )
        .detach();
        let directory: std::sync::Arc<[_]> = model
            .categories
            .iter()
            .flat_map(|category| category.rows.iter().cloned())
            .collect();
        let sidebar = cx.new(|cx| SidebarView::new("Matty", model, cx));
        let initial = selected_channel
            .as_deref()
            .filter(|_| crate::preview::enabled())
            .and_then(crate::preview::channel);
        // The display name comes from the session once sync owns it.
        let me = if crate::preview::enabled() {
            "Arya"
        } else {
            "You"
        };
        if crate::preview::enabled() {
            crate::preview::seed_drafts(cx);
            if crate::preview::seed_theme(cx) {
                crate::apply_theme(window, cx);
            }
        }
        let channel = cx.new(|cx| ChannelView::new(initial, me, window, cx));
        channel.update(cx, |channel, cx| {
            channel.set_directory(directory.clone(), cx)
        });
        let right_pane = cx.new(|cx| {
            let mut pane = RightPaneView::new(me, window, cx);
            pane.set_directory(directory.clone());
            pane
        });
        if crate::preview::enabled() {
            crate::attachments::allow_svgs(true);
            cx.set_global(crate::priority::Features::all());
            cx.set_global(crate::scheduled::Scheduled(crate::preview::scheduled()));
            cx.set_global(crate::preview::avatars());
            crate::preview::share_pictures(cx);
            cx.set_global(crate::preview::downloads());
        }
        let account = cx.new(|cx| AccountView::new(crate::preview::account(), window, cx));
        let browse = cx.new(|cx| BrowseView::new("Matty", window, cx));
        if crate::preview::enabled() {
            browse.update(cx, |browse, cx| {
                browse.set_channels(crate::preview::directory(), cx)
            });
        }
        let join_team_view = cx.new(|cx| crate::directory::JoinTeamView::new(window, cx));
        cx.subscribe_in(&join_team_view, window, Self::on_join_team_event)
            .detach();
        let team_invite_view = cx.new(|cx| crate::directory::AddMembersView::new(window, cx));
        cx.subscribe_in(&team_invite_view, window, Self::on_team_invite_event)
            .detach();
        let team_settings = cx.new(|cx| crate::team_settings::TeamSettingsView::new(window, cx));
        let file_preview = cx.new(|_| crate::file_preview::FilePreviewView::new());
        let about = cx.new(|_| crate::about::AboutView::new());
        let messaging_help = cx.new(|_| crate::messaging_help::MessagingHelpView::new());
        cx.subscribe_in(&team_settings, window, Self::on_team_settings_event)
            .detach();
        let team_members = cx.new(|cx| crate::team_members::TeamMembersView::new(window, cx));
        cx.subscribe_in(&team_members, window, Self::on_team_members_event)
            .detach();
        let user_groups = cx.new(|cx| crate::user_groups::UserGroupsView::new(window, cx));
        cx.subscribe_in(
            &user_groups,
            window,
            |this, _, event: &crate::user_groups::UserGroupsEvent, window, cx| match event {
                crate::user_groups::UserGroupsEvent::Open(group) => {
                    this.open_group(group.clone(), window, cx)
                }
                crate::user_groups::UserGroupsEvent::Create => {
                    this.edit_group(None, Vec::new(), window, cx)
                }
                crate::user_groups::UserGroupsEvent::Restore(group_id) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::ChangeGroup(
                            matty_sync::GroupChange::Restore {
                                group_id: group_id.clone(),
                            },
                        ));
                    }
                }
                crate::user_groups::UserGroupsEvent::Membership { group_id, join } => {
                    if let Some(live) = &this.live {
                        let group_id = group_id.clone();
                        let user_ids = vec![live.my_id().to_owned()];
                        live.send(matty_sync::Command::ChangeGroup(if *join {
                            matty_sync::GroupChange::AddMembers { group_id, user_ids }
                        } else {
                            matty_sync::GroupChange::RemoveMembers { group_id, user_ids }
                        }));
                    }
                }
            },
        )
        .detach();
        let group_editor = cx.new(|cx| crate::user_groups::GroupEditorView::new(window, cx));
        cx.subscribe_in(
            &group_editor,
            window,
            |this, _, event: &crate::user_groups::GroupEditorEvent, _, _| {
                let crate::user_groups::GroupEditorEvent::Save(changes) = event;
                if let Some(live) = &this.live {
                    for change in changes {
                        live.send(matty_sync::Command::ChangeGroup(change.clone()));
                    }
                }
            },
        )
        .detach();
        let integrations = cx.new(|cx| crate::integrations::IntegrationsView::new(window, cx));
        cx.subscribe_in(
            &integrations,
            window,
            |this, _, event: &crate::integrations::IntegrationsEvent, _, _| {
                let crate::integrations::IntegrationsEvent::Change(change) = event;
                if let Some(live) = &this.live {
                    live.send(matty_sync::Command::ChangeIntegration(change.clone()));
                }
            },
        )
        .detach();
        let new_message = cx.new(|cx| NewMessageView::new(window, cx));
        if crate::preview::enabled() {
            new_message.update(cx, |view, cx| {
                view.set_profiles(crate::preview::profiles(), cx)
            });
        }
        let create_channel = cx.new(|cx| CreateChannelView::new(window, cx));
        let categories = cx.new(|cx| crate::categories::CategoryDialogs::new(window, cx));
        cx.subscribe(
            &categories,
            |this, _, event: &crate::categories::CategoryEvent, _| {
                this.category_changed(event);
            },
        )
        .detach();
        let emoji_manager = cx.new(|cx| crate::emoji_manager::EmojiManager::new(window, cx));
        cx.subscribe(
            &emoji_manager,
            |this, _, event: &crate::emoji_manager::EmojiManagerEvent, _| {
                use crate::emoji_manager::EmojiManagerEvent;
                let Some(live) = &this.live else {
                    return;
                };
                live.send(match event.clone() {
                    EmojiManagerEvent::Add { name, image } => {
                        matty_sync::Command::AddEmoji { name, image }
                    }
                    EmojiManagerEvent::Delete(emoji_id) => {
                        matty_sync::Command::DeleteEmoji { emoji_id }
                    }
                });
            },
        )
        .detach();
        let profile_editor = cx.new(|cx| crate::profile_editor::ProfileEditor::new(window, cx));
        let security = cx.new(|cx| crate::security::SecurityView::new(window, cx));
        cx.subscribe(
            &security,
            |this, _, event: &crate::security::SecurityEvent, _| {
                let Some(live) = &this.live else {
                    return;
                };
                live.send(match event {
                    crate::security::SecurityEvent::ChangePassword { current, new } => {
                        matty_sync::Command::ChangePassword {
                            current: current.clone(),
                            new: new.clone(),
                        }
                    }
                    crate::security::SecurityEvent::SignOut { session_id } => {
                        matty_sync::Command::RevokeSession {
                            session_id: session_id.clone(),
                        }
                    }
                    crate::security::SecurityEvent::Deactivate => {
                        matty_sync::Command::DeactivateAccount
                    }
                    crate::security::SecurityEvent::MfaSecret => matty_sync::Command::MfaSecret,
                    crate::security::SecurityEvent::CreateToken { description } => {
                        matty_sync::Command::CreateAccessToken {
                            description: description.clone(),
                        }
                    }
                    crate::security::SecurityEvent::SetTokenActive { token_id, active } => {
                        matty_sync::Command::SetAccessTokenActive {
                            token_id: token_id.clone(),
                            active: *active,
                        }
                    }
                    crate::security::SecurityEvent::DeleteToken { token_id } => {
                        matty_sync::Command::RevokeAccessToken {
                            token_id: token_id.clone(),
                        }
                    }
                    crate::security::SecurityEvent::Deauthorize { client_id } => {
                        matty_sync::Command::DeauthorizeApp {
                            client_id: client_id.clone(),
                        }
                    }
                    crate::security::SecurityEvent::SetMfa { activate, code } => {
                        matty_sync::Command::SetMfa {
                            activate: *activate,
                            code: code.clone(),
                        }
                    }
                });
            },
        )
        .detach();
        cx.subscribe(
            &profile_editor,
            |this, _, chosen: &crate::profile_editor::PictureChosen, _| {
                if let Some(live) = &this.live {
                    live.send(matty_sync::Command::SetPicture {
                        picture: chosen.0.clone(),
                    });
                }
            },
        )
        .detach();
        cx.subscribe(
            &profile_editor,
            |this, _, saved: &crate::profile_editor::ProfileSaved, _| {
                if let Some(live) = &this.live {
                    live.send(matty_sync::Command::UpdateProfile {
                        patch: saved.0.clone(),
                    });
                }
            },
        )
        .detach();
        let teams_model = cx.new(|cx| {
            // Sync fills the teams once it has them (#89).
            let teams = if crate::preview::enabled() {
                crate::preview::teams()
            } else {
                Vec::new()
            };
            let current = teams.first().map(|team| team.id.clone());
            TeamsModel::new(teams, current, cx)
        });
        cx.subscribe_in(&teams_model, window, Self::on_teams_event)
            .detach();
        sidebar.update(cx, |sidebar, cx| {
            sidebar.set_switcher(teams_model.clone(), cx);
            sidebar.set_account(account.clone(), cx);
        });
        cx.subscribe_in(&browse, window, Self::on_directory_event)
            .detach();
        cx.subscribe_in(&new_message, window, Self::on_directory_event)
            .detach();
        cx.subscribe_in(&create_channel, window, Self::on_directory_event)
            .detach();
        cx.subscribe_in(
            &account,
            window,
            |this, _, event: &AccountEvent, window, cx| match event {
                // The menu already shows the change.
                AccountEvent::SetPresence(presence, dnd_end) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::SetStatus {
                            status: crate::live::status(*presence).into(),
                            dnd_end_time: *dnd_end,
                        });
                    }
                }
                // Custom status text has no sync command yet (#136).
                AccountEvent::SetStatus(status) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::SetCustomStatus {
                            status: status.clone(),
                        });
                    }
                }
                AccountEvent::EditProfile => this.edit_profile(window, cx),
                AccountEvent::Security => this.open_security(window, cx),
                AccountEvent::CustomEmoji => this.manage_emoji(window, cx),
                AccountEvent::UserGroups => this
                    .user_groups
                    .update(cx, |view, cx| view.open(window, cx)),
                AccountEvent::TurnOffAutoReply => this.set_auto_reply(false, cx),
                AccountEvent::SignOut => this.sign_out(window, cx),
            },
        )
        .detach();
        let threads_model = if crate::preview::enabled() {
            crate::preview::threads()
        } else {
            ThreadsModel::default()
        };
        let threads = cx.new(|cx| ThreadsView::new(threads_model, me, window, cx));
        let this = cx.entity().downgrade();
        threads.update(cx, |view, _| {
            view.set_saved_lookup(std::rc::Rc::new(move |post_id, cx| {
                this.upgrade().is_some_and(|this| {
                    this.read(cx)
                        .live
                        .as_ref()
                        .is_some_and(|live| live.is_saved(post_id))
                })
            }))
        });
        let toasts = cx.new(ToastState::new);
        let updater = crate::updater::UpdatePrompt::start(toasts.clone(), window, cx);
        let drafts_model = if crate::preview::enabled() {
            crate::preview::drafts()
        } else {
            DraftsModel::default()
        };
        let drafts = cx.new(|_| DraftsView::new(drafts_model));
        Self::add_scheduled_tab(&drafts, window, cx);
        cx.subscribe_in(
            &drafts,
            window,
            |this, drafts, event: &DraftsEvent, window, cx| {
                // Sync sends or discards the draft; the sidebar count follows.
                let count = drafts.read(cx).model().drafts.len();
                this.sidebar.update(cx, |sidebar, cx| {
                    let mut model = sidebar.model().clone();
                    model.drafts = count;
                    sidebar.set_model(model, cx);
                });
                match event {
                    DraftsEvent::Open(draft) => {
                        this.open_channel(draft.channel_id.clone(), window, cx);
                        if let Some(root) = draft.thread_root.clone() {
                            this.open_thread(root, cx);
                        }
                    }
                    DraftsEvent::Delete(draft) => this.drop_draft(draft, window, cx),
                    DraftsEvent::Send(draft) => this.send_draft(draft, window, cx),
                    DraftsEvent::Schedule { draft, at } => {
                        this.schedule_draft(draft, *at, window, cx)
                    }
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &threads,
            window,
            |this, threads, event: &ThreadsEvent, window, cx| {
                // Sync owns the server side; the sidebar count follows at once.
                let unread = threads.read(cx).model().unread();
                let mentions = threads.read(cx).model().mentions();
                this.sidebar.update(cx, |sidebar, cx| {
                    let mut model = sidebar.model().clone();
                    model.unread_threads = unread;
                    model.thread_mentions = mentions;
                    sidebar.set_model(model, cx);
                });
                match event {
                    ThreadsEvent::OpenInChannel { channel, root } => {
                        return this.open_permalink(channel.clone(), root.clone(), window, cx);
                    }
                    ThreadsEvent::OpenInWindow { channel, root } => {
                        return this.pop_out_thread(root.clone(), Some(channel.clone()), cx);
                    }
                    ThreadsEvent::CopyLink { channel, root } => {
                        let link = this
                            .live
                            .as_ref()
                            .and_then(|live| live.permalink(channel, root));
                        return this.copy_to_clipboard(link, cx);
                    }
                    _ => {}
                }
                let Some(live) = &mut this.live else {
                    return;
                };
                match event {
                    ThreadsEvent::OpenInChannel { .. }
                    | ThreadsEvent::OpenInWindow { .. }
                    | ThreadsEvent::CopyLink { .. } => {}
                    ThreadsEvent::Read(root) => live.read_thread(root),
                    ThreadsEvent::Unread(root) => live.unread_thread(root),
                    ThreadsEvent::Save { root, saved } => live.set_saved(root, *saved),
                    ThreadsEvent::MarkAllRead => live.read_all_threads(),
                    ThreadsEvent::Unfollow(root) => live.follow_thread(root, false),
                    ThreadsEvent::LoadMore => live.load_more_threads(),
                    ThreadsEvent::Open { root, unread } => {
                        // Only while on screen: the view keeps its selection
                        // when the user goes back to a channel.
                        if this.threads_open {
                            live.open_thread(root);
                            if *unread {
                                live.read_thread(root);
                            }
                        }
                    }
                }
            },
        )
        .detach();
        let detail = threads.read(cx).detail().clone();
        cx.subscribe_in(&detail, window, Self::pane_event).detach();
        // No session store yet: the sign-in card shows unless the preview
        // fixtures stand in for a signed-in workspace.
        let login_model = match crate::preview::login() {
            Some(model) => Some(model),
            None if crate::preview::enabled() => None,
            None => Some(LoginModel::default()),
        };
        let login = login_model.map(|model| {
            let view = cx.new(|cx| LoginView::new(model, window, cx));
            cx.subscribe_in(&view, window, Self::on_login_event)
                .detach();
            view
        });
        cx.subscribe_in(
            &channel,
            window,
            |this, _, event: &ChannelEvent, window, cx| match event {
                ChannelEvent::Offline(action) => this.say_offline(action, cx),
                ChannelEvent::OpenThread(post_id) => {
                    this.open_thread(post_id.clone(), cx);
                    this.right_pane.update(cx, |pane, cx| pane.focus_reply(cx));
                }
                ChannelEvent::OpenThreadWindow(root) => this.pop_out_thread(root.clone(), None, cx),
                ChannelEvent::OpenPinned => this.show_pinned(cx),
                ChannelEvent::OpenFiles => this.show_channel_files(cx),
                ChannelEvent::OpenEditHistory(post) => this.show_edit_history(post, cx),
                ChannelEvent::OpenInfo => this.show_channel_info(cx),
                ChannelEvent::SetCustomStatus => this
                    .account
                    .update(cx, |account, cx| account.open_status(window, cx)),
                ChannelEvent::ManageMembers => {
                    this.show_channel_info(cx);
                    if let Some(id) = this.selected_channel.clone() {
                        this.right_pane
                            .update(cx, |pane, cx| pane.manage_members(id, cx));
                    }
                }
                ChannelEvent::SetMuted(muted) => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.set_muted(id, *muted, cx);
                    }
                }
                ChannelEvent::CopyChannelLink => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.copy_channel_link(&id, cx);
                    }
                }
                ChannelEvent::MoveToCategory(category_id) => {
                    if let (Some(id), Some(live)) = (this.selected_channel.clone(), &this.live) {
                        live.send(matty_sync::Command::MoveToCategory {
                            channel_ids: vec![id.to_string()],
                            category_id: category_id.to_string(),
                        });
                    }
                }
                ChannelEvent::NewCategory => {
                    let channel_id = this.selected_channel.clone();
                    this.categories
                        .update(cx, |dialogs, cx| dialogs.create(channel_id, window, cx));
                }
                ChannelEvent::SwapPanes => this.swap_panes(window, cx),
                ChannelEvent::ClosePane => this.close_main_pane(window, cx),
                ChannelEvent::OpenDirect { user_id, .. } => {
                    this.open_direct(user_id.clone(), window, cx)
                }
                ChannelEvent::ViewProfile(profile) => {
                    if let Some(live) = &this.live {
                        live.want_profile_attributes(&profile.user_id);
                    }
                    this.show_listing(RightPaneContent::Profile(profile.clone()), cx)
                }
                ChannelEvent::ProfileShown(user_id) => {
                    if let Some(live) = &this.live {
                        live.want_profile_attributes(user_id);
                    }
                }
                ChannelEvent::AddToChannel(profile) => this.pick_channel_for(profile, window),
                ChannelEvent::Schedule {
                    text,
                    files,
                    at,
                    priority,
                } => {
                    if let Some(channel) = this.selected_channel.clone() {
                        this.schedule_message(
                            channel.to_string(),
                            String::new(),
                            (text, files, *at),
                            priority.clone(),
                            cx,
                        );
                    }
                }
                ChannelEvent::OpenScheduled => this.show_scheduled(cx),
                ChannelEvent::Send {
                    text,
                    files,
                    unfurl,
                    priority,
                    burn,
                } => {
                    if let (Some(live), Some(channel)) = (&mut this.live, &this.selected_channel) {
                        let (file_ids, local_files) = live.take_files(files);
                        live.send(matty_sync::Command::SendPost {
                            pending_post_id: String::new(),
                            channel_id: channel.to_string(),
                            root_id: String::new(),
                            message: text.to_string(),
                            file_ids,
                            local_files,
                            props: crate::embeds::send_props(*unfurl),
                            kind: if *burn {
                                "burn_on_read".into()
                            } else {
                                String::new()
                            },
                            priority: priority.clone().map(Box::new),
                        });
                    }
                }
                ChannelEvent::Acknowledge { post, acknowledged } => {
                    this.acknowledge(post, *acknowledged, cx)
                }
                ChannelEvent::ToggleReaction { post, emoji } => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::ToggleReaction {
                            post_id: post.to_string(),
                            emoji_name: crate::transcript::emoji_name(emoji),
                        });
                    }
                }
                ChannelEvent::Delete(post) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::DeletePost {
                            post_id: post.to_string(),
                        });
                    }
                }
                ChannelEvent::SaveDraft(save) => this.save_draft(save, cx),
                ChannelEvent::PreviewLink(url) => {
                    if let Some(live) = &this.live {
                        if !live.link_previews() {
                            return;
                        }
                        live.send(matty_sync::Command::LoadLinkPreview {
                            url: url.to_string(),
                        });
                    } else if crate::preview::enabled() {
                        let card = crate::preview::link_card(url);
                        this.channel
                            .update(cx, |view, cx| view.set_link_preview(url, card, cx));
                    }
                }
                ChannelEvent::Typing { root } => {
                    if let (Some(live), Some(channel)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::Typing {
                            channel_id: channel.to_string(),
                            parent_id: root.as_ref().map(ToString::to_string).unwrap_or_default(),
                        });
                    }
                }
                ChannelEvent::WantChannels => {
                    if let Some(live) = &this.live
                        && let Some(team) = live.team()
                        && this.others_asked.as_deref() != Some(team)
                    {
                        this.others_asked = Some(team.into());
                        live.send(matty_sync::Command::Browse {
                            team_id: team.to_string(),
                        });
                    }
                }
                ChannelEvent::SuggestPeople(term) => {
                    if let (Some(live), Some(channel)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::SuggestPeople {
                            term: term.to_string(),
                            team_id: live.team().map(str::to_string),
                            channel_id: Some(channel.to_string()),
                        });
                    }
                }
                ChannelEvent::SaveEdit {
                    post,
                    text,
                    file_ids,
                    uploads,
                } => {
                    if let Some(live) = &mut this.live {
                        let file_ids = live.edit_files(file_ids.clone(), uploads);
                        live.send(matty_sync::Command::EditPost {
                            post_id: post.to_string(),
                            message: text.to_string(),
                            file_ids,
                        });
                    }
                }
                ChannelEvent::ToggleFavorite(favorite) => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.set_favorite(id, *favorite, cx);
                    }
                    this.refresh_channel_info(cx);
                }
                ChannelEvent::Rename { name, url } => {
                    let name = name.clone();
                    if let Some(id) = this.selected_channel.clone() {
                        this.patch_channel(
                            &id,
                            matty_api::ChannelPatch {
                                display_name: Some(name.to_string()),
                                name: url.as_ref().map(ToString::to_string),
                                ..Default::default()
                            },
                        );
                        this.rename_row(&id, name, cx);
                    }
                    this.refresh_channel_info(cx);
                }
                ChannelEvent::SetHeader(text) => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.patch_channel(
                            &id,
                            matty_api::ChannelPatch {
                                header: Some(text.to_string()),
                                ..Default::default()
                            },
                        );
                    }
                    this.refresh_channel_info(cx);
                }
                ChannelEvent::SetPurpose(text) => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.patch_channel(
                            &id,
                            matty_api::ChannelPatch {
                                purpose: Some(text.to_string()),
                                ..Default::default()
                            },
                        );
                    }
                    this.refresh_channel_info(cx);
                }
                ChannelEvent::SetBanner(banner) => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.patch_channel(
                            &id,
                            matty_api::ChannelPatch {
                                banner_info: Some(banner.clone()),
                                ..Default::default()
                            },
                        );
                    }
                    this.refresh_channel_info(cx);
                }
                ChannelEvent::SetNotifications {
                    muted,
                    notifications,
                } => {
                    if let (Some(live), Some(id)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::SetChannelNotifications {
                            channel_id: id.to_string(),
                            props: crate::live::notify_props(*muted, notifications),
                        });
                    }
                    this.refresh_channel_info(cx);
                }
                ChannelEvent::ExtendGroup(people) => {
                    this.new_message(window, cx);
                    let people = people.clone();
                    this.new_message
                        .update(cx, |view, cx| view.open_with(people, window, cx));
                }
                ChannelEvent::FindNonMembers => {
                    if let Some(live) = &this.live {
                        live.find_non_members();
                    }
                }
                ChannelEvent::InvitePeople => this.invite_to_current_team(window, cx),
                ChannelEvent::GroupMembers(group_id) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::GroupMembers {
                            group_id: group_id.clone(),
                        });
                    }
                }
                ChannelEvent::AddMembers(people) => {
                    if let (Some(live), Some(id)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::AddMembers {
                            channel_id: id.to_string(),
                            user_ids: people.iter().map(|p| p.user_id.to_string()).collect(),
                        });
                    }
                    this.refresh_channel_info(cx);
                }
                // The page comes back through Live as a prepend and a
                // `ChangeSet::History` (#352).
                ChannelEvent::NearTop => {
                    if let (Some(live), Some(id)) = (&this.live, this.selected_channel.clone()) {
                        live.send(matty_sync::Command::LoadOlder {
                            channel_id: id.to_string(),
                        });
                    }
                }
                ChannelEvent::NearBottom => {
                    if let (Some(live), Some(id)) = (&this.live, this.selected_channel.clone()) {
                        live.send(matty_sync::Command::LoadNewer {
                            channel_id: id.to_string(),
                        });
                    }
                }
                ChannelEvent::JumpMissing(post) => {
                    if let (Some(live), Some(id)) = (&this.live, this.selected_channel.clone()) {
                        live.send(matty_sync::Command::LoadAround {
                            channel_id: id.to_string(),
                            post_id: post.to_string(),
                        });
                    }
                }
                ChannelEvent::JumpLatest => {
                    if let (Some(live), Some(id)) = (&this.live, this.selected_channel.clone()) {
                        live.send(matty_sync::Command::LoadLatest {
                            channel_id: id.to_string(),
                        });
                    }
                }
                ChannelEvent::CopyLink(post) => this.copy_link(post, cx),
                ChannelEvent::OpenLink(url) => this.open_message_link(url.clone(), window, cx),
                ChannelEvent::Bookmark(ask) => {
                    if let Some(live) = &this.live {
                        live.bookmark(ask);
                    }
                }
                ChannelEvent::App(ask) => {
                    if let Some(live) = &this.live {
                        live.run_app(ask);
                    }
                }
                ChannelEvent::OpenInBrowser(post) => this.open_in_browser(post, cx),
                ChannelEvent::MarkUnread(post) => this.mark_unread(post, cx),
                ChannelEvent::Leave => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.leave_channel(id, window, cx);
                    }
                }
                ChannelEvent::Archive => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.archive_channel(id, window, cx);
                    }
                }
                ChannelEvent::Unarchive => {
                    if let (Some(live), Some(id)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::UnarchiveChannel {
                            channel_id: id.to_string(),
                        });
                    }
                }
                ChannelEvent::ConvertToPrivate => {
                    if let (Some(live), Some(id)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::ConvertToPrivate {
                            channel_id: id.to_string(),
                        });
                    }
                }
                ChannelEvent::FindCommonTeams => {
                    if let (Some(live), Some(id)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::CommonTeams {
                            channel_id: id.to_string(),
                        });
                    }
                }
                ChannelEvent::ConvertToPublic => {
                    if let (Some(live), Some(id)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::ConvertToPublic {
                            channel_id: id.to_string(),
                        });
                    }
                }
                ChannelEvent::ConvertGroup { name, team_id } => {
                    if let (Some(live), Some(id)) = (&this.live, &this.selected_channel) {
                        live.send(matty_sync::Command::ConvertGroup {
                            channel_id: id.to_string(),
                            team_id: team_id.to_string(),
                            name: crate::directory::channel_handle(name),
                            display_name: name.to_string(),
                        });
                    }
                }
                ChannelEvent::Close => {
                    if let Some(id) = this.selected_channel.clone() {
                        this.close_direct(id, window, cx);
                    }
                }
                // Sync picks these up in later changes; the view already
                // shows the change.
                ChannelEvent::Upload { id, name, source } => {
                    if let Some(channel) = this.selected_channel.clone() {
                        let job = crate::live::UploadJob::new(
                            channel.to_string(),
                            name.to_string(),
                            source.clone(),
                        );
                        this.start_upload(id.clone(), job, window, cx);
                    }
                }
                ChannelEvent::CancelUpload(id) => {
                    if let Some(live) = &mut this.live {
                        live.cancel_upload(id);
                    }
                }
                ChannelEvent::RetryUpload(id) => {
                    if let Some(job) = this.live.as_ref().and_then(|live| live.upload_job(id)) {
                        this.start_upload(id.clone(), job, window, cx);
                    }
                }
                ChannelEvent::OpenFile(id) => this.download_file(id, cx),
                ChannelEvent::SaveFile(id) => this.save_file(id, cx),
                ChannelEvent::CopyPublicLink(id) => this.copy_public_link(id, cx),
                ChannelEvent::ViewImages(ids) => {
                    let here = this
                        .live
                        .as_ref()
                        .map(|live| live.full_images(ids))
                        .unwrap_or_default();
                    for (id, image) in here {
                        this.channel
                            .update(cx, |view, cx| view.set_full_image(id, image, cx));
                    }
                }
                ChannelEvent::Retry(post) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::Retry {
                            pending_post_id: post.to_string(),
                        });
                    }
                }
                ChannelEvent::Discard(post) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::Discard {
                            pending_post_id: post.to_string(),
                        });
                    }
                }
                ChannelEvent::ToggleSave(post) => {
                    if let Some(live) = this.live.as_mut() {
                        let saved = !live.is_saved(post);
                        live.set_saved(post, saved);
                    }
                }
                ChannelEvent::TogglePin(post) => {
                    // The view has already flipped the post.
                    let pinned = this
                        .channel
                        .read(cx)
                        .model()
                        .and_then(|model| model.posts.iter().find(|shown| shown.id == *post))
                        .map(|shown| shown.pinned);
                    if let Some(live) = &mut this.live
                        && let Some(pinned) = pinned
                    {
                        live.set_pinned(post, pinned);
                    }
                }
                ChannelEvent::ToggleFollow { post, following } => {
                    if let Some(live) = &this.live {
                        live.follow_thread(post, *following);
                    }
                }
                ChannelEvent::Remind { post, at } => this.remind(post, *at, cx),
                ChannelEvent::OpenPermalink { channel, post } => {
                    this.open_permalink(channel.clone(), post.clone(), window, cx);
                }
                ChannelEvent::Slash(request) => this.slash(request, window, cx),
                ChannelEvent::RemoveLinkPreview(post) => {
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::RemoveLinkPreview {
                            post_id: post.to_string(),
                        });
                    }
                }
                ChannelEvent::PostAction(choice) => {
                    if let Some(live) = &mut this.live {
                        let update = live.run_post_action(choice);
                        this.apply_update(update, window, cx);
                    }
                }
                ChannelEvent::DismissEphemeral(post) => {
                    if let Some(live) = &mut this.live {
                        let update = live.dismiss_ephemeral(post);
                        this.apply_update(update, window, cx);
                    }
                }
                ChannelEvent::Forward(post) => this.start_forward(post.clone(), window, cx),
                ChannelEvent::MoveThread(post) => this.start_move_thread(post.clone(), window, cx),
                ChannelEvent::Flag(target) => this.start_flag(target.clone(), window, cx),
                ChannelEvent::Burn(request) => this.burn_request(request, window, cx),
            },
        )
        .detach();
        cx.subscribe_in(&right_pane, window, Self::pane_event)
            .detach();
        let requests = crate::popout::requests(cx);
        cx.subscribe_in(&requests, window, Self::popout_request)
            .detach();
        cx.subscribe_in(
            &sidebar,
            window,
            |this, _, event: &SidebarEvent, window, cx| {
                // Picking a place to go closes the narrow-window drawer.
                if matches!(
                    event,
                    SidebarEvent::Select(_) | SidebarEvent::OpenThreads | SidebarEvent::OpenDrafts
                ) {
                    this.sidebar_drawer_open = false;
                }
                let id = match event {
                    SidebarEvent::Select(id) => id.clone(),
                    SidebarEvent::OpenThreads => return this.show_threads(cx),
                    SidebarEvent::OpenDrafts => return this.show_drafts(cx),
                    SidebarEvent::BrowseChannels => return this.browse_channels(window, cx),
                    SidebarEvent::NewMessage => return this.new_message(window, cx),
                    SidebarEvent::CreateChannel => return this.open_create_channel(window, cx),
                    SidebarEvent::InvitePeople => return this.invite_to_current_team(window, cx),
                    SidebarEvent::Peek(id) => {
                        if crate::preview::enabled() {
                            let posts = crate::preview::channel(id)
                                .map(|model| model.posts)
                                .unwrap_or_default();
                            let id = id.clone();
                            return this
                                .sidebar
                                .update(cx, |sidebar, cx| sidebar.set_peek(id, posts, cx));
                        }
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::Peek {
                                channel_id: id.to_string(),
                            });
                        }
                        return;
                    }
                    SidebarEvent::MarkRead(id) => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::ViewChannel {
                                channel_id: id.to_string(),
                                prev_channel_id: String::new(),
                            });
                        }
                        let id = id.clone();
                        return this
                            .sidebar
                            .update(cx, |sidebar, cx| sidebar.mark_read(&id, cx));
                    }
                    SidebarEvent::MarkUnread(id) => {
                        return this.mark_channel_unread(id.clone(), cx);
                    }
                    SidebarEvent::SetFavorite { id, favorite } => {
                        return this.set_favorite(id.clone(), *favorite, cx);
                    }
                    SidebarEvent::SetMuted { id, muted } => {
                        return this.set_muted(id.clone(), *muted, cx);
                    }
                    SidebarEvent::Leave(id) => return this.leave_channel(id.clone(), window, cx),
                    SidebarEvent::PopOut(id) => return this.pop_out_channel(id.clone(), cx),
                    SidebarEvent::CopyLink(id) => return this.copy_channel_link(id, cx),
                    SidebarEvent::AddMembers(id) => {
                        if this.selected_channel.as_ref() != Some(id) {
                            this.open_channel(id.clone(), window, cx);
                        }
                        let id = id.clone();
                        return this
                            .channel
                            .update(cx, |view, cx| view.add_members_to(id, window, cx));
                    }
                    SidebarEvent::OpenInSplit(id) => {
                        return this.open_in_split(id.clone(), window, cx);
                    }
                    SidebarEvent::Close(id) => return this.close_direct(id.clone(), window, cx),
                    SidebarEvent::NewCategory { channel_id } => {
                        let channel_id = channel_id.clone();
                        return this
                            .categories
                            .update(cx, |dialogs, cx| dialogs.create(channel_id, window, cx));
                    }
                    SidebarEvent::RenameCategory { id, name } => {
                        let (id, name) = (id.clone(), name.clone());
                        return this
                            .categories
                            .update(cx, |dialogs, cx| dialogs.rename(id, &name, window, cx));
                    }
                    SidebarEvent::DeleteCategory { id, name } => {
                        let (id, name) = (id.clone(), name.clone());
                        return this
                            .categories
                            .update(cx, |dialogs, cx| dialogs.delete(id, name, window, cx));
                    }
                    SidebarEvent::MoveCategory { id, up } => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::MoveCategory {
                                category_id: id.to_string(),
                                up: *up,
                            });
                        }
                        return;
                    }
                    SidebarEvent::MuteCategory { id, muted } => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::MuteCategory {
                                category_id: id.to_string(),
                                muted: *muted,
                            });
                        }
                        return;
                    }
                    SidebarEvent::MarkCategoryRead(ids) => {
                        let ids = ids.clone();
                        return this.view_channels(&ids);
                    }
                    SidebarEvent::SortCategory { id, sorting } => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::SortCategory {
                                category_id: id.to_string(),
                                sorting: sorting.server_name().to_owned(),
                            });
                        }
                        return;
                    }
                    SidebarEvent::MoveChannel {
                        category_id,
                        channel_id,
                        up,
                    } => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::MoveChannel {
                                category_id: category_id.to_string(),
                                channel_id: channel_id.to_string(),
                                up: *up,
                            });
                        }
                        return;
                    }
                    SidebarEvent::PlaceCategory { id, index } => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::PlaceCategory {
                                category_id: id.to_string(),
                                index: *index,
                            });
                        }
                        return;
                    }
                    SidebarEvent::PlaceChannel {
                        channel_id,
                        category_id,
                        index,
                    } => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::PlaceChannel {
                                channel_id: channel_id.to_string(),
                                category_id: category_id.to_string(),
                                index: *index,
                            });
                        }
                        return;
                    }
                    SidebarEvent::MoveToCategory {
                        channel_ids,
                        category_id,
                    } => {
                        if let Some(live) = &this.live {
                            live.send(matty_sync::Command::MoveToCategory {
                                channel_ids: channel_ids.iter().map(ToString::to_string).collect(),
                                category_id: category_id.to_string(),
                            });
                        }
                        return;
                    }
                };
                this.open_in_focused_pane(id, window, cx);
            },
        )
        .detach();
        let forward = cx.new(|cx| crate::forward::ForwardView::new(window, cx));
        cx.subscribe(
            &forward,
            |this, _, event: &crate::forward::ForwardEvent, cx| {
                this.forward(&event.post, &event.to, &event.comment, cx)
            },
        )
        .detach();
        let flag = cx.new(|cx| crate::flag::FlagView::new(window, cx));
        cx.subscribe(&flag, |this, _, event: &crate::flag::FlagEvent, cx| {
            this.flag_post(event, cx)
        })
        .detach();
        let preview_props = crate::preview::enabled().then(crate::preview::notify_props);
        let keyword_input =
            |list: matty_notify::KeywordList, window: &mut Window, cx: &mut Context<Self>| {
                let input = cx.new(|cx| {
                    InputState::new(window, cx).placeholder(crate::t!("prefs-keyword-placeholder"))
                });
                cx.subscribe_in(
                    &input,
                    window,
                    move |this, _, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            this.add_keywords(list, window, cx);
                        }
                    },
                )
                .detach();
                input
            };
        let keywords = keyword_input(matty_notify::KeywordList::Mention, window, cx);
        let highlight_keywords = keyword_input(matty_notify::KeywordList::Highlight, window, cx);
        let auto_reply = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::t!("prefs-auto-reply-default"))
        });
        cx.subscribe_in(&auto_reply, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.save_auto_reply(cx);
            }
        })
        .detach();
        let (ui_font, code_font) = font_menus::menus(window, cx);
        let history: Vec<SharedString> = selected_channel.iter().cloned().collect();
        // A click on a notification opens its channel at its post (#139).
        let (clicked_tx, clicked) = async_channel::bounded(8);
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(clicked) = clicked.recv().await {
                let opened = this.update_in(cx, |this, window, cx| {
                    this.open_notification(clicked, window, cx)
                });
                if opened.is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut this = Self {
            settings,
            login,
            sidebar,
            channel,
            switcher,
            right_pane,
            account,
            focus,
            selected_channel,
            sidebar_visible: true,
            settings_host: Default::default(),
            window_handle: window.window_handle(),
            cache_limit_sent: None,
            keywords,
            highlight_keywords,
            auto_reply,
            highlight_keys: crate::preview::enabled(),
            ui_font,
            code_font,
            font_error: None,
            // The preview's fixtures, in screenshots and tests, never reach
            // the desktop's notifications.
            notifier: if crate::preview::enabled() {
                Box::new(matty_notify::backend::Logged)
            } else {
                matty_notify::backend::platform(clicked_tx)
            },
            #[cfg(target_os = "windows")]
            taskbar_badge: taskbar::TaskbarBadge::new(window),
            badge: matty_notify::Badge::Clear,
            notify_props: preview_props,
            zone_checked: false,
            test_notification_sent: false,
            collapsed_threads: crate::preview::enabled().then_some((true, true)),
            account_chose_names: false,
            browse,
            join_team_view,
            team_invite_view,
            inviting_team: None,
            team_settings,
            integrations,
            file_preview,
            about,
            messaging_help,
            team_members,
            user_groups,
            group_editor,
            joining: None,
            leave_team_dialog: DialogHandle::new(false),
            leaving: Default::default(),
            new_message,
            create_channel,
            categories,
            profile_editor,
            security,
            emoji_manager,
            joined: Vec::new(),
            teams_model,
            team_places: Default::default(),
            right_pane_open: false,
            right_pane_expanded: false,
            right_drawer: DrawerHandle::new(false),
            right_drawer_shown: false,
            sidebar_drawer: DrawerHandle::new(false),
            sidebar_drawer_open: false,
            sidebar_peek: false,
            peek_hover: PeekHover::default(),
            peek_hide: None,
            sidebar_drawer_shown: false,
            threads,
            toasts,
            updater,
            threads_open: false,
            drafts,
            drafts_open: false,
            connection: crate::preview::connection(),
            banner_last: crate::preview::connection(),
            announcement: None,
            announcement_closed: None,
            asked_public_link: None,
            queued: crate::preview::queued(),
            history,
            history_at: 0,
            live: None,
            _live_task: None,
            _idle_task: Self::watch_idle(cx),
            watches: Default::default(),
            forget: None,
            _typing_task: None,
            _view_task: None,
            persistent: matty_notify::Persistent::default(),
            _persistent_task: None,
            kept_unread: None,
            triaging: None,
            triage_on_load: None,
            link_asked: None,
            others_asked: None,
            pending_page: None,
            #[cfg(target_family = "wasm")]
            web_path: crate::web_route::initial(),
            #[cfg(not(target_family = "wasm"))]
            web_path: None,
            link_join: DialogHandle::new(false),
            forward,
            flag,
            burn_dialog: DialogHandle::new(false),
            mark_all_dialog: DialogHandle::new(false),
            mark_all_quiet: false,
            burning: Default::default(),
            move_thread_dialog: DialogHandle::new(false),
            terms: None,
            mfa_setup: false,
            moving: Default::default(),
            link_join_offer: None,
            link_jump: None,
            login_server: None,
            sso: None,
            sidebar_shown: false,
            split: split::Split::new(window, cx),
            interactive_dialog: cx.new(|_| crate::interactive_dialog::InteractiveDialogView::new()),
        };
        cx.subscribe_in(
            &this.interactive_dialog,
            window,
            |this, dialog, event, window, cx| {
                if let Some(live) = &this.live {
                    let channel = this.selected_channel.clone().unwrap_or_default();
                    let team = live.team().unwrap_or_default().to_owned();
                    live.send(event.command(channel.to_string(), team));
                } else if let Some(change) = crate::preview::dialog_answer(event) {
                    dialog.update(cx, |dialog, cx| {
                        dialog.apply(change, true, crate::preview::menu_sources, window, cx)
                    });
                }
            },
        )
        .detach();
        cx.observe(&this.sidebar, |this, _, cx| this.update_badge(cx))
            .detach();
        cx.observe(&this.teams_model, |this, _, cx| this.update_badge(cx))
            .detach();
        #[cfg(target_os = "windows")]
        this.update_badge(cx);
        this.restore_split(window, cx);
        // `matty --offline` opens the last account's cache without a session;
        // otherwise a saved session opens it and connects (PLAN §6.6).
        let saved = this
            .settings
            .update(cx, |settings, cx| settings.launch_server(cx));
        if !crate::preview::enabled()
            && saved.is_none()
            && let Some(snapshot) = crate::demo_snapshot()
        {
            this.start_demo(snapshot, window, cx);
        } else if !crate::preview::enabled()
            && let Some(account) = saved
        {
            this.open_server(&account, window, cx);
        }
        this.refresh_servers(cx);
        if let Some(root) = crate::preview::start_thread() {
            this.open_thread(root, cx);
        }
        if let Some(request) = crate::preview::dialog() {
            let sources = crate::preview::menu_sources();
            this.interactive_dialog
                .update(cx, |dialog, cx| dialog.open(request, &sources, window, cx));
        }
        this
    }

    /// Starts sync over `account`'s database and applies what it publishes.
    /// `true` when the server's sync was already running and the window
    /// now shows what it has, with nothing to connect.
    fn start_live(
        &mut self,
        account: &crate::settings::SavedAccount,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Switching servers: the shown one stops first (#206).
        if self.live.is_some() {
            self.leave_server(window, cx);
        }
        let path = crate::live::database_path(account);
        // Signed in again before the last sign out finished: keep the cache
        // if it is this account's, else delete it now.
        if self.forget.as_ref().is_some_and(|(old, _)| *old == path) {
            self.forget = None;
        }
        self.forget_signed_out(cx);
        self.watched_live(account, window, cx)
    }

    /// Opens the web demo's sample workspace from `snapshot`, with no
    /// server: the sign-in card stays away until the banner's "Connect
    /// your server" asks for it.
    fn start_demo(&mut self, snapshot: &[u8], window: &mut Window, cx: &mut Context<Self>) {
        let (sync, demo) = match matty_sync::spawn_demo(snapshot) {
            Ok(Some(started)) => started,
            Ok(None) => {
                tracing::error!("the demo snapshot has no demo account");
                return;
            }
            Err(error) => {
                tracing::error!(%error, "could not open the demo");
                return;
            }
        };
        crate::set_demo(true);
        let account = crate::settings::SavedAccount {
            server: demo.server,
            user_id: demo.user_id,
            username: demo.username,
            display_name: demo.display_name,
            ..crate::settings::SavedAccount::default()
        };
        self.login = None;
        self.connection = ConnectionState::Demo;
        self.run_live(&account, Ok(Live::start_with(sync, &account)), window, cx);
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::ShowCache);
        }
    }

    /// Every [`crate::idle::CHECK_EVERY`], reads how long the computer has
    /// been idle and tells the servers when the user goes away or comes
    /// back.
    fn watch_idle(cx: &mut Context<Self>) -> gpui_kit::Task<()> {
        cx.spawn(async move |this, cx| {
            let mut reported = crate::idle::Reported::default();
            loop {
                cx.background_executor()
                    .timer(crate::idle::CHECK_EVERY)
                    .await;
                let Some(idle) = cx.background_spawn(crate::idle::system_idle()).await else {
                    continue;
                };
                let Some(active) = reported.next(idle, web_time::Instant::now()) else {
                    continue;
                };
                if this
                    .update(cx, |this, cx| this.report_activity(active, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    /// Applies what `started` sync publishes, for `account`.
    fn run_live(
        &mut self,
        account: &crate::settings::SavedAccount,
        started: std::io::Result<(Live, async_channel::Receiver<matty_sync::ChangeSet>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (live, changes) = match started {
            Ok(started) => started,
            Err(error) => {
                tracing::error!(%error, "could not start sync");
                return;
            }
        };
        live.share_pictures(cx);
        cx.set_global(live.remote_images());
        let mut live = live;
        // Nothing is on screen yet, so the update has nothing to show.
        let _ = live.set_names(self.settings.read(cx).get().name_format);
        let _ = live.set_ask_remote_images(
            self.settings.read(cx).get().load_remote_images == RemoteImages::Ask,
        );
        self.live = Some(live);
        // Another server's terms, if any, are its own to ask.
        self.terms = None;
        self.mfa_setup = false;
        crate::gifs::reset(cx);
        self.zone_checked = false;
        self.cache_limit_sent = None;
        self.send_cache_limit(cx);
        self.account.update(cx, |view, cx| {
            view.set_account(
                Account {
                    user_id: account.user_id.clone().into(),
                    display_name: account.display_name.clone().into(),
                    username: account.username.clone().into(),
                    presence: if crate::offline() {
                        crate::sidebar::Presence::Offline
                    } else {
                        crate::sidebar::Presence::Online
                    },
                    status: None,
                    dnd_end: None,
                },
                cx,
            )
        });
        self._live_task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(change) = changes.recv().await {
                let applied =
                    this.update_in(cx, |this, window, cx| this.apply(&change, window, cx));
                if applied.is_err() {
                    break;
                }
            }
        }));
    }

    /// Clears typing notices once they run out, checking again while
    /// anyone is left.
    /// Reads a tray file off the UI thread and hands its bytes to sync,
    /// which reports progress back through [`Live`].
    fn start_upload(
        &mut self,
        id: SharedString,
        job: crate::live::UploadJob,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = &mut self.live else {
            return;
        };
        live.track_upload(&id, job.clone());
        if live.is_offline() {
            // Offline: the file waits here and goes with its post through
            // the outbox, or uploads when the connection is back (#194).
            match crate::attachments::keep_for_outbox(&id, &job.name, &job.source) {
                Ok(path) => {
                    live.queue_upload(&id, path);
                    self.set_upload_queued(&id, window, cx);
                }
                Err(error) => {
                    tracing::warn!(%error, "could not keep a file to upload later");
                    let failed = crate::attachments::AttachmentStatus::Failed;
                    self.set_upload_status(&id, failed, window, cx);
                }
            }
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let bytes = cx.background_spawn(async move { job.source.read() }).await;
            this.update_in(cx, |this, window, cx| {
                // Removed from the tray while it was being read.
                let Some(live) = this
                    .live
                    .as_ref()
                    .filter(|live| live.upload_job(&id).is_some())
                else {
                    return;
                };
                match bytes {
                    Ok(bytes) => live.send(matty_sync::Command::Upload {
                        upload_id: id.to_string(),
                        channel_id: job.channel_id,
                        file_name: job.name,
                        bytes,
                    }),
                    Err(error) => {
                        tracing::warn!(%error, "could not read a file to upload");
                        let failed = crate::attachments::AttachmentStatus::Failed;
                        this.set_upload_status(&id, failed, window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Hands a file's progress to the tray it came from: the channel's
    /// or the thread reply's, by id.
    fn set_upload_status(
        &mut self,
        id: &str,
        status: crate::attachments::AttachmentStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if id.starts_with(crate::right_pane::UPLOAD_PREFIX) {
            self.right_pane.update(cx, |view, cx| {
                view.set_upload_status(id, status, window, cx)
            });
        } else {
            self.channel.update(cx, |view, cx| {
                view.set_upload_status(id, status, window, cx)
            });
        }
    }

    /// Tells the tray a file waits for the connection (#194).
    fn set_upload_queued(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if id.starts_with(crate::right_pane::UPLOAD_PREFIX) {
            self.right_pane
                .update(cx, |view, cx| view.set_upload_queued(id, window, cx));
        } else {
            self.channel
                .update(cx, |view, cx| view.set_upload_queued(id, window, cx));
        }
    }

    /// Saves a post's file to the download folder; it opens once saved
    /// (see [`open_download`]). A file already saved this run opens again
    /// from where it went, and one on its way is left to arrive (#151).
    /// Downloads `file_id` without opening it, or shows it in its folder
    /// when it is saved already.
    fn save_file(&mut self, file_id: &SharedString, cx: &mut Context<Self>) {
        use crate::attachments::{Downloads, FileDownload, QuietDownloads};
        match Downloads::get(cx, file_id) {
            Some(FileDownload::Downloading { .. }) => {}
            Some(FileDownload::Saved(path)) if path.exists() => {
                let path = path.clone();
                cx.reveal_path(&path);
            }
            _ => {
                QuietDownloads::mark(cx, file_id.clone());
                self.download_file(file_id, cx);
            }
        }
    }

    fn download_file(&mut self, file_id: &SharedString, cx: &mut Context<Self>) {
        use crate::attachments::{Downloads, FileDownload};
        match Downloads::get(cx, file_id) {
            Some(FileDownload::Downloading { .. }) => return,
            Some(FileDownload::Saved(path)) if path.exists() => {
                let path = path.clone();
                self.open_saved(path, cx);
                return;
            }
            _ => {}
        }
        let Some(live) = &self.live else {
            if let Some(name) = crate::preview::file_name(file_id) {
                // Preview has no server: show the card and toast a finished
                // download would.
                crate::attachments::RecentDownloads::started(
                    cx,
                    file_id.clone(),
                    name.clone().into(),
                );
                let path = download_folder(None).join(name);
                self.set_download(file_id.clone(), FileDownload::Saved(path.clone()), cx);
                self.push_download_toast(&path, cx);
            }
            return;
        };
        let Some(name) = live.file_name(file_id) else {
            tracing::warn!(%file_id, "no such file on screen");
            return;
        };
        let folder = download_folder(self.settings.read(cx).get().download_folder.clone());
        crate::attachments::RecentDownloads::started(cx, file_id.clone(), name.clone().into());
        live.send(matty_sync::Command::Download {
            file_id: file_id.to_string(),
            folder,
            name,
        });
        let starting = FileDownload::Downloading {
            received: 0,
            total: None,
        };
        self.set_download(file_id.clone(), starting, cx);
    }

    /// Records where a download is and redraws the cards that show it.
    fn set_download(
        &mut self,
        file_id: SharedString,
        state: crate::attachments::FileDownload,
        cx: &mut Context<Self>,
    ) {
        crate::attachments::Downloads::set(cx, file_id, state);
        self.channel.update(cx, |_, cx| cx.notify());
        self.right_pane.update(cx, |_, cx| cx.notify());
    }

    /// Opens a downloaded file: text and code in Matty's preview (#1002),
    /// anything else with the system.
    fn open_saved(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let text = crate::file_preview::language(&path).and_then(|language| {
            let small = std::fs::metadata(&path)
                .is_ok_and(|meta| meta.len() <= crate::file_preview::MAX_BYTES);
            small
                .then(|| std::fs::read(&path).ok())
                .flatten()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .map(|text| (language, text))
        });
        match text {
            Some((language, text)) => self.file_preview.update(cx, |preview, cx| {
                preview.show(path, &text, language, cx);
            }),
            None => open_download(&path, cx),
        }
        cx.notify();
    }

    /// Takes sync's report on a download: progress on the card, then the
    /// saved file opened with a toast, or a failure with Retry.
    fn on_download(
        &mut self,
        file_id: SharedString,
        state: matty_sync::DownloadState,
        cx: &mut Context<Self>,
    ) {
        use crate::attachments::FileDownload;
        match state {
            matty_sync::DownloadState::Progress { received, total } => {
                self.set_download(file_id, FileDownload::Downloading { received, total }, cx);
            }
            matty_sync::DownloadState::Done(path) => {
                let quiet = crate::attachments::QuietDownloads::take(cx, &file_id);
                self.set_download(file_id, FileDownload::Saved(path.clone()), cx);
                self.push_download_toast(&path, cx);
                if !quiet {
                    self.open_saved(path, cx);
                }
            }
            matty_sync::DownloadState::Failed(error) => {
                tracing::warn!(%error, %file_id, "download failed");
                self.set_download(file_id.clone(), FileDownload::Failed, cx);
                let view = cx.entity().downgrade();
                self.push_error_with(
                    format!("Couldn't download the file: {error}"),
                    Some(Box::new(move |_, cx| {
                        view.update(cx, |this, cx| this.download_file(&file_id, cx))
                            .ok();
                    })),
                    cx,
                );
            }
        }
    }

    /// Tells the user a file was saved: the file name as the title, the
    /// folder below it, and "Show in folder" to reveal it.
    pub fn push_download_toast(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "File".to_string());
        let folder = path
            .parent()
            .map(|folder| {
                let shown = dirs::home_dir()
                    .and_then(|home| folder.strip_prefix(home).ok())
                    .map(|rest| format!("~/{}", rest.display()))
                    .unwrap_or_else(|| folder.display().to_string());
                format!("Saved to {shown}")
            })
            .unwrap_or_else(|| "Saved".to_string());
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(
                format!("download.{}", path.display()),
                Notice::new(name)
                    .description(folder)
                    .action("Show in folder", {
                        let path = path.to_path_buf();
                        move |_, cx| cx.reveal_path(&path)
                    })
                    .timeout(std::time::Duration::from_secs(6)),
                cx,
            );
        });
    }

    /// Forwards a post from the open channel as a new post holding its
    /// permalink, which the server and the webapp show as the quoted post.
    fn forward(&mut self, post_id: &str, to: &SharedString, comment: &str, cx: &mut Context<Self>) {
        let link = self
            .permalink(post_id)
            .map(|link| crate::forward::message(comment, &link));
        let (Some(live), Some(link)) = (&self.live, link) else {
            self.push_error(
                "Couldn't forward the message. Try again once you're connected.",
                cx,
            );
            return;
        };
        live.send(matty_sync::Command::SendPost {
            pending_post_id: String::new(),
            channel_id: to.to_string(),
            root_id: String::new(),
            message: link,
            file_ids: Vec::new(),
            local_files: Vec::new(),
            props: crate::embeds::send_props(true),
            kind: String::new(),
            priority: None,
        });
        let name = self.channel_name(to, cx);
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(
                "forward",
                Notice::new(format!("Forwarded to {name}"))
                    .timeout(std::time::Duration::from_secs(4)),
                cx,
            );
        });
    }

    /// The sidebar's name for `channel`, or "the channel".
    fn channel_name(&self, channel: &SharedString, cx: &gpui_kit::App) -> SharedString {
        self.sidebar
            .read(cx)
            .model()
            .categories
            .iter()
            .flat_map(|category| category.rows.iter())
            .find(|row| row.id == *channel)
            .map_or_else(|| "the channel".into(), |row| row.name.clone())
    }

    /// Forwards `post`: the switcher picks where, except for a message
    /// from a private channel or conversation, which the official client
    /// only lets go back into the same one, since nobody else could open
    /// the quoted card.
    fn start_forward(&mut self, post: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let channel = self
            .live
            .as_ref()
            .and_then(|live| live.post_channel(&post))
            .map(SharedString::from);
        let row = channel.as_ref().and_then(|channel| {
            self.sidebar
                .read(cx)
                .model()
                .categories
                .iter()
                .flat_map(|category| category.rows.iter())
                .find(|row| row.id == *channel)
                .cloned()
        });
        if let (Some(channel), Some(row)) = (channel, row) {
            let note = match row.kind {
                crate::sidebar::ChannelKind::Public => None,
                crate::sidebar::ChannelKind::Private => Some(crate::t!(
                    "forward-private-channel",
                    name = row.name.to_string()
                )),
                crate::sidebar::ChannelKind::Direct { .. }
                | crate::sidebar::ChannelKind::Group { .. } => {
                    Some(crate::t!("forward-private-conversation"))
                }
            };
            if note.is_some() {
                self.ask_forward(post, channel, note, window, cx);
                return;
            }
        }
        // After the menu has closed and handed focus back, so the
        // switcher's field keeps it.
        let switcher = self.switcher.clone();
        window.on_next_frame(move |window, cx| {
            switcher.update(cx, |switcher, cx| switcher.open_forward(post, window, cx));
        });
    }

    /// Asks for an optional comment before forwarding `post` to `to`.
    fn ask_forward(
        &mut self,
        post: SharedString,
        to: SharedString,
        note: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self.channel_name(&to, cx);
        let forward = self.forward.clone();
        // After the switcher has closed and handed focus back.
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            forward
                .update_in(cx, |view, window, cx| {
                    view.open(post, to, name, note, window, cx)
                })
                .ok();
        })
        .detach();
    }

    fn forward_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = self.forward.read(cx).handle().clone();
        let popup =
            dialog_popup("forward.popup", "Forward message", cx).child(self.forward.clone());
        dialog("forward", &handle, popup, window, cx)
    }

    /// Asks for a reason and a comment before reporting `target`.
    fn start_flag(
        &mut self,
        target: crate::flag::FlagTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(config) = self.live.as_ref().and_then(|live| live.flag_config()) else {
            self.push_error(crate::t!("flag-unavailable").to_string(), cx);
            return;
        };
        // After the menu has closed and handed focus back.
        let flag = self.flag.clone();
        window.on_next_frame(move |window, cx| {
            flag.update(cx, |flag, cx| flag.open(target, config, window, cx));
        });
    }

    fn flag_post(&mut self, event: &crate::flag::FlagEvent, cx: &mut Context<Self>) {
        let Some(live) = &self.live else {
            self.push_error(crate::t!("flag-offline").to_string(), cx);
            return;
        };
        live.send(matty_sync::Command::FlagPost {
            post_id: event.post.to_string(),
            reason: event.reason.clone(),
            comment: event.comment.clone(),
        });
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(
                "flag",
                Notice::new(crate::t!("flag-sent")).timeout(std::time::Duration::from_secs(4)),
                cx,
            );
        });
    }

    fn flag_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = self.flag.read(cx).handle().clone();
        let popup =
            dialog_popup("flag.popup", crate::t!("flag-title"), cx).child(self.flag.clone());
        dialog("flag", &handle, popup, window, cx)
    }

    /// Moves `post`'s thread: the switcher picks where, among the shown
    /// team's channels and conversations other than its own.
    fn start_move_thread(
        &mut self,
        post: SharedString,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        let Some(from) = self
            .live
            .as_ref()
            .and_then(|live| live.post_channel(&post))
            .map(SharedString::from)
        else {
            return;
        };
        // After the menu has closed and handed focus back, so the
        // switcher's field keeps it.
        let switcher = self.switcher.clone();
        window.on_next_frame(move |window, cx| {
            switcher.update(cx, |switcher, cx| {
                switcher.open_move_thread(post, from, window, cx)
            });
        });
    }

    /// Asks "Move thread to …?" once the switcher picked `to`.
    fn ask_move_thread(
        &mut self,
        post: SharedString,
        to: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kind = |id: &str| {
            self.sidebar
                .read(cx)
                .model()
                .categories
                .iter()
                .flat_map(|category| category.rows.iter())
                .find(|row| row.id.as_ref() == id)
                .map(|row| row.kind.clone())
        };
        let from = self.live.as_ref().and_then(|live| live.post_channel(&post));
        let private = |kind: Option<crate::sidebar::ChannelKind>| {
            !matches!(kind, Some(crate::sidebar::ChannelKind::Public))
        };
        let access_changes = private(kind(&to)) || from.is_none_or(|from| private(kind(&from)));
        *self.moving.borrow_mut() = Some(MoveThread {
            name: self.channel_name(&to, cx),
            post,
            to,
            access_changes,
        });
        // After the switcher has closed and handed focus back.
        let handle = self.move_thread_dialog.clone();
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            cx.update(|window, cx| handle.open(window, cx)).ok();
        })
        .detach();
    }

    fn move_thread(&mut self, moving: MoveThread, cx: &mut Context<Self>) {
        let Some(live) = &self.live else {
            self.push_error(crate::t!("move-thread-offline").to_string(), cx);
            return;
        };
        live.send(matty_sync::Command::MoveThread {
            post_id: moving.post.to_string(),
            channel_id: moving.to.to_string(),
        });
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(
                "move-thread",
                Notice::new(crate::t!(
                    "move-thread-moved",
                    name = moving.name.to_string()
                ))
                .timeout(std::time::Duration::from_secs(4)),
                cx,
            );
        });
    }

    /// Reveals a burn-on-read post, asks before burning one now, or drops
    /// one whose time ran out.
    fn burn_request(
        &mut self,
        request: &crate::burn::BurnRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::burn::BurnRequest;
        match request {
            BurnRequest::Reveal(post) => match &self.live {
                Some(live) => live.send(matty_sync::Command::RevealPost {
                    post_id: post.to_string(),
                }),
                None => self.push_error(crate::t!("burn-reveal-offline").to_string(), cx),
            },
            BurnRequest::Now { post, mine } => {
                *self.burning.borrow_mut() = Some((post.clone(), *mine));
                let handle = self.burn_dialog.clone();
                window.on_next_frame(move |window, cx| handle.open(window, cx));
                cx.notify();
            }
            BurnRequest::Expired(post) => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::ForgetPost {
                        post_id: post.to_string(),
                    });
                }
            }
        }
    }

    fn burn_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mine = self
            .burning
            .borrow()
            .as_ref()
            .is_some_and(|(_, mine)| *mine);
        let burning = self.burning.clone();
        let main = cx.entity().downgrade();
        crate::ui::alert_dialog::alert_dialog(
            "burn.dialog",
            &self.burn_dialog,
            settings_pages::confirm_popup(
                "burn",
                crate::t!("burn-confirm-title"),
                if mine {
                    crate::t!("burn-confirm-sender")
                } else {
                    crate::t!("burn-confirm-receiver")
                },
                crate::t!("burn-confirm"),
                cx,
            ),
            window,
            cx,
        )
        .on_ok(move |_, _, cx| {
            if let Some((post, _)) = burning.borrow_mut().take() {
                main.update(cx, |this, cx| match &this.live {
                    Some(live) => live.send(matty_sync::Command::BurnPost {
                        post_id: post.to_string(),
                    }),
                    None => this.say_offline("delete the message", cx),
                })
                .ok();
            }
            true
        })
    }

    fn move_thread_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, access_changes) = self
            .moving
            .borrow()
            .as_ref()
            .map(|moving| (moving.name.to_string(), moving.access_changes))
            .unwrap_or_default();
        let mut detail = crate::t!("move-thread-detail").to_string();
        if access_changes {
            detail = format!("{detail} {}", crate::t!("move-thread-access"));
        }
        let moving = self.moving.clone();
        let main = cx.entity().downgrade();
        crate::ui::alert_dialog::alert_dialog(
            "move-thread.dialog",
            &self.move_thread_dialog,
            settings_pages::confirm_popup(
                "move-thread",
                crate::t!("move-thread-title", name = name),
                detail.into(),
                crate::t!("move-thread-confirm"),
                cx,
            ),
            window,
            cx,
        )
        .on_ok(move |_, _, cx| {
            if let Some(moving) = moving.borrow_mut().take() {
                main.update(cx, |this, cx| this.move_thread(moving, cx))
                    .ok();
            }
            true
        })
    }

    /// Marks the channel unread from `post` on, here and on the server.
    fn mark_unread(&mut self, post: &str, cx: &mut Context<Self>) {
        if self.refused_offline("mark unread", cx) {
            return;
        }
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::MarkUnread {
                post_id: post.to_string(),
            });
        }
        // A reply in the thread pane may be from another channel than the
        // open one.
        let channel = self
            .live
            .as_ref()
            .and_then(|live| live.post_channel(post))
            .map(SharedString::from)
            .or_else(|| self.selected_channel.clone());
        if let Some(id) = channel {
            self.show_unread(id, cx);
        }
    }

    /// Marks a channel unread from its newest message, here and on the
    /// server.
    fn mark_channel_unread(&mut self, id: SharedString, cx: &mut Context<Self>) {
        if self.refused_offline("mark unread", cx) {
            return;
        }
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::MarkChannelUnread {
                channel_id: id.to_string(),
            });
        }
        self.show_unread(id, cx);
    }

    fn show_unread(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.mark_unread(&id, cx));
        // The open channel stays unread until the user leaves and comes
        // back.
        if self.selected_channel.as_ref() == Some(&id) {
            self.kept_unread = Some(id);
        }
    }

    /// Asks the server to remind the user of a post, and says when.
    fn remind(&mut self, post_id: &str, at: crate::channel::RemindAt, cx: &mut Context<Self>) {
        if self.refused_offline("set reminder", cx) {
            return;
        }
        let Some(live) = &self.live else {
            if !crate::preview::enabled() {
                self.push_error(
                    "Couldn't set the reminder. Try again once you're connected.",
                    cx,
                );
                return;
            }
            return self.reminder_set(at, cx);
        };
        live.remind(post_id, at);
        self.reminder_set(at, cx);
    }

    fn reminder_set(&mut self, at: crate::channel::RemindAt, cx: &mut Context<Self>) {
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(
                "reminder",
                Notice::new(crate::popout::reminder_notice(at, cx))
                    .timeout(std::time::Duration::from_secs(4)),
                cx,
            );
        });
    }

    /// A post's permalink in the open channel, or the preview's stand-in.
    fn permalink(&self, post_id: &str) -> Option<String> {
        let link = self.live.as_ref().and_then(|live| {
            let channel = live
                .post_channel(post_id)
                .or_else(|| self.selected_channel.as_ref().map(|id| id.to_string()))?;
            live.permalink(&channel, post_id)
        });
        link.or_else(|| {
            crate::preview::enabled().then(|| format!("{PREVIEW_SERVER}/matty/pl/{post_id}"))
        })
    }

    /// Opens a post Matty cannot draw in the web app (#104).
    fn open_in_browser(&mut self, post_id: &str, cx: &mut Context<Self>) {
        match self.permalink(post_id) {
            Some(link) => cx.open_url(&link),
            None => self.push_error_with(
                "Couldn't open the message. Try again once you're connected.",
                None,
                cx,
            ),
        }
    }

    /// Puts a post's permalink on the clipboard and says so (#133).
    fn copy_link(&mut self, post_id: &str, cx: &mut Context<Self>) {
        let link = self.permalink(post_id);
        self.copy_to_clipboard(link, cx);
    }

    /// Puts a channel's link on the clipboard and says so (#754).
    fn copy_channel_link(&mut self, channel_id: &str, cx: &mut Context<Self>) {
        let link = self
            .live
            .as_ref()
            .and_then(|live| live.channel_link(channel_id))
            .or_else(|| {
                crate::preview::enabled()
                    .then(|| format!("{PREVIEW_SERVER}/matty/channels/{channel_id}"))
            });
        self.copy_to_clipboard(link, cx);
    }

    /// Asks the server for a file's public link; it's copied when it comes.
    fn copy_public_link(&mut self, file_id: &SharedString, cx: &mut Context<Self>) {
        if self.refused_offline("get a public link", cx) {
            return;
        }
        if let Some(live) = &self.live {
            self.asked_public_link = Some(file_id.clone());
            live.send(matty_sync::Command::FileLink {
                file_id: file_id.to_string(),
            });
        }
    }

    /// Copies `link` and says "Link copied", or says it couldn't.
    fn copy_to_clipboard(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        let Some(link) = link else {
            self.push_error_with(
                "Couldn't copy the link. Try again once you're connected.",
                None,
                cx,
            );
            return;
        };
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(link));
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(
                "copy-link",
                Notice::new(crate::t!("notice-link-copied"))
                    .timeout(std::time::Duration::from_secs(4)),
                cx,
            );
        });
    }

    /// Offline (the banner says so), refuses an action that needs the
    /// server and says so; `true` when refused (#163).
    fn refused_offline(&mut self, action: &str, cx: &mut Context<Self>) -> bool {
        let offline = self.connection == ConnectionState::Offline;
        if offline {
            self.say_offline(action, cx);
        }
        offline
    }

    /// "You're offline" and what did not happen, for an action that needs
    /// the server; quiet for one the user did not ask for (#163).
    fn say_offline(&mut self, action: &str, cx: &mut Context<Self>) {
        let Some((title, text)) = crate::offline::notice(action) else {
            return;
        };
        let notice = Notice::new(title)
            .description(text)
            .timeout(std::time::Duration::from_secs(8))
            .cancel("Dismiss");
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(format!("offline.{action}"), notice, cx);
        });
    }

    /// Tells the user something failed, in one sentence, for eight seconds,
    /// with a Dismiss button.
    pub fn push_error(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.push_error_with(text, None, cx);
    }

    /// `push_error` with a Retry button when there is something to retry.
    fn push_error_with(
        &mut self,
        text: impl Into<SharedString>,
        retry: Option<Retry>,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        let notice = Notice::new(text.clone()).timeout(std::time::Duration::from_secs(8));
        let notice = match retry {
            Some(retry) => notice.action("Retry", retry),
            None => notice.cancel("Dismiss"),
        };
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(format!("error.{text}"), notice, cx);
        });
    }

    fn expire_typing_later(&mut self, cx: &mut Context<Self>) {
        self._typing_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(crate::live::TYPING_FOR / 2)
                    .await;
                let left = this.update(cx, |this, cx| {
                    let live = this.live.as_mut()?;
                    let (names, thread) = live.expire_typing(web_time::Instant::now());
                    let left = live.is_typing();
                    if let Some(names) = names {
                        this.channel
                            .update(cx, |view, cx| view.set_typing(names, cx));
                    }
                    if let Some(names) = thread {
                        this.right_pane
                            .update(cx, |pane, cx| pane.set_typing(names, cx));
                    }
                    Some(left)
                });
                if !matches!(left, Ok(Some(true))) {
                    break;
                }
            }
        }));
    }

    fn apply(
        &mut self,
        change: &matty_sync::ChangeSet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if let Some(change) = crate::interactive_dialog::DialogChange::from_change(change) {
            // A dialog opens where the user is; a pop-out shows its own.
            let here = !crate::popout::active(cx);
            let sources = || live.menu_sources();
            self.interactive_dialog.update(cx, |dialog, cx| {
                dialog.apply(change, here, sources, window, cx)
            });
        }
        let update = live.apply(change);
        self.apply_update(update, window, cx);
        self.slash_change(change, window, cx);
    }

    /// Shows what sync's latest change means for the window.
    fn apply_update(
        &mut self,
        mut update: crate::live::Update,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((teams, current)) = update.teams.take() {
            self.show_rail_teams(teams, current, window, cx);
        }
        if let Some(name) = update.team_name {
            self.browse
                .update(cx, |browse, cx| browse.set_team_name(name.clone(), cx));
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.set_team_name(name, cx));
        }
        if let Some(teams) = update.joinable.take() {
            self.join_team_view
                .update(cx, |view, cx| view.set_teams(teams, cx));
        }
        if let Some((team_id, invite_link, people)) = update.team_invitees.take()
            && self.inviting_team.as_ref() == Some(&team_id)
        {
            self.team_invite_view.update(cx, |view, cx| {
                view.set_profiles(people, cx);
                view.set_invite_link(invite_link, cx);
            });
        }
        if let Some((team_id, people)) = update.team_people.take() {
            self.team_members
                .update(cx, |view, cx| view.set_people(&team_id, people, cx));
        }
        if let Some((groups, mine)) = update.groups.take() {
            crate::user_groups::UserGroups::set(&groups, mine, cx);
            self.account.update(cx, |view, cx| view.refresh_items(cx));
        }
        if let Some((group_id, people, total)) = update.group_members.take() {
            let me = self
                .live
                .as_ref()
                .and_then(|live| live.me_user())
                .map(|user| user.id.clone())
                .unwrap_or_default();
            let people: Vec<crate::team_members::TeamPerson> = people
                .into_iter()
                .map(|profile| crate::team_members::TeamPerson {
                    me: profile.user_id.as_ref() == me,
                    profile,
                    admin: false,
                })
                .collect();
            let user_ids: Vec<SharedString> = people
                .iter()
                .map(|person| person.profile.user_id.clone())
                .collect();
            self.channel.update(cx, |view, cx| {
                view.set_group_members(&group_id, &user_ids, window, cx)
            });
            self.team_members.update(cx, |view, cx| {
                view.set_group_total(&group_id, total, cx);
                view.set_people(&group_id, people, cx);
            });
        }
        if let Some(team) = update.team_settings.take() {
            self.team_settings
                .update(cx, |view, cx| view.set_team(team, window, cx));
        }
        if let Some((query, offset, page)) = update.gifs.take() {
            crate::gifs::answered(&query, offset, page.as_deref(), cx);
        }
        if let Some(url) = update.remote_image.take() {
            crate::gifs::image_landed(&url, cx);
        }
        if let Some(terms) = update.terms.take() {
            self.set_terms(terms, cx);
        }
        if let Some(sessions) = update.sessions.take() {
            self.security
                .update(cx, |view, cx| view.set_sessions(sessions, cx));
        }
        if let Some(apps) = update.authorized_apps.take() {
            self.security.update(cx, |view, cx| view.set_apps(apps, cx));
        }
        if let Some((id, channel, remover)) = update.removed_from.take() {
            // As in the web app, the channel you were in closes.
            if self.selected_channel.as_ref() == Some(&id) {
                self.drop_channel(id, window, cx);
            }
            self.toasts.update(cx, |toasts, cx| {
                toasts.push(
                    "removed-from-channel",
                    Notice::new(crate::t!("removed-title", channel = channel.to_string()))
                        .description(crate::t!(
                            "removed-detail",
                            remover = remover.to_string(),
                            channel = channel.to_string()
                        ))
                        .timeout(std::time::Duration::from_secs(8)),
                    cx,
                );
            });
        }
        if let Some(result) = update.password_changed.take() {
            self.security
                .update(cx, |view, cx| view.password_changed(result, window, cx));
        }
        if let Some(result) = update.deactivated.take() {
            let gone = result.is_ok();
            self.security
                .update(cx, |view, cx| view.deactivated(result, window, cx));
            // The server ended every session; this one goes the way of a
            // sign out, forgetting the server and its cache.
            if gone {
                self.sign_out(window, cx);
            }
        }
        if let Some(secret) = update.mfa_secret.take() {
            self.security
                .update(cx, |view, cx| view.set_mfa_secret(secret, window, cx));
        }
        if update.mfa_required {
            self.mfa_setup = true;
            cx.notify();
        }
        if let Some(result) = update.mfa.take() {
            // Turned on: the account loads now, so the setup page goes.
            if self.mfa_setup && result == Ok(true) {
                self.mfa_setup = false;
                cx.notify();
            }
            self.security
                .update(cx, |view, cx| view.mfa_changed(result, window, cx));
        }
        if let Some(result) = update.integrations.take() {
            self.integrations
                .update(cx, |view, cx| view.set(result, cx));
        }
        for report in std::mem::take(&mut update.invites) {
            self.invite_notice(report, cx);
        }
        if let Some(result) = update.access_tokens.take() {
            self.security
                .update(cx, |view, cx| view.set_tokens(result, window, cx));
        }
        if let Some(team) = update.team_joined.take() {
            self.joining = Some(team);
            self.arrive_in_joined_team(window, cx);
        }
        if let Some(channels) = update.directory {
            // `~` offers the public channels the user isn't in after their
            // own.
            let others: std::sync::Arc<[_]> = channels
                .iter()
                .filter(|channel| !channel.joined && !channel.archived && !channel.private)
                .map(|channel| {
                    crate::sidebar::ChannelRow::new(
                        channel.id.clone(),
                        channel.name.clone(),
                        crate::sidebar::ChannelKind::Public,
                    )
                    .handle(channel.handle.clone())
                })
                .collect();
            cx.set_global(crate::channel::OtherChannels(others));
            self.browse
                .update(cx, |browse, cx| browse.set_channels(channels, cx));
        }
        if let Some((term, people)) = update.suggested {
            self.channel.update(cx, |channel, cx| {
                channel.set_suggested(term.clone(), people.clone(), cx)
            });
            // The Threads view's thread has a reply composer of its own.
            let detail = self.threads.read(cx).detail().clone();
            detail.update(cx, |pane, cx| {
                pane.set_suggested(term.clone(), people.clone(), cx)
            });
            self.new_message
                .update(cx, |view, cx| view.add_found(people.clone(), cx));
            self.right_pane
                .update(cx, |pane, cx| pane.set_suggested(term, people, cx));
        }
        if let Some(teams) = update.convert_teams {
            let current = self
                .live
                .as_ref()
                .and_then(|live| live.team().map(str::to_owned));
            self.channel.update(cx, |view, cx| {
                view.set_convert_teams(teams, current.as_deref(), cx)
            });
        }
        if let Some(people) = update.addable {
            self.channel
                .update(cx, |view, cx| view.set_addable(people, cx));
        }
        if let Some(people) = update.people {
            self.group_editor
                .update(cx, |view, cx| view.set_people(people.clone(), cx));
            self.new_message
                .update(cx, |view, cx| view.set_profiles(people, cx));
        }
        // Only while the pane still shows that kind of listing.
        if let Some(files) = update.channel_files
            && self.right_pane_open
            && let Some(RightPaneContent::ChannelFiles { channel_name, .. }) =
                self.right_pane.read(cx).content()
        {
            let content = RightPaneContent::ChannelFiles {
                channel_name: channel_name.clone(),
                files: Some(files),
            };
            self.right_pane
                .update(cx, |pane, cx| pane.set_content(Some(content), cx));
        }
        if let Some((id, posts)) = update.peeked {
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.set_peek(id, posts, cx));
        }
        if let Some(listing) = update.listing
            && self.right_pane_open
            && self.right_pane.read(cx).content().is_some_and(|shown| {
                std::mem::discriminant(shown) == std::mem::discriminant(&listing)
            })
        {
            self.right_pane
                .update(cx, |pane, cx| pane.set_content(Some(listing), cx));
        }
        // Only while the pane still shows that search.
        if let Some(model) = update.search
            && let Some(RightPaneContent::Search(shown)) = self.right_pane.read(cx).content()
            && shown.query == model.query
        {
            self.right_pane
                .update(cx, |pane, cx| pane.set_search(model, window, cx));
        }
        if let Some(id) = update.join_failed {
            self.browse
                .update(cx, |browse, cx| browse.set_joined(&id, false, cx));
        }
        if let Some(categories) = update.categories {
            if !self.sidebar_shown {
                // Launch-to-sidebar time, read against "matty starting" (#54).
                tracing::info!("first sidebar from sync shown");
                self.sidebar_shown = true;
            }
            // Pop-outs left open last time come back over this sidebar (#222).
            if let Some(live) = &self.live {
                crate::popout::restore(live, cx);
            }
            self.restore_split(window, cx);
            let selected = self.selected_channel.clone();
            let (changed, model) = self.sidebar.update(cx, |sidebar, cx| {
                let mut model = sidebar.model().clone();
                model.loading = false;
                model.categories = categories;
                model.selected = selected;
                let changed = sidebar.set_model(model, cx);
                (changed, sidebar.model().clone())
            });
            // An unchanged sidebar leaves the switcher and the `~` lists as
            // they are: presence and unread events repeat a lot (#787).
            if changed {
                let targets = model
                    .categories
                    .iter()
                    .map(|category| crate::channel::MoveTarget {
                        id: category.id.clone(),
                        name: category.name.clone(),
                        kind: category.kind,
                        channels: category.rows.iter().map(|row| row.id.clone()).collect(),
                    })
                    .collect();
                self.channel
                    .update(cx, |channel, cx| channel.set_categories(targets, cx));
                self.switcher
                    .update(cx, |switcher, cx| switcher.set_model(&model, cx));
                // Drafts names their channels from the sidebar, and counts
                // only the team's.
                self.refresh_drafts(cx);
                // `~` completes from the sidebar's channels in both composers.
                let directory: std::sync::Arc<[_]> = model
                    .categories
                    .iter()
                    .flat_map(|category| category.rows.iter().cloned())
                    .collect();
                self.right_pane
                    .update(cx, |pane, _| pane.set_directory(directory.clone()));
                let detail = self.threads.read(cx).detail().clone();
                detail.update(cx, |pane, _| pane.set_directory(directory.clone()));
                self.channel
                    .update(cx, |channel, cx| channel.set_directory(directory, cx));
            }
            // The demo opens on its first favorite, so it starts mid-story.
            if crate::demo()
                && self.selected_channel.is_none()
                && let Some(first) = model.categories.iter().find_map(|c| c.rows.first())
            {
                self.open_channel(first.id.clone(), window, cx);
            }
            self.channel
                .update(cx, |view, cx| view.set_connected(true, cx));
            self.continue_triage(window, cx);
            self.open_first_channel(window, cx);
            self.open_pending_page(window, cx);
        }
        match update.channel {
            Some(ChannelUpdate::Replace(model)) => {
                // An open Channel info follows the channel, as the official
                // one does: another channel, or this one archived or back.
                let stale_info = match self.right_pane.read(cx).content() {
                    Some(RightPaneContent::ChannelInfo(info)) => {
                        info.id != model.id || info.archived != model.archived
                    }
                    _ => false,
                };
                self.channel
                    .update(cx, |view, cx| view.set_model(Some(*model), window, cx));
                if stale_info {
                    self.refresh_channel_info(cx);
                }
            }
            Some(ChannelUpdate::Patch {
                removed,
                prepended,
                updated,
                appended,
            }) => self.channel.update(cx, |view, cx| {
                // The composer's own "Sending…" rows give way to sync's copy
                // of the same send, which this patch carries.
                let local: Vec<SharedString> = view
                    .model()
                    .into_iter()
                    .flat_map(|model| &model.posts)
                    .filter(|post| post.id.starts_with("pending-"))
                    .map(|post| post.id.clone())
                    .collect();
                view.remove_posts(&[local, removed].concat(), cx);
                for post in updated {
                    view.update_post(post, cx);
                }
                if !prepended.is_empty() {
                    view.prepend_posts(prepended, cx);
                }
                view.append_posts(appended, cx);
            }),
            None => {}
        }
        if let Some((at_start, at_end, failed)) = update.history {
            self.channel.update(cx, |view, cx| {
                view.set_history(at_start, at_end, failed, cx)
            });
        }
        if let Some(details) = update.details {
            self.channel.update(cx, |view, cx| {
                view.set_details(details, cx);
            });
            // Counts, purpose and header land after the switch.
            self.refresh_channel_info(cx);
        }
        if let Some((muted, notifications)) = update.notifications {
            self.channel.update(cx, |view, cx| {
                view.set_notifications(muted, notifications, cx);
            });
        }
        if let Some(profile) = update.profile_attributes {
            self.right_pane
                .update(cx, |pane, cx| pane.refresh_profile(profile, cx));
        }
        if let Some(profiles) = update.profiles {
            self.right_pane
                .update(cx, |pane, cx| pane.set_profiles(profiles.clone(), cx));
            self.channel
                .update(cx, |view, cx| view.set_profiles(profiles, cx));
        }
        if let Some(admins) = update.admins {
            self.right_pane
                .update(cx, |pane, cx| pane.set_admins(admins.clone(), cx));
            self.channel
                .update(cx, |view, cx| view.set_admins(admins, cx));
        }
        if let Some((id, image)) = update.full_image {
            self.right_pane
                .update(cx, |pane, cx| pane.set_full_image(&id, image.clone(), cx));
            self.threads
                .read(cx)
                .detail()
                .clone()
                .update(cx, |pane, cx| pane.set_full_image(&id, image.clone(), cx));
            self.channel
                .update(cx, |view, cx| view.set_full_image(id, image, cx));
        }
        if let Some((file_id, state)) = update.download {
            self.on_download(file_id, state, cx);
        }
        if let Some((id, status)) = update.upload {
            self.set_upload_status(&id, status, window, cx);
        }
        for id in update.resume_uploads {
            if let Some(job) = self.live.as_ref().and_then(|live| live.upload_job(&id)) {
                let sending = crate::attachments::AttachmentStatus::Uploading(0.);
                self.set_upload_status(&id, sending, window, cx);
                self.start_upload(id, job, window, cx);
            }
        }
        if let Some(bytes) = update.max_file_size {
            self.channel
                .update(cx, |view, _| view.set_max_file_size(bytes));
            self.right_pane
                .update(cx, |view, _| view.set_max_file_size(bytes));
        }
        if let Some(names) = update.typing {
            let someone = !names.is_empty();
            self.channel
                .update(cx, |view, cx| view.set_typing(names, cx));
            if someone {
                self.expire_typing_later(cx);
            }
        }
        if let Some(names) = update.thread_typing {
            let someone = !names.is_empty();
            self.right_pane
                .update(cx, |pane, cx| pane.set_typing(names, cx));
            if someone {
                self.expire_typing_later(cx);
            }
        }
        if let Some(queued) = update.queued {
            self.queued = queued;
            cx.notify();
        }
        if let Some((display_name, username)) = update.me {
            self.renamed(display_name, username, cx);
        }
        if let Some(props) = update.notify_props {
            self.show_auto_reply(&props, window, cx);
            self.notify_props = Some(props);
            cx.notify();
        }
        if let Some(on) = update.highlight_keys {
            self.highlight_keys = on;
            cx.notify();
        }
        if let Some(threads) = update.collapsed_threads {
            self.collapsed_threads = Some(threads);
            cx.notify();
        }
        if let Some(props) = &self.notify_props {
            let defaults = crate::channel_settings::NotifyDefaults::of(
                props,
                self.collapsed_threads.is_none_or(|(_, on)| on),
            );
            if cx.try_global::<crate::channel_settings::NotifyDefaults>() != Some(&defaults) {
                cx.set_global(defaults);
            }
        }
        if let Some(preferences) = &update.account_preferences {
            self.mirror_account_preferences(preferences, cx);
        }
        if let Some(thread) = update.thread {
            if self.threads_open {
                self.threads
                    .update(cx, |view, cx| view.set_thread(thread, cx));
            } else {
                self.right_pane
                    .update(cx, |pane, cx| pane.set_thread(thread, cx));
            }
        }
        if let Some(model) = update.threads {
            let (unread, mentions) = (model.unread(), model.mentions());
            self.threads
                .update(cx, |view, cx| view.set_model(model, cx));
            self.sidebar.update(cx, |sidebar, cx| {
                let mut model = sidebar.model().clone();
                model.unread_threads = unread;
                model.thread_mentions = mentions;
                sidebar.set_model(model, cx);
            });
        }
        if let Some((url, card)) = update.link_preview {
            self.threads
                .read(cx)
                .detail()
                .clone()
                .update(cx, |view, cx| view.set_link_preview(&url, card.clone(), cx));
            self.right_pane
                .update(cx, |view, cx| view.set_link_preview(&url, card.clone(), cx));
            self.channel
                .update(cx, |view, cx| view.set_link_preview(&url, card, cx));
        }
        if let Some(announcement) = update.announcement.take() {
            self.announcement = announcement;
            cx.notify();
        }
        if let Some(about) = update.about.take() {
            cx.set_global(about);
            self.account.update(cx, |view, cx| view.refresh_items(cx));
        }
        if let Some(links) = update.help_links.take() {
            cx.set_global(crate::account::ServerHelp(links));
            self.account.update(cx, |view, cx| view.refresh_items(cx));
        }
        if let Some(features) = update.features {
            crate::priority::Features::set(features, cx);
            // The team menu offers Integrations only where the server has them.
            self.teams_model
                .update(cx, |teams, cx| teams.refresh_menu(cx));
            // ... and the account menu Set a status… only where it has those.
            self.account.update(cx, |view, cx| view.refresh_items(cx));
            self.adopt_server_names(cx);
        }
        if let Some(scheduled) = update.scheduled.take() {
            self.scheduled_changed(scheduled, cx);
        }
        if let Some(arrival) = update.arrived {
            self.notify(&arrival, window, cx);
            if self.selected_channel.as_deref() == Some(arrival.event.channel_id.as_str()) {
                self.view_later(window, cx);
            }
        }
        if let Some((status, recent)) = update.own_status.take() {
            self.account
                .update(cx, |view, cx| view.set_server_status(status, recent, cx));
        }
        if let Some((presence, dnd_end)) = update.own_presence {
            self.account.update(cx, |view, cx| {
                view.set_server_presence(presence, dnd_end, cx)
            });
        }
        if let Some(state) = update.connection {
            self.set_connection(state, cx);
        }
        if let Some(action) = update.offline_refused {
            self.say_offline(action, cx);
        }
        if let Some(error) = update.action_refused {
            self.push_error(
                crate::t!("notice-integration-refused", error = error.to_string()),
                cx,
            );
        }
        if let Some(text) = update.refused.take() {
            self.push_error(text, cx);
        }
        if let Some((file_id, link)) = update.public_link.take()
            && self.asked_public_link.as_deref() == Some(file_id.as_str())
        {
            self.asked_public_link = None;
            self.copy_to_clipboard(Some(link), cx);
        }
        if let Some(url) = update.navigate.take() {
            self.open_message_link(url, window, cx);
        }
        if let Some(id) = update.ready {
            self.open_channel(id, window, cx);
            self.finish_link_jump(cx);
        }
        if let Some((query, answer)) = update.link {
            self.link_resolved(query, answer, window, cx);
        }
        if update.avatars {
            cx.refresh_windows();
        }
        if update.signed_out {
            cx.set_global(crate::avatars::Avatars::default());
            cx.set_global(crate::remote_images::RemoteImages::default());
            cx.set_global(crate::composer_draft::DraftBook::default());
            crate::gifs::reset(cx);
            self.live = None;
            self._live_task = None;
            self.forget_signed_out(cx);
        }
        // The account's Mattermost theme, for the team on screen (#214).
        self.sync_server_theme(update.account_preferences.as_deref(), window, cx);
        if update.expired && self.login.is_none() {
            self.session_expired(window, cx);
        }
        if let Some((key, draft)) = update.draft {
            self.draft_stored(key, draft, window, cx);
        }
        self.send_device_zone();
    }

    /// Tells the server this device's time zone once the user is known,
    /// unless they picked one by hand, as the official clients do (#1016):
    /// others see the user's local time from it.
    fn send_device_zone(&mut self) {
        if self.zone_checked {
            return;
        }
        let Some(live) = &self.live else {
            return;
        };
        let Some(me) = live.me_user() else {
            return;
        };
        self.zone_checked = true;
        let Some(timezone) = crate::profile::device_zone()
            .and_then(|zone| crate::profile::automatic_zone_update(&me.timezone, &zone))
        else {
            return;
        };
        live.send(matty_sync::Command::UpdateProfile {
            patch: matty_api::ProfilePatch {
                timezone: Some(Box::new(timezone)),
                ..Default::default()
            },
        });
    }

    /// The sign-in card's requests. The preview answers locally; otherwise
    /// the server is checked and signed in to on sync's I/O thread, and a
    /// session starts sync over that account's cache.
    fn on_login_event(
        this: &mut Self,
        view: &Entity<LoginView>,
        event: &LoginEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let LoginEvent::Cancel = event {
            return this.cancel_add_server(window, cx);
        }
        if crate::preview::enabled() {
            return Self::on_preview_login_event(view, event, window, cx);
        }
        let mut model = view.read(cx).model().clone();
        model.error = None;
        match event {
            LoginEvent::CheckServer(url) => {
                model.busy = true;
                let url = url.clone();
                let view = view.downgrade();
                cx.spawn_in(window, async move |_, cx| {
                    let checked = crate::live::check_server(url.clone()).await;
                    let _ = view.update_in(cx, |view, window, cx| {
                        let mut model = view.model().clone();
                        model.busy = false;
                        match checked {
                            Ok((capabilities, brand_image)) => {
                                model.step = LoginStep::Methods {
                                    server_name: capabilities
                                        .site_name
                                        .clone()
                                        .unwrap_or_else(|| host(&url))
                                        .into(),
                                    methods: crate::live::methods(&capabilities, &url, brand_image),
                                };
                                model.error = None;
                            }
                            Err(error) => model.error = Some(error.into()),
                        }
                        view.set_model(model, window, cx);
                    });
                })
                .detach();
                this.login_server = Some(event_url(event));
            }
            LoginEvent::ChangeServer => {
                model.step = LoginStep::Server;
                this.login_server = None;
            }
            LoginEvent::SignIn(sign_in) => {
                let Some(server) = this.login_server.clone() else {
                    model.step = LoginStep::Server;
                    return view.update(cx, |view, cx| view.set_model(model, window, cx));
                };
                model.busy = true;
                let signing_in = crate::live::sign_in(server.clone(), sign_in.clone());
                this.finish_sign_in(server, signing_in, view, window, cx);
            }
            LoginEvent::Token(token) => {
                let Some(server) = this.login_server.clone() else {
                    model.step = LoginStep::Server;
                    return view.update(cx, |view, cx| view.set_model(model, window, cx));
                };
                model.busy = true;
                let signing_in = crate::live::sign_in_with_token(server.clone(), token.clone());
                this.finish_sign_in(server, signing_in, view, window, cx);
            }
            LoginEvent::Sso(provider) => {
                let Some(server) = this.login_server.clone() else {
                    model.step = LoginStep::Server;
                    return view.update(cx, |view, cx| view.set_model(model, window, cx));
                };
                model.step = model.step.to_browser(*provider);
                this.start_sso(server, *provider, view, window, cx);
            }
            LoginEvent::CancelSso => {
                this.cancel_sso();
                model.step = model.step.back_to_methods();
            }
            LoginEvent::UseToken => {
                this.cancel_sso();
                model.step = model.step.back_to_methods();
                return view.update(cx, |view, cx| {
                    view.set_model(model, window, cx);
                    view.show_token(window, cx);
                });
            }
            LoginEvent::ClaimLinks => {
                this.claim_links(view, window, cx);
                return;
            }
            LoginEvent::Cancel => {}
        }
        view.update(cx, |view, cx| view.set_model(model, window, cx));
    }

    /// Waits for `signing_in`, then either starts sync and leaves the card
    /// or shows the card's error.
    fn finish_sign_in(
        &mut self,
        server: String,
        signing_in: impl std::future::Future<
            Output = Result<crate::live::Session, crate::login::SignInFailure>,
        > + 'static,
        view: &Entity<LoginView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = view.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let signed_in = signing_in.await;
            let _ = this.update_in(cx, |this, window, cx| match signed_in {
                Ok(session) => {
                    let account = crate::live::saved_account(&server, &session.user);
                    if let Some(token) = session.client.token_value() {
                        crate::secrets::save(&account, token);
                    }
                    this.settings.update(cx, |settings, cx| {
                        settings.update(cx, |s| s.sign_in_server(account.clone()))
                    });
                    this.start_live(&account, window, cx);
                    if let Some(live) = &this.live {
                        live.send(matty_sync::Command::Connect {
                            client: session.client,
                        });
                    }
                    this.login = None;
                    this.login_server = None;
                    // The sign-in field that had focus is gone; without
                    // this, shortcuts like Alt-Down do nothing until a click.
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
                Err(failure) => {
                    let _ = view.update(cx, |view, cx| {
                        let mut model = view.model().clone();
                        model.sign_in_failed(failure);
                        view.set_model(model, window, cx);
                    });
                }
            });
        })
        .detach();
    }

    /// The preview's card validates locally: a good URL moves to the
    /// methods step with fixed methods, and signing in says it is a preview.
    fn on_preview_login_event(
        view: &Entity<LoginView>,
        event: &LoginEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut model = view.read(cx).model().clone();
        match event {
            LoginEvent::CheckServer(url) => {
                model.step = LoginStep::Methods {
                    server_name: host(url).into(),
                    methods: SignInMethods {
                        sso_names: Vec::new(),
                        brand: None,
                        title: None,
                        password: true,
                        ldap: false,
                        sso: vec![SsoProvider::GitLab],
                        forgot_password: Some("https://chat.example.com/reset_password".into()),
                        sign_up: None,
                    },
                };
                model.error = None;
            }
            LoginEvent::ChangeServer => {
                model.step = LoginStep::Server;
                model.error = None;
            }
            // The preview asks for a code once, to show the MFA step.
            LoginEvent::SignIn(sign_in) if sign_in.mfa_token.is_none() => {
                model.sign_in_failed(crate::login::SignInFailure::MfaRequired);
            }
            // The preview shows the official app holding mattermost://
            // links and the token offer at once (#489).
            LoginEvent::Sso(provider) => {
                model.step = model.step.to_browser(*provider);
                model.error = None;
                return view.update(cx, |view, cx| {
                    view.set_model(model, window, cx);
                    view.set_scheme_owner(Some("Mattermost".into()), cx); // i18n-ignore: product name
                    view.offer_token(cx);
                });
            }
            LoginEvent::ClaimLinks => {
                return view.update(cx, |view, cx| view.set_scheme_owner(None, cx));
            }
            LoginEvent::CancelSso => {
                model.step = model.step.back_to_methods();
                model.error = None;
            }
            LoginEvent::UseToken => {
                model.step = model.step.back_to_methods();
                model.error = None;
                return view.update(cx, |view, cx| {
                    view.set_model(model, window, cx);
                    view.show_token(window, cx);
                });
            }
            LoginEvent::SignIn(_) | LoginEvent::Token(_) => {
                model.error = Some("The preview does not sign in to a server.".into());
            }
            LoginEvent::Cancel => {}
        }
        view.update(cx, |view, cx| view.set_model(model, window, cx));
    }

    /// Brings Matty forward on the channel a notification was about, at
    /// its post, or with a thread reply's thread open at the reply; on the
    /// server it came from, switching first if need be (#206).
    fn open_notification(
        &mut self,
        clicked: matty_notify::Clicked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The window already showing it, if a pop-out does (#222).
        if crate::popout::show_notified(&clicked, cx) {
            return;
        }
        cx.activate(true);
        window.activate_window();
        // Not about a message: "Session expired" only brings Matty forward.
        if clicked.channel_id.is_empty() {
            return;
        }
        if !self.show_notified_server(&clicked, window, cx) {
            return;
        }
        if self.show_notified_in_split(&clicked, window, cx) {
            return;
        }
        self.open_channel(clicked.channel_id.into(), window, cx);
        if !clicked.root_id.is_empty() {
            // A thread reply opens its thread at the reply (#141): with
            // collapsed threads on, the channel does not show it. The
            // channel goes to the root, which it always shows.
            let root: gpui_kit::SharedString = clicked.root_id.into();
            let post: gpui_kit::SharedString = if clicked.post_id.is_empty() {
                root.clone()
            } else {
                clicked.post_id.into()
            };
            self.channel
                .update(cx, |channel, cx| channel.jump_to(root.clone(), cx));
            self.open_thread(root.clone(), cx);
            self.right_pane
                .update(cx, |pane, cx| pane.jump_to(root, post, cx));
        } else if !clicked.post_id.is_empty() {
            let post = clicked.post_id.into();
            self.channel
                .update(cx, |channel, cx| channel.jump_to(post, cx));
        }
    }

    /// Shows `id` in the channel view and marks it in the sidebar. Until
    /// sync lands only the preview fixtures have content.
    fn open_channel(
        &mut self,
        id: gpui_kit::SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_channel.as_ref() != Some(&id) {
            self.history.truncate(self.history_at + 1);
            self.history.push(id.clone());
            self.history_at = self.history.len() - 1;
        }
        self.show_channel(id, window, cx);
    }

    /// Shows `id` without touching the history: Back and Forward use it.
    /// Shows the unsent messages in place of the channel.
    fn show_drafts(&mut self, cx: &mut Context<Self>) {
        self.drafts_open = true;
        // The list names each draft's channel, which the sidebar may not
        // have known when the draft was last listed (at launch, say).
        self.refresh_drafts(cx);
        self.refresh_scheduled(cx);
        if std::mem::take(&mut self.threads_open) {
            self.leave_thread();
        }
        self.right_pane_open = false;
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.select(Some(crate::sidebar::DRAFTS_ID.into()), cx)
        });
        cx.notify();
    }

    /// Shows the followed threads in place of the channel.
    fn show_threads(&mut self, cx: &mut Context<Self>) {
        self.threads_open = true;
        // Threads opens with no thread picked, so arriving reads nothing
        // (docs/specs/sidebar-places-and-switching.md §1).
        self.threads
            .update(cx, |threads, cx| threads.clear_selection(cx));
        if let Some(live) = &mut self.live {
            live.close_thread();
        }
        self.drafts_open = false;
        self.right_pane_open = false;
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.select(Some(crate::sidebar::THREADS_ID.into()), cx)
        });
        cx.notify();
    }

    fn show_channel(
        &mut self,
        id: gpui_kit::SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A notification, link, draft or Back may name another team's channel.
        self.show_team_of(&id, window, cx);
        if std::mem::take(&mut self.threads_open) {
            self.leave_thread();
        }
        self.drafts_open = false;
        let previous = self.selected_channel.replace(id.clone());
        if previous.as_ref() != Some(&id) {
            self.kept_unread = None;
        }
        self.notifier.withdraw(&id);
        if let Some(live) = &self.live
            && previous.as_ref() != Some(&id)
        {
            live.send(matty_sync::Command::ViewChannel {
                channel_id: id.to_string(),
                prev_channel_id: previous.map(|p| p.to_string()).unwrap_or_default(),
            });
        }
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.select(Some(id.clone()), cx));
        if crate::preview::enabled() {
            let model = crate::preview::channel(&id)
                .or_else(|| self.joined.iter().find(|c| c.id == id).cloned());
            self.channel
                .update(cx, |view, cx| view.set_model(model, window, cx));
        } else if let Some(live) = self.live.as_mut()
            && let Some(row) = live.row_to_open(&id)
        {
            let model = live.open(row);
            let hidden = !self
                .sidebar
                .read(cx)
                .model()
                .categories
                .iter()
                .any(|category| category.rows.iter().any(|row| row.id == id));
            let sidebar = hidden.then(|| live.sidebar());
            self.channel
                .update(cx, |view, cx| view.set_model(Some(model), window, cx));
            if let Some(sidebar) = sidebar {
                self.apply_update(sidebar, window, cx);
            }
        }
        cx.notify();
    }

    fn on_directory_event<V>(
        &mut self,
        _: &Entity<V>,
        event: &DirectoryEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            DirectoryEvent::Join(id) => self.join_channel(id.clone(), window, cx),
            DirectoryEvent::Open(id) => self.open_channel(id.clone(), window, cx),
            DirectoryEvent::OpenCreate => self.open_create_channel(window, cx),
            DirectoryEvent::Message(profile) => self.message(profile, window, cx),
            DirectoryEvent::MessageGroup(people) => self.message_group(people, window, cx),
            DirectoryEvent::Create {
                url,
                name,
                purpose,
                private,
            } => self.create_channel(
                name.clone(),
                url.clone(),
                purpose.clone(),
                *private,
                window,
                cx,
            ),
            DirectoryEvent::FindPeople(term) => {
                if let Some(live) = &self.live {
                    let within_team = crate::priority::Features::read(cx).dms_within_team;
                    live.send(matty_sync::Command::SuggestPeople {
                        term: term.to_string(),
                        team_id: live.team().filter(|_| within_team).map(str::to_string),
                        channel_id: None,
                    });
                }
            }
        }
    }

    /// Opens the direct message with `profile`, starting one when there is
    /// none yet. Sync owns creating the channel (PLAN §4.3); in preview the
    /// row appears under Direct messages with an empty transcript.
    fn message(
        &mut self,
        profile: &crate::profile::UserProfile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.direct_channel(&profile.user_id, cx) {
            return self.open_channel(id, window, cx);
        }
        // Sync finds or creates it, and it opens once in the sidebar.
        if let Some(live) = &self.live {
            return live.send(matty_sync::Command::OpenDirect {
                user_ids: vec![profile.user_id.to_string()],
            });
        }
        if crate::preview::enabled() {
            let kind = crate::sidebar::ChannelKind::Direct {
                presence: profile.presence,
            };
            let row = crate::sidebar::ChannelRow::new(
                profile.user_id.clone(),
                profile.display_name.clone(),
                kind.clone(),
            )
            .person(profile.user_id.clone());
            self.add_row("direct", row, cx);
            self.joined.push(crate::preview::empty_channel(
                profile.user_id.clone(),
                profile.display_name.clone(),
                kind,
                None,
            ));
            self.open_channel(profile.user_id.clone(), window, cx);
        }
    }

    /// Opens the group message with `people`, the user left out, which
    /// the server finds or creates (`POST channels/group` answers the
    /// existing one); it opens once it is in the sidebar. In preview the
    /// row appears under Direct messages with an empty transcript.
    fn message_group(
        &mut self,
        people: &[crate::profile::UserProfile],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let me = self
            .live
            .as_ref()
            .and_then(|live| live.me_user())
            .map(|user| user.id.clone());
        let others: Vec<&crate::profile::UserProfile> = people
            .iter()
            .filter(|person| me.as_deref() != Some(person.user_id.as_ref()))
            .collect();
        match others.as_slice() {
            [] => return,
            [only] => return self.message(only, window, cx),
            _ => {}
        }
        if let Some(live) = &self.live {
            return live.send(matty_sync::Command::OpenDirect {
                user_ids: others
                    .iter()
                    .map(|person| person.user_id.to_string())
                    .collect(),
            });
        }
        if crate::preview::enabled() {
            let mut ids: Vec<&str> = others
                .iter()
                .map(|person| person.user_id.as_ref())
                .collect();
            ids.sort_unstable();
            let id: SharedString = format!("gm-{}", ids.join("-")).into();
            if !self.joined.iter().any(|channel| channel.id == id) {
                let name: SharedString = others
                    .iter()
                    .map(|person| person.display_name.as_ref())
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into();
                let kind = crate::sidebar::ChannelKind::Group {
                    members: others.len() + 1,
                };
                let row = crate::sidebar::ChannelRow::new(id.clone(), name.clone(), kind.clone());
                self.add_row("direct", row, cx);
                let mut channel = crate::preview::empty_channel(id.clone(), name, kind, None);
                channel.profiles = others.iter().map(|person| (*person).clone()).collect();
                self.joined.push(channel);
            }
            self.open_channel(id, window, cx);
        }
    }

    /// Creates a channel from the dialog. Sync owns the server side; in
    /// preview the row appears under Channels and opens empty.
    fn create_channel(
        &mut self,
        name: SharedString,
        url: SharedString,
        purpose: Option<SharedString>,
        private: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(live) = &self.live {
            if let Some(team_id) = live.team() {
                live.send(matty_sync::Command::CreateChannel {
                    team_id: team_id.to_string(),
                    name: url.to_string(),
                    display_name: name.to_string(),
                    purpose: purpose.map(|p| p.to_string()).unwrap_or_default(),
                    private,
                });
            }
            return;
        }
        if !crate::preview::enabled() {
            return;
        }
        let id = url;
        let kind = if private {
            crate::sidebar::ChannelKind::Private
        } else {
            crate::sidebar::ChannelKind::Public
        };
        let row = crate::sidebar::ChannelRow::new(id.clone(), id.clone(), kind.clone());
        self.add_row("channels", row, cx);
        self.joined.push(crate::preview::empty_channel(
            id.clone(),
            id.clone(),
            kind,
            purpose,
        ));
        self.open_channel(id, window, cx);
    }

    /// Renames the sidebar row for `id` after a rename from the header.
    /// Sends a channel's new name, header or purpose to the server.
    fn patch_channel(&self, id: &str, patch: matty_api::ChannelPatch) {
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::PatchChannel {
                channel_id: id.to_owned(),
                patch,
            });
        }
    }

    fn rename_row(&mut self, id: &str, name: SharedString, cx: &mut Context<Self>) {
        let mut model = self.sidebar.read(cx).model().clone();
        for row in model.categories.iter_mut().flat_map(|c| c.rows.iter_mut()) {
            if row.id.as_ref() == id {
                row.name = name.clone();
            }
        }
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_model(model, cx));
    }

    /// Leaves `id`: sync owns the server side; the row goes and the first
    /// remaining public channel opens.
    /// Moves `id` into or out of Favorites in the sidebar and on the open
    /// channel's header star. Sync owes the server-side category move.
    fn set_favorite(&mut self, id: SharedString, favorite: bool, cx: &mut Context<Self>) {
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::SetFavorite {
                channel_id: id.to_string(),
                favorite,
            });
        }
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_favorite(&id, favorite, cx));
        if self.selected_channel.as_ref() == Some(&id) {
            self.channel
                .update(cx, |channel, cx| channel.set_favorite(favorite, cx));
            self.refresh_channel_info(cx);
        }
    }

    /// Mutes or unmutes `id`: the sidebar row, the open channel and the
    /// server's `mark_unread` notify prop, as the info pane's switch does.
    fn set_muted(&mut self, id: SharedString, muted: bool, cx: &mut Context<Self>) {
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::SetChannelNotifications {
                channel_id: id.to_string(),
                props: std::collections::HashMap::from([(
                    "mark_unread".to_string(),
                    if muted { "mention" } else { "all" }.to_string(),
                )]),
            });
        }
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_muted(&id, muted, cx));
        if self.selected_channel.as_ref() == Some(&id) {
            self.channel
                .update(cx, |channel, cx| channel.set_muted(muted, cx));
            self.refresh_channel_info(cx);
        }
    }

    /// Closes a direct or group conversation: the row goes and the next
    /// channel opens. Mattermost keeps the channel and hides it by
    /// preference until it is opened again; the posts stay on the server.
    fn close_direct(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::CloseDirect {
                channel_id: id.to_string(),
            });
        }
        let mut model = self.sidebar.read(cx).model().clone();
        model.remove(&id);
        let next = model
            .categories
            .iter()
            .flat_map(|c| c.rows.iter())
            .find(|row| matches!(row.kind, crate::sidebar::ChannelKind::Public))
            .map(|row| row.id.clone());
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_model(model, cx));
        if self.selected_channel.as_ref() == Some(&id)
            && let Some(next) = next
        {
            self.right_pane_open = false;
            self.open_channel(next, window, cx);
        }
        cx.notify();
    }

    fn leave_channel(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::LeaveChannel {
                channel_id: id.to_string(),
            });
        }
        self.drop_channel(id, window, cx);
    }

    /// Archives the channel (#208); like leaving, it goes from the sidebar
    /// at once.
    fn archive_channel(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::ArchiveChannel {
                channel_id: id.to_string(),
            });
        }
        self.drop_channel(id, window, cx);
    }

    /// Takes a channel the user left or archived off the sidebar and opens
    /// the first public channel instead.
    fn drop_channel(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let mut model = self.sidebar.read(cx).model().clone();
        for category in model.categories.iter_mut() {
            category.rows.retain(|row| row.id != id);
        }
        let next = model
            .categories
            .iter()
            .flat_map(|c| c.rows.iter())
            .find(|row| matches!(row.kind, crate::sidebar::ChannelKind::Public))
            .map(|row| row.id.clone());
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_model(model, cx));
        self.joined.retain(|c| c.id != id);
        self.browse
            .update(cx, |browse, cx| browse.set_joined(&id, false, cx));
        self.right_pane_open = false;
        // A split pane showing it closes; the main pane moves on only if
        // it showed it.
        self.close_split_showing(&id, window, cx);
        if self.selected_channel.as_ref() != Some(&id) {
            return cx.notify();
        }
        match next {
            Some(next) => self.open_channel(next, window, cx),
            None => {
                self.selected_channel = None;
                self.channel
                    .update(cx, |view, cx| view.set_model(None, window, cx));
                cx.notify();
            }
        }
    }

    /// Appends `row` to the sidebar category `category_id`.
    fn add_row(
        &mut self,
        category_id: &str,
        row: crate::sidebar::ChannelRow,
        cx: &mut Context<Self>,
    ) {
        let mut model = self.sidebar.read(cx).model().clone();
        if let Some(category) = model.categories.iter_mut().find(|c| c.id == category_id) {
            category.rows.push(row);
        }
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_model(model, cx));
    }

    /// Opens the Browse channels dialog (PLAN §3 M1).
    /// Opens the New message people picker, asking sync for the team's
    /// people first when connected.
    fn new_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(live) = &self.live
            && let Some(team_id) = live.team()
        {
            live.send(matty_sync::Command::FindPeople {
                team_id: team_id.to_string(),
            });
        }
        self.new_message
            .update(cx, |view, cx| view.open(window, cx));
    }

    /// Opens the Create channel dialog.
    /// What the shown team's roles let the user do (#1282).
    pub(crate) fn team_rights(&self, cx: &gpui_kit::App) -> crate::teams::TeamRights {
        let rail = self.teams_model.read(cx);
        rail.current()
            .and_then(|current| rail.teams().iter().find(|team| &team.id == current))
            .map(|team| team.rights)
            .unwrap_or_default()
    }

    fn open_create_channel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rights = self.team_rights(cx);
        // A shortcut or /create still lands here for a guest.
        if !rights.create() {
            return;
        }
        let prefix = self
            .live
            .as_ref()
            .and_then(|live| live.channels_prefix())
            .map(SharedString::from);
        self.create_channel
            .update(cx, |view, cx| view.open(prefix, rights, window, cx));
    }

    fn browse_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rights = self.team_rights(cx);
        if !rights.browse {
            return;
        }
        self.browse
            .update(cx, |browse, cx| browse.set_can_create(rights.create(), cx));
        if let Some(live) = &self.live
            && let Some(team_id) = live.team()
        {
            live.send(matty_sync::Command::Browse {
                team_id: team_id.to_string(),
            });
        }
        self.browse.update(cx, |browse, cx| browse.open(window, cx));
    }

    /// Joins `id` from Browse: the sidebar gains the row and the channel
    /// opens. Sync owns the server side (PLAN §4.3); in preview the channel
    /// starts empty.
    fn join_channel(
        &mut self,
        id: gpui_kit::SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Sync joins, and the channel opens once it is in the sidebar.
        if let Some(live) = &self.live {
            return live.send(matty_sync::Command::JoinChannel {
                channel_id: id.to_string(),
            });
        }
        if crate::preview::enabled() {
            let directory = crate::preview::directory();
            if let Some(channel) = directory.iter().find(|c| c.id == id) {
                let row = crate::sidebar::ChannelRow::new(
                    channel.id.clone(),
                    channel.name.clone(),
                    crate::sidebar::ChannelKind::Public,
                );
                self.add_row("channels", row, cx);
                self.joined.push(crate::preview::joined_channel(channel));
            }
        }
        self.open_channel(id, window, cx);
    }

    fn go_history(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.history_at.checked_add_signed(delta) else {
            return;
        };
        let Some(id) = self.history.get(at).cloned() else {
            return;
        };
        self.history_at = at;
        self.show_channel(id, window, cx);
    }

    /// Alt+Up/Down and Alt+Shift+Up/Down from PLAN §4.4.
    fn step_channel(
        &mut self,
        step: Step,
        unread_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = self.sidebar.read(cx).shown().neighbor(step, unread_only);
        if let Some(id) = next {
            self.open_channel(id, window, cx);
        }
    }

    /// Opens the thread under `post_id` in the right pane. Until sync lands
    /// only the preview fixtures have threads.
    fn open_thread(&mut self, post_id: gpui_kit::SharedString, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected_channel.clone() else {
            return;
        };
        // The thread is in the open channel: its people have the presence
        // the pane's avatars show.
        let profiles = self
            .channel
            .read(cx)
            .model()
            .map(|model| model.profiles.clone())
            .unwrap_or_default();
        self.right_pane.update(cx, |pane, cx| {
            pane.set_profiles(profiles, cx);
            pane.set_typing(Vec::new(), cx);
        });
        // The thread is already on screen (its root clicked again, #750):
        // keep it. Sync would not publish it again, so clearing the pane
        // would leave it empty.
        let showing = matches!(
            self.right_pane.read(cx).content(),
            Some(RightPaneContent::Thread(thread)) if thread.root.id == post_id
        ) && self
            .live
            .as_ref()
            .is_none_or(|live| live.open_thread_root() == Some(post_id.as_ref()));
        if showing {
            self.right_pane_open = true;
            cx.notify();
            return;
        }
        if let Some(live) = &mut self.live {
            // Sync publishes the thread from the cache at once and again as
            // replies arrive; until then the pane is empty.
            live.open_thread(&post_id);
            self.right_pane
                .update(cx, |pane, cx| pane.set_content(None, cx));
            self.right_pane_open = true;
            cx.notify();
            return;
        }
        let thread = crate::preview::enabled()
            .then(|| crate::preview::thread(&channel_id, &post_id))
            .flatten();
        self.right_pane.update(cx, |pane, cx| {
            pane.set_content(
                thread.map(|thread| RightPaneContent::Thread(Box::new(thread))),
                cx,
            );
            if crate::preview::enabled() {
                pane.set_typing(crate::preview::thread_typing(), cx);
            }
        });
        self.right_pane_open = true;
        cx.notify();
    }

    /// Opens the direct message with `user_id` (the user's own included)
    /// in the focused pane. One not in the sidebar yet is asked of sync,
    /// which finds or creates it and opens it once it is there.
    fn open_direct(
        &mut self,
        user_id: gpui_kit::SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.direct_channel(&user_id, cx) {
            self.open_in_focused_pane(id, window, cx);
        } else if let Some(live) = &self.live {
            live.send(matty_sync::Command::OpenDirect {
                user_ids: vec![user_id.to_string()],
            });
        }
    }

    /// The sidebar's direct message with the person `user_id`.
    fn direct_channel(&self, user_id: &str, cx: &gpui_kit::App) -> Option<SharedString> {
        self.sidebar
            .read(cx)
            .model()
            .categories
            .iter()
            .flat_map(|category| category.rows.iter())
            .find(|row| {
                matches!(row.kind, crate::sidebar::ChannelKind::Direct { .. })
                    && row.person.as_deref() == Some(user_id)
            })
            .map(|row| row.id.clone())
    }

    /// The right pane moves on from a thread: sync stops publishing it.
    /// What the right pane, or the Threads view's thread beside its list,
    /// asks for.
    fn pane_event(
        &mut self,
        pane: &Entity<RightPaneView>,
        event: &RightPaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            RightPaneEvent::OpenScheduled => self.show_scheduled(cx),
            RightPaneEvent::Offline(action) => self.say_offline(action, cx),
            RightPaneEvent::Close => {
                self.leave_thread();
                self.right_pane_open = false;
                cx.notify();
            }
            RightPaneEvent::ToggleExpand => self.toggle_right_pane_expanded(cx),
            RightPaneEvent::Search(query) => self.search(query.clone(), window, cx),
            RightPaneEvent::SearchScope { all, query } => {
                if let Some(live) = self.live.as_mut() {
                    live.set_search_all_teams(*all);
                }
                self.search(query.clone(), window, cx);
            }
            RightPaneEvent::PopOut(root) => self.pop_out_pane_thread(pane, root, cx),
            RightPaneEvent::CopyLink(post) => self.copy_link(post, cx),
            RightPaneEvent::SetSaved { post, saved } => {
                let action = if *saved {
                    "save message"
                } else {
                    "unsave message"
                };
                if !self.refused_offline(action, cx)
                    && let Some(live) = self.live.as_mut()
                {
                    live.set_saved(post, *saved);
                }
            }
            RightPaneEvent::SetPinned { post, pinned } => {
                let action = if *pinned {
                    "pin message"
                } else {
                    "unpin message"
                };
                if !self.refused_offline(action, cx)
                    && let Some(live) = self.live.as_mut()
                {
                    live.set_pinned(post, *pinned);
                }
            }
            RightPaneEvent::MarkUnread(post) => self.mark_unread(post, cx),
            RightPaneEvent::Acknowledge { post, acknowledged } => {
                self.acknowledge(post, *acknowledged, cx)
            }
            RightPaneEvent::SuggestAuthors(term) => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::SuggestPeople {
                        term: term.to_string(),
                        team_id: live.team().map(str::to_string),
                        channel_id: None,
                    });
                }
            }
            RightPaneEvent::SuggestPeople(term) => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::SuggestPeople {
                        term: term.to_string(),
                        team_id: live.team().map(str::to_string),
                        channel_id: live.thread_channel(),
                    });
                }
            }
            RightPaneEvent::Forward(post) => self.start_forward(post.clone(), window, cx),
            RightPaneEvent::Remind { post, at } => self.remind(post, *at, cx),
            RightPaneEvent::SearchMore => {
                if let Some(model) = self.live.as_mut().and_then(|live| live.search_more()) {
                    self.right_pane
                        .update(cx, |pane, cx| pane.set_search(model, window, cx));
                }
            }
            RightPaneEvent::OpenLink(url) => self.open_message_link(url.clone(), window, cx),
            RightPaneEvent::OpenInBrowser(post) => self.open_in_browser(post, cx),
            RightPaneEvent::Burn(request) => self.burn_request(request, window, cx),
            RightPaneEvent::OpenPinned => self.show_pinned(cx),
            RightPaneEvent::OpenEditHistory(post) => self.show_edit_history(post, cx),
            RightPaneEvent::RestoreVersion { post, text } => {
                if let Some(live) = self.live.as_mut() {
                    live.send(matty_sync::Command::EditPost {
                        post_id: post.to_string(),
                        message: text.to_string(),
                        file_ids: None,
                    });
                    live.show_edit_history(post);
                }
            }
            RightPaneEvent::AddToChannel(profile) => self.pick_channel_for(profile, window),
            RightPaneEvent::OpenChannelFiles => self.show_channel_files(cx),
            RightPaneEvent::CopyChannelLink(id) => self.copy_channel_link(id, cx),
            RightPaneEvent::OpenChannelNotifications => self
                .channel
                .update(cx, |view, cx| view.open_notifications(window, cx)),
            RightPaneEvent::AddMembers => self
                .channel
                .update(cx, |view, cx| view.open_add_members(window, cx)),
            RightPaneEvent::EditChannel(field) => self
                .channel
                .update(cx, |view, cx| view.edit_channel(*field, window, cx)),
            RightPaneEvent::Unarchive => {
                if let (Some(live), Some(id)) = (&self.live, &self.selected_channel) {
                    live.send(matty_sync::Command::UnarchiveChannel {
                        channel_id: id.to_string(),
                    });
                }
            }
            RightPaneEvent::RemoveMember { user_id } => {
                if let Some((profiles, admins)) = self
                    .live
                    .as_mut()
                    .and_then(|live| live.remove_member(user_id))
                {
                    self.set_members(profiles, admins, cx);
                }
            }
            RightPaneEvent::SetChannelAdmin { user_id, admin } => {
                if let Some(live) = &self.live {
                    live.set_channel_admin(user_id, *admin);
                }
            }
            RightPaneEvent::LoadMembers(_) => {
                if let Some(live) = &self.live {
                    live.load_members();
                }
            }
            RightPaneEvent::OpenDirect { user_id, .. } => {
                self.open_direct(user_id.clone(), window, cx)
            }
            RightPaneEvent::ViewProfile(profile) => {
                if let Some(live) = &self.live {
                    live.want_profile_attributes(&profile.user_id);
                }
                self.show_listing(RightPaneContent::Profile(profile.clone()), cx)
            }
            RightPaneEvent::ProfileShown(user_id) => {
                if let Some(live) = &self.live {
                    live.want_profile_attributes(user_id);
                }
            }
            RightPaneEvent::Mention(username) => {
                let text = format!("@{username} ");
                self.channel
                    .update(cx, |channel, cx| channel.insert_text(text, window, cx));
            }
            RightPaneEvent::ToggleFavorite { channel, favorite } => {
                self.set_favorite(channel.clone(), *favorite, cx);
            }
            RightPaneEvent::ToggleMute { channel, muted } => {
                let muted = *muted;
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::SetChannelNotifications {
                        channel_id: channel.to_string(),
                        props: std::collections::HashMap::from([(
                            "mark_unread".to_string(),
                            if muted { "mention" } else { "all" }.to_string(),
                        )]),
                    });
                }
                self.channel
                    .update(cx, |channel, cx| channel.set_muted(muted, cx));
            }
            RightPaneEvent::Jump { channel, post } => {
                let root = self
                    .live
                    .as_ref()
                    .and_then(|live| live.collapsed_root(post));
                match root {
                    // The channel shows roots only: go to the root and open
                    // its thread, as the web app does.
                    Some(root) => {
                        let root: SharedString = root.into();
                        self.open_permalink(channel.clone(), root.clone(), window, cx);
                        self.open_thread(root, cx);
                    }
                    None => self.open_permalink(channel.clone(), post.clone(), window, cx),
                }
            }
            RightPaneEvent::Leave(channel) => self.leave_channel(channel.clone(), window, cx),
            RightPaneEvent::OpenFile(id) => self.download_file(id, cx),
            RightPaneEvent::CopyPublicLink(id) => self.copy_public_link(id, cx),
            RightPaneEvent::ViewImages(ids) => {
                let here = self
                    .live
                    .as_ref()
                    .map(|live| live.full_images(ids))
                    .unwrap_or_default();
                for (id, image) in here {
                    pane.update(cx, |pane, cx| pane.set_full_image(&id, image, cx));
                }
            }
            RightPaneEvent::SaveDraft(save) => self.save_draft(save, cx),
            RightPaneEvent::PreviewLink(url) => {
                if let Some(live) = &self.live {
                    if !live.link_previews() {
                        return;
                    }
                    live.send(matty_sync::Command::LoadLinkPreview {
                        url: url.to_string(),
                    });
                } else if crate::preview::enabled() {
                    let card = crate::preview::link_card(url);
                    pane.update(cx, |view, cx| view.set_link_preview(url, card, cx));
                }
            }
            RightPaneEvent::Reply {
                root,
                text,
                files,
                unfurl,
            } => {
                if let Some(live) = &mut self.live
                    && let Some(channel_id) = live.thread_channel()
                {
                    let (file_ids, local_files) = live.take_files(files);
                    live.send(matty_sync::Command::SendPost {
                        pending_post_id: String::new(),
                        channel_id,
                        root_id: root.to_string(),
                        message: text.to_string(),
                        file_ids,
                        local_files,
                        props: crate::embeds::send_props(*unfurl),
                        kind: String::new(),
                        priority: None,
                    });
                }
            }
            RightPaneEvent::Schedule {
                channel,
                root,
                text,
                files,
                at,
            } => self.schedule_message(
                channel.to_string(),
                root.to_string(),
                (text, files, *at),
                None,
                cx,
            ),
            RightPaneEvent::Upload { id, name, source } => {
                if let Some(channel) = self.live.as_ref().and_then(|live| live.thread_channel()) {
                    let job =
                        crate::live::UploadJob::new(channel, name.to_string(), source.clone());
                    self.start_upload(id.clone(), job, window, cx);
                }
            }
            RightPaneEvent::CancelUpload(id) => {
                if let Some(live) = &mut self.live {
                    live.cancel_upload(id);
                }
            }
            RightPaneEvent::RetryUpload(id) => {
                if let Some(job) = self.live.as_ref().and_then(|live| live.upload_job(id)) {
                    self.start_upload(id.clone(), job, window, cx);
                }
            }
            RightPaneEvent::Retry(post) => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::Retry {
                        pending_post_id: post.to_string(),
                    });
                }
            }
            RightPaneEvent::SaveEdit {
                post,
                text,
                file_ids,
                uploads,
            } => {
                if let Some(live) = &mut self.live {
                    let file_ids = live.edit_files(file_ids.clone(), uploads);
                    live.send(matty_sync::Command::EditPost {
                        post_id: post.to_string(),
                        message: text.to_string(),
                        file_ids,
                    });
                }
            }
            RightPaneEvent::Delete(post) => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::DeletePost {
                        post_id: post.to_string(),
                    });
                }
            }
            RightPaneEvent::Discard(post) => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::Discard {
                        pending_post_id: post.to_string(),
                    });
                }
            }
            RightPaneEvent::ToggleReaction { post, emoji } => {
                // Before #620 this fell through: a reaction from the
                // thread pane never reached the server.
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::ToggleReaction {
                        post_id: post.to_string(),
                        emoji_name: crate::transcript::emoji_name(emoji),
                    });
                }
            }
            RightPaneEvent::OpenThread(root) => self.open_thread(root.clone(), cx),
            RightPaneEvent::Back => {
                if let Some(live) = &mut self.live {
                    live.close_thread();
                }
            }
            RightPaneEvent::ToggleFollow { root, following } => {
                if let Some(live) = &self.live {
                    live.follow_thread(root, *following);
                }
            }
            RightPaneEvent::LoadOlderReplies(root) => {
                if let Some(live) = &self.live {
                    live.load_older_replies(root);
                }
            }
            RightPaneEvent::Slash(request) => self.slash(request, window, cx),
            RightPaneEvent::RemoveLinkPreview(post) => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::RemoveLinkPreview {
                        post_id: post.to_string(),
                    });
                }
            }
            RightPaneEvent::PostAction(choice) => {
                if let Some(live) = &mut self.live {
                    let update = live.run_post_action(choice);
                    self.apply_update(update, window, cx);
                }
            }
            RightPaneEvent::DismissEphemeral(post) => {
                if let Some(live) = &mut self.live {
                    let update = live.dismiss_ephemeral(post);
                    self.apply_update(update, window, cx);
                }
            }
        }
    }

    /// The right pane moves on: sync stops keeping its thread or listing.
    fn leave_thread(&mut self) {
        if let Some(live) = &mut self.live {
            live.close_thread();
            live.close_listing();
            live.close_channel_files();
        }
    }

    pub(super) fn show_listing(&mut self, content: RightPaneContent, cx: &mut Context<Self>) {
        self.leave_thread();
        // A listing is a panel beside a channel: leaving Threads or Drafts
        // for it goes back to the channel, and the sidebar selects that
        // channel's row again (docs/specs/sidebar-places-and-switching.md §1).
        if std::mem::take(&mut self.threads_open) | std::mem::take(&mut self.drafts_open) {
            let channel = self.selected_channel.clone();
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.select(channel, cx));
        }
        self.right_pane
            .update(cx, |pane, cx| pane.set_content(Some(content), cx));
        self.right_pane_open = true;
        cx.notify();
    }

    /// Runs a message search in the right pane. Until sync owns it, the
    /// preview answers from its fixtures and a live session shows the
    /// searching state.
    fn search(&mut self, query: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_thread();
        if !query.trim().is_empty() {
            SettingsStore::global(cx).update(cx, |store, cx| {
                store.update(cx, |settings| settings.remember_search(&query))
            });
        }
        // With the network gone, search does not run: the pane says it
        // needs the server. With no server at all (`matty --offline`, the
        // web demo) the cache answers it.
        let offline = self.connection == ConnectionState::Offline && !crate::offline();
        if let Some(live) = self.live.as_mut()
            && !query.is_empty()
            && !offline
        {
            live.search(&query);
        }
        let preview = crate::preview::enabled();
        let model = SearchModel {
            files: Vec::new(),
            more: false,
            loading_more: false,
            results: if preview && !offline {
                crate::preview::search(&query)
            } else {
                vec![]
            },
            searching: !preview && !offline && !query.is_empty(),
            all_teams: self.live.as_ref().and_then(|live| live.search_scope()),
            query,
        };
        self.threads_open = false;
        self.drafts_open = false;
        let hints = self
            .live
            .as_ref()
            .map(|live| live.search_hints())
            .unwrap_or_default();
        self.right_pane.update(cx, |pane, cx| {
            pane.set_search_hints(hints);
            pane.set_search(model, window, cx)
        });
        self.right_pane_open = true;
        cx.notify();
    }

    /// Cmd+F: back to the search field, keeping a search that is open.
    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = match self.right_pane.read(cx).content() {
            Some(RightPaneContent::Search(model)) if self.right_pane_open => Some(model.clone()),
            _ => None,
        };
        match current {
            Some(model) => self
                .right_pane
                .update(cx, |pane, cx| pane.set_search(model, window, cx)),
            None => self.search("".into(), window, cx),
        }
    }

    /// Opens the edit history of one of the user's posts (#963).
    fn show_edit_history(&mut self, post: &SharedString, cx: &mut Context<Self>) {
        self.show_listing(RightPaneContent::EditHistory(Vec::new()), cx);
        if let Some(live) = self.live.as_mut() {
            live.show_edit_history(post);
            self.right_pane
                .update(cx, |pane, cx| pane.set_loading(true, cx));
        }
    }

    fn show_pinned(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel.read(cx).model().cloned() else {
            return;
        };
        let posts = if crate::preview::enabled() {
            crate::preview::pinned(&channel)
        } else {
            vec![]
        };
        self.show_listing(
            RightPaneContent::Pinned {
                channel_name: channel.name.clone(),
                posts,
            },
            cx,
        );
        if let Some(live) = self.live.as_mut() {
            live.show_pinned(&channel.id);
            self.right_pane
                .update(cx, |pane, cx| pane.set_loading(true, cx));
        }
    }

    /// Opens the switcher to pick a channel to add `profile` to (#212),
    /// once the card that asked has closed and handed focus back.
    fn pick_channel_for(&self, profile: &crate::profile::UserProfile, window: &mut Window) {
        let (profile, switcher) = (profile.clone(), self.switcher.clone());
        window.on_next_frame(move |window, cx| {
            switcher.update(cx, |switcher, cx| switcher.open_add_to(profile, window, cx));
        });
    }

    /// Lists the open channel's files in the right pane (#208).
    fn show_channel_files(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel.read(cx).model().cloned() else {
            return;
        };
        let files = crate::preview::enabled().then(|| crate::preview::channel_files(&channel));
        self.show_listing(
            RightPaneContent::ChannelFiles {
                channel_name: channel.name.clone(),
                files,
            },
            cx,
        );
        if let Some(live) = self.live.as_mut() {
            live.show_channel_files();
        }
    }

    fn show_saved(&mut self, cx: &mut Context<Self>) {
        let posts = if crate::preview::enabled() {
            crate::preview::saved()
        } else {
            vec![]
        };
        self.show_listing(RightPaneContent::Saved(posts), cx);
        if let Some(live) = self.live.as_mut() {
            live.show_saved();
            self.right_pane
                .update(cx, |pane, cx| pane.set_loading(true, cx));
        }
    }

    fn show_mentions(&mut self, cx: &mut Context<Self>) {
        let posts = if crate::preview::enabled() {
            crate::preview::mentions()
        } else {
            vec![]
        };
        self.show_listing(RightPaneContent::Mentions(posts), cx);
        if let Some(live) = self.live.as_mut() {
            live.show_mentions();
            self.right_pane
                .update(cx, |pane, cx| pane.set_loading(true, cx));
        }
    }

    /// Shows a channel's members and admins after a change to them.
    fn set_members(
        &mut self,
        profiles: Vec<crate::profile::UserProfile>,
        admins: Vec<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.right_pane.update(cx, |pane, cx| {
            pane.set_profiles(profiles.clone(), cx);
            pane.set_admins(admins.clone(), cx);
        });
        self.channel.update(cx, |view, cx| {
            view.set_profiles(profiles, cx);
            view.set_admins(admins, cx);
        });
    }

    /// Keeps an open info pane in step with the channel header's star.
    /// Says how Invite people went (#1347): how many went out, and for
    /// each that did not, who and the server's reason, as the official
    /// dialog's Invitations Not Sent lists them.
    fn invite_notice(&mut self, report: crate::live::InviteReport, cx: &mut Context<Self>) {
        if report.sent == 0 && report.failed.is_empty() {
            return;
        }
        let notice = if report.failed.is_empty() {
            Notice::new(crate::t!("invite-sent", count = report.sent))
                .timeout(std::time::Duration::from_secs(4))
        } else {
            let reasons: Vec<String> = report
                .failed
                .iter()
                .map(|(who, why)| format!("{who}: {why}"))
                .collect();
            let title = if report.sent == 0 {
                crate::t!("invite-not-sent", count = report.failed.len())
            } else {
                crate::t!(
                    "invite-partly-sent",
                    sent = report.sent,
                    count = report.failed.len()
                )
            };
            Notice::new(title)
                .description(reasons.join("\n"))
                .timeout(std::time::Duration::from_secs(12))
        };
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(format!("invites.{}", report.failed.len()), notice, cx);
        });
    }

    fn refresh_channel_info(&mut self, cx: &mut Context<Self>) {
        let showing = matches!(
            self.right_pane.read(cx).content(),
            Some(RightPaneContent::ChannelInfo(_))
        );
        if showing && self.right_pane_open {
            self.show_channel_info(cx);
        }
    }

    /// Shows the current channel's info in the right pane.
    fn show_channel_info(&mut self, cx: &mut Context<Self>) {
        self.leave_thread();
        let info = self.channel.read(cx).model().cloned();
        // Mattermost lists the members, admins first, as the pane opens;
        // a big channel's wait for "Show all".
        if let Some(live) = &self.live
            && info.as_ref().is_some_and(|channel| {
                (channel.profiles.len() < channel.members || !live.members_loaded())
                    && channel.members <= MEMBERS_AT_OPEN
            })
        {
            live.load_members();
        }
        self.right_pane.update(cx, |pane, cx| {
            pane.set_content(info.map(RightPaneContent::ChannelInfo), cx)
        });
        self.right_pane_open = true;
        cx.notify();
    }

    /// The channel view, with the right pane beside it when open. gpuicn's
    /// Resizable sizes its first pane, so the persisted right-pane width is
    /// turned into a channel width from the space the split has.
    fn content(&self, window: &Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        if self.threads_open {
            return cached_pane(&self.threads);
        }
        if self.drafts_open {
            return cached_pane(&self.drafts);
        }
        if self.right_pane_expanded() {
            return cached_pane(&self.right_pane);
        }
        if !self.right_pane_open || Self::narrow_right_pane(window) {
            return self.channel_area(window, cx);
        }
        let settings = self.settings.read(cx).get().clone();
        let sidebar = if self.sidebar_visible {
            settings.sidebar_width + SPLIT_HANDLE
        } else {
            0.
        };
        let extent = f32::from(window.viewport_size().width) - sidebar - SPLIT_HANDLE;
        let channel_width = (extent - settings.right_pane_width).max(CONTENT_MIN);
        let store = self.settings.clone();
        Resizable::new("main.right-split", "Resize right pane", px(channel_width))
            .first(self.channel_area(window, cx))
            .second(cached_pane(&self.right_pane))
            .first_limits(PaneLimits::new(px(CONTENT_MIN), px(100_000.)))
            .second_limits(PaneLimits::new(px(RIGHT_PANE_MIN), px(RIGHT_PANE_MAX)))
            .on_resize(move |width: &Pixels, _, cx| {
                let right = (extent - f32::from(*width)).clamp(RIGHT_PANE_MIN, RIGHT_PANE_MAX);
                store.update(cx, |store, cx| {
                    store.update(cx, |s| s.right_pane_width = right)
                });
            })
            .into_any_element()
    }

    /// Whether the right pane shows in the channel's place.
    pub(super) fn right_pane_expanded(&self) -> bool {
        self.right_pane_open && self.right_pane_expanded && !self.threads_open && !self.drafts_open
    }

    /// Expand in the right pane's header, or Cmd/Ctrl+Shift+.: the open
    /// right pane takes the channel's place, or goes back beside it.
    fn toggle_right_pane_expanded(&mut self, cx: &mut Context<Self>) {
        if self.right_pane_open && !self.threads_open && !self.drafts_open {
            self.right_pane_expanded = !self.right_pane_expanded;
            cx.notify();
        }
    }

    /// A character typed while nothing that takes keys has focus, as after
    /// a click on a header button, a pane or a closed menu, goes to the
    /// composer and puts the caret there, as in Mattermost and Slack: the
    /// thread's reply box from its pane, the channel's from anywhere else.
    /// Keys with Cmd or Ctrl, Space and Enter stay with whatever has focus.
    fn type_to_composer(
        &mut self,
        event: &gpui_kit::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only where focus rests on the window, a pane or a button of
        // theirs: a text field, a menu, a dialog, a selected message and
        // the sidebar's list have keys of their own.
        const RESTING: [&str; 6] = [
            actions::MAIN_WINDOW,
            actions::SPLIT_PANE,
            "SelectionRoot", // i18n-ignore: a key context
            actions::CHANNEL_VIEW,
            actions::RIGHT_PANE,
            "Composer", // i18n-ignore: a key context
        ];
        let modifiers = event.keystroke.modifiers;
        let Some(text) = event
            .keystroke
            .key_char
            .clone()
            .filter(|text| text.chars().all(|c| !c.is_control() && !c.is_whitespace()))
            .filter(|text| !text.is_empty())
        else {
            return;
        };
        if modifiers.control || modifiers.platform || modifiers.function {
            return;
        }
        let stack = window.context_stack();
        let resting = stack.iter().all(|context| {
            RESTING.iter().any(|name| context.contains(name)) && !context.contains("Input")
        });
        if !resting {
            return;
        }
        // In a thread's pane the reply box is the one in reach.
        let in_thread = stack
            .iter()
            .any(|context| context.contains(actions::RIGHT_PANE))
            && matches!(
                self.right_pane.read(cx).content(),
                Some(RightPaneContent::Thread(_))
            );
        if in_thread {
            self.right_pane
                .update(cx, |pane, cx| pane.type_reply(text, window, cx));
            cx.stop_propagation();
            return;
        }
        // With split view's second pane focused, its own composer (#906).
        if self.second_focused() {
            let channel = self
                .shown_split()
                .and_then(|pane| pane.read(cx).channel_view().cloned());
            if let Some(channel) = channel.filter(|channel| channel.read(cx).can_type()) {
                channel.update(cx, |channel, cx| channel.insert_text(text, window, cx));
                cx.stop_propagation();
            }
            return;
        }
        let composer_shown = self.login.is_none()
            && !self.threads_open
            && !self.drafts_open
            && !self.right_pane_expanded()
            && self.split.main_focused();
        if !composer_shown || !self.channel.read(cx).can_type() {
            return;
        }
        self.channel
            .update(cx, |channel, cx| channel.insert_text(text, window, cx));
        cx.stop_propagation();
    }

    /// Whether the window is too narrow to split the channel and the right
    /// pane side by side.
    fn narrow_right_pane(window: &Window) -> bool {
        f32::from(window.viewport_size().width) < NARROW_RIGHT_PANE
    }

    /// Whether the window is too narrow for the sidebar beside the channel.
    fn narrow_sidebar(window: &Window) -> bool {
        f32::from(window.viewport_size().width) < NARROW_SIDEBAR
    }

    /// Keeps the narrow-window drawers in step with their open flags, and
    /// lets a dismissal from a drawer (Escape, the backdrop) clear the flag.
    fn sync_drawers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let signed_in = self.login.is_none();
        if !self.right_pane_open {
            self.right_pane_expanded = false;
        }
        let expanded = self.right_pane_expanded();
        self.right_pane
            .update(cx, |pane, cx| pane.set_expanded(expanded, cx));
        let right = self.right_pane_open
            && Self::narrow_right_pane(window)
            && signed_in
            && !expanded
            && !self.threads_open
            && !self.drafts_open;
        if sync_drawer(
            &self.right_drawer,
            &mut self.right_drawer_shown,
            right,
            window,
            cx,
        ) {
            self.right_pane_open = false;
        }
        let sidebar = self.sidebar_drawer_open && Self::narrow_sidebar(window) && signed_in;
        if sync_drawer(
            &self.sidebar_drawer,
            &mut self.sidebar_drawer_shown,
            sidebar,
            window,
            cx,
        ) {
            self.sidebar_drawer_open = false;
        }
    }

    /// The sidebar as a drawer from the left edge, mounted always and shown
    /// only in a narrow window (PLAN §4.1).
    fn sidebar_drawer(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = f32::from(window.viewport_size().width);
        let width = self
            .settings
            .read(cx)
            .get()
            .sidebar_width
            .min(viewport * 0.85);
        Drawer::new("main.sidebar-drawer", &self.sidebar_drawer)
            .direction(DrawerSide::Left)
            .content(
                DrawerContent::new("main.sidebar-drawer.panel", "Sidebar")
                    .w(px(width))
                    .child(self.sidebar.clone()),
            )
    }

    /// The right pane as a drawer from the right edge, mounted always and
    /// shown only in a narrow window (PLAN §4.1).
    fn right_drawer(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = f32::from(window.viewport_size().width);
        let width = self
            .settings
            .read(cx)
            .get()
            .right_pane_width
            .min(viewport - CONTENT_MIN / 2.)
            .max(RIGHT_PANE_MIN.min(viewport * 0.85));
        Drawer::new("main.right-drawer", &self.right_drawer)
            .direction(DrawerSide::Right)
            .content(
                DrawerContent::new("main.right-drawer.panel", "Right pane")
                    .w(px(width))
                    .child(self.right_pane.clone()),
            )
    }

    fn remember_bounds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_fullscreen() {
            return;
        }
        let maximized = window.is_maximized();
        #[cfg(target_os = "windows")]
        let Some(bounds) = window_geometry::bounds_to_save(window, maximized) else {
            return;
        };
        #[cfg(not(target_os = "windows"))]
        let bounds = window.window_bounds().get_bounds();
        let geometry = WindowGeometry {
            x: f32::from(bounds.origin.x),
            y: f32::from(bounds.origin.y),
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
            maximized,
        };
        self.settings.update(cx, |store, cx| {
            store.update(cx, |s| s.window = Some(geometry))
        });
    }

    fn zoom(&mut self, step: Option<f32>, cx: &mut Context<Self>) {
        self.settings.update(cx, |store, cx| {
            store.update(cx, |s| {
                s.zoom = match step {
                    Some(step) => ((s.zoom + step) * 10.).round() / 10.,
                    None => 1.,
                }
            })
        });
    }

    /// The pointer came to rest on, or left, one of the things that keep the
    /// hidden sidebar peeking: it slides in at once, and out 200ms after the
    /// pointer has left them all (spec §3).
    fn peek_hover(&mut self, part: PeekPart, hovered: bool, cx: &mut Context<Self>) {
        match part {
            PeekPart::Toggle => self.peek_hover.toggle = hovered,
            PeekPart::Edge => self.peek_hover.edge = hovered,
            PeekPart::Panel => self.peek_hover.panel = hovered,
        }
        if self.peek_hover.any() {
            self.peek_hide = None;
            if !self.sidebar_visible && !self.sidebar_peek {
                self.sidebar_peek = true;
                cx.notify();
            }
        } else {
            self.hide_peek_soon(cx);
        }
    }

    /// Slides the peeked sidebar out in 200ms unless the pointer comes back
    /// first. While one of its menus is open or a row is dragged it stays,
    /// and the wait starts over.
    fn hide_peek_soon(&mut self, cx: &mut Context<Self>) {
        if !self.sidebar_peek || self.peek_hide.is_some() {
            return;
        }
        self.peek_hide = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
                let busy = this.update(cx, |this, cx| this.sidebar.read(cx).busy(cx));
                if !matches!(busy, Ok(true)) {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                this.peek_hide = None;
                if !this.peek_hover.any() {
                    this.sidebar_peek = false;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Ends the peek at once: the sidebar was shown, or hidden again.
    fn end_peek(&mut self) {
        self.sidebar_peek = false;
        self.peek_hover = PeekHover::default();
        self.peek_hide = None;
    }

    /// While the docked sidebar is hidden: a 14px zone at the window's left
    /// edge that peeks it, and the sidebar itself sliding in over the
    /// content, which it does not resize. Both start under the pane
    /// headers, so Toggle sidebar stays in reach: clicking it while the
    /// sidebar peeks pins it (spec §3).
    fn sidebar_peek_overlay(
        &mut self,
        narrow: bool,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if self.sidebar_visible || narrow || self.login.is_some() {
            self.end_peek();
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.set_floating(false, cx));
            return None;
        }
        let theme = UiTheme::read(cx).clone();
        let shown = crate::ui::theme::transition_value(
            "main.sidebar.peek",
            if self.sidebar_peek { 1. } else { 0. },
            std::time::Duration::from_millis(140),
            window,
            cx,
        );
        let showing = shown > 0.001;
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_floating(showing, cx));
        let top = scaled(&theme, metrics::HEADER_HEIGHT);
        let edge = div()
            .id("main.sidebar.edge")
            .absolute()
            .left_0()
            .top(top)
            .bottom_0()
            .w(px(14.))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.peek_hover(PeekPart::Edge, *hovered, cx)
            }));
        let panel = showing.then(|| {
            div()
                .id("main.sidebar.peek")
                .absolute()
                .top(top)
                .bottom_0()
                .left(-width * (1. - shown))
                .w(width)
                .occlude()
                .shadow_lg()
                .border_r(style::hairline())
                .border_color(theme.colors.sidebar_border)
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.peek_hover(PeekPart::Panel, *hovered, cx)
                }))
                .child(cached_pane(&self.sidebar))
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .child(edge)
                .children(panel)
                .into_any_element(),
        )
    }

    /// Signed out there is nothing to navigate: a bar for the window
    /// controls only.
    fn title_bar(&self) -> impl IntoElement + use<> {
        TitleBar::new().page(true).h(px(metrics::TITLE_BAR_HEIGHT))
    }

    /// Updates the app icon badge (#141); signed out, the sidebar is
    /// loading and the badge clears.
    fn update_badge(&mut self, cx: &mut Context<Self>) {
        let rail = self.teams_model.read(cx);
        let badge =
            crate::badge::dock_badge(self.sidebar.read(cx).model(), rail.teams(), rail.current());
        let badge = crate::badge::with_servers(badge, rail.servers(), rail.current_server());
        let badge = crate::badge::shown(badge, self.settings.read(cx).get().unread_badge);
        if badge != self.badge {
            self.badge = badge;
            self.notifier.set_badge(badge);
            crate::badge_tray(badge, cx);
            #[cfg(target_os = "windows")]
            if let Some(taskbar) = &self.taskbar_badge {
                taskbar.set(badge != matty_notify::Badge::Clear);
            }
        }
        #[cfg(target_family = "wasm")]
        self.set_page_title(cx);
    }

    /// Names the browser tab after the open channel and what is unread,
    /// as the web app does; a browser has no dock badge.
    #[cfg(target_family = "wasm")]
    fn set_page_title(&mut self, cx: &mut Context<Self>) {
        let sidebar = self.sidebar.read(cx).model();
        let channel = sidebar.selected.as_ref().and_then(|selected| {
            sidebar
                .categories
                .iter()
                .flat_map(|category| category.rows.iter())
                .find(|row| row.id == *selected)
                .map(|row| row.name.clone())
        });
        let rail = self.teams_model.read(cx);
        let team = rail.current().and_then(|current| {
            rail.teams()
                .iter()
                .find(|team| team.id == *current)
                .map(|team| team.name.clone())
        });
        let title = crate::badge::page_title(self.badge, channel.as_deref(), team.as_deref());
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        if document.title() != title {
            document.set_title(&title);
        }
        // The tab's icon gets the web app's dot too; the page's own icon
        // comes back when nothing waits.
        let icon = crate::badge::favicon(self.badge).unwrap_or_else(|| "favicon.svg".to_owned());
        // The address follows the open channel, once a channel the address
        // named at load has opened.
        if self.web_path.is_none()
            && let Some(live) = &self.live
            && let Some(hash) = sidebar
                .selected
                .as_ref()
                .and_then(|selected| live.channel_link(selected))
                .and_then(|link| crate::web_route::hash_for(&link, live.server()))
        {
            crate::web_route::show(&hash);
        }
        if let Ok(Some(link)) = document.query_selector("link[rel='icon']")
            && link.get_attribute("href").as_deref() != Some(icon.as_str())
            && let Err(error) = link.set_attribute("href", &icon)
        {
            tracing::warn!(?error, "could not set the tab's icon");
        }
    }

    /// Tells sync the cache limit Settings holds, when it changed.
    fn send_cache_limit(&mut self, cx: &mut Context<Self>) {
        let mb = self.settings.read(cx).get().cache_size_mb;
        if self.cache_limit_sent == Some(mb) {
            return;
        }
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::SetCacheLimit {
                bytes: i64::from(mb) * 1024 * 1024,
            });
            self.cache_limit_sent = Some(mb);
        }
    }

    /// Runs `f` with this window, for what Settings' pages do from their
    /// own window: switching server, focusing the composer.
    pub(super) fn in_main_window(
        &self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let handle = self.window_handle;
        let view = cx.entity();
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    view.update(cx, |this, cx| f(this, window, cx))
                })
                .ok();
        });
    }

    /// Sign out returns to the sign-in card at once; sync ends the session
    /// on the server and then stops, and the account's cache is deleted
    /// (#160). Offline, the server is told nothing but the cache still goes.
    fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.login.is_some() {
            return;
        }
        let account = self.settings.read(cx).get().account.clone();
        if let Some(account) = &account
            && !crate::preview::enabled()
            && !crate::offline()
        {
            self.forget = Some((
                crate::live::database_path(account),
                crate::live::media_dir(account),
            ));
        }
        if crate::demo() {
            crate::set_demo(false);
            self.connection = ConnectionState::Online;
        }
        match &self.live {
            Some(live) => live.send(matty_sync::Command::SignOut),
            None => {
                self._live_task = None;
                self.forget_signed_out(cx);
            }
        }
        if let Some(account) = &account {
            crate::secrets::delete(account);
        }
        // Signing out forgets the server along with its cache (#206).
        self.settings.update(cx, |settings, cx| {
            settings.update(cx, |s| {
                if let Some(account) = &account {
                    s.remove_server(&account.data_key());
                }
                s.account = None;
                // The account's Mattermost theme goes with it (#214).
                s.mattermost_theme = None;
            })
        });
        // Other servers stay signed in: the next one opens.
        if self.open_next_server(window, cx) {
            window.focus(&self.focus, cx);
            return cx.notify();
        }
        // Signed out of the last server: nothing is left to set.
        self.close_settings(cx);
        self.selected_channel = None;
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_model(SidebarModel::loading(), cx)
        });
        let view = cx.new(|cx| LoginView::new(LoginModel::default(), window, cx));
        cx.subscribe_in(&view, window, Self::on_login_event)
            .detach();
        self.login = Some(view);
        self.right_pane_open = false;
        cx.notify();
    }

    /// Deletes the signed-out account's cache. Sync may still be closing
    /// the database, so a failed delete is tried again for a few seconds.
    fn forget_signed_out(&mut self, cx: &mut Context<Self>) {
        if let Some((database, media)) = self.forget.take() {
            servers::forget_files(database, media, cx);
        }
    }

    /// The server refused the saved session: forget it and ask the user to
    /// sign in again, saying why.
    fn session_expired(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(account) = self.settings.read(cx).get().account.clone() {
            crate::secrets::delete(&account);
        }
        self.live = None;
        self.terms = None;
        self.mfa_setup = false;
        self._live_task = None;
        self.selected_channel = None;
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_model(SidebarModel::loading(), cx)
        });
        // Out of sight, the user would miss the sign-in screen and every
        // notification after it, so the official client tells them.
        if !window.is_window_active() {
            self.notifier.show(&matty_notify::Notification {
                title: crate::t!("session-expired-title").to_string(),
                body: crate::t!("session-expired-body").to_string(),
                ..matty_notify::Notification::default()
            });
        }
        let model = LoginModel {
            error: Some("Your session expired. Sign in again.".into()),
            ..LoginModel::default()
        };
        let view = cx.new(|cx| LoginView::new(model, window, cx));
        cx.subscribe_in(&view, window, Self::on_login_event)
            .detach();
        self.login = Some(view);
        self.right_pane_open = false;
        cx.notify();
    }

    /// Replaces the connection state; sync calls this as it goes.
    pub fn set_connection(&mut self, state: ConnectionState, cx: &mut Context<Self>) {
        if self.connection != state {
            if state != ConnectionState::Online {
                self.banner_last = state.clone();
            }
            self.connection = state;
            let away = self.connection != ConnectionState::Online;
            let offline = self.connection == ConnectionState::Offline;
            self.channel.update(cx, |view, cx| {
                view.set_away(away, cx);
                view.set_offline(offline);
            });
            self.right_pane.update(cx, |view, cx| {
                view.set_away(away, cx);
                view.set_offline(offline, cx);
            });
            cx.notify();
        }
    }

    /// The offline banner's Retry now: the socket redials at once and the
    /// banner shows the attempt (#162).
    fn retry_connection(&mut self, cx: &mut Context<Self>) {
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::Reconnect);
        }
        self.set_connection(ConnectionState::Reconnecting { attempt: 1 }, cx);
    }

    /// The admin's announcement across the top of the window, in the
    /// server's colors, as the web app shows it. Closing it, where the
    /// server allows that, lasts until the text changes.
    fn announcement_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let announcement = self.announcement.as_ref()?;
        if announcement.dismissible
            && self.announcement_closed.as_deref() == Some(announcement.text.as_str())
        {
            return None;
        }
        let theme = UiTheme::read(cx).clone();
        let color =
            |css: &str, fallback| crate::mattermost_theme::parse_color(css).unwrap_or(fallback);
        let background = color(&announcement.color, theme.colors.muted);
        let foreground = color(&announcement.text_color, theme.colors.foreground);
        let (plain, links) = announcement_text(&announcement.text);
        let underline = gpui_kit::HighlightStyle {
            underline: Some(gpui_kit::UnderlineStyle {
                thickness: px(1.),
                color: Some(foreground.into()),
                wavy: false,
            }),
            ..Default::default()
        };
        let ranges: Vec<_> = links.iter().map(|(range, _)| range.clone()).collect();
        let urls: Vec<SharedString> = links.into_iter().map(|(_, url)| url.into()).collect();
        let view = cx.weak_entity();
        let body = gpui_kit::InteractiveText::new(
            "announcement.body",
            gpui_kit::StyledText::new(plain)
                .with_highlights(ranges.iter().map(|range| (range.clone(), underline))),
        )
        .on_click(ranges, move |index, window, cx| {
            let Some(url) = urls.get(index).cloned() else {
                return;
            };
            view.update(cx, |this, cx| this.open_message_link(url, window, cx))
                .ok();
        });
        let text = announcement.text.clone();
        Some(
            div()
                .id("announcement")
                .flex_shrink_0()
                .min_h(theme.space(8.))
                .px(scaled(&theme, metrics::GUTTER))
                .flex()
                .items_center()
                .gap(theme.space(2.))
                .bg(background)
                .text_color(foreground)
                .type_style(style::UI, &theme)
                .child(
                    lucide(LucideIcon::Megaphone)
                        .size(scaled(&theme, metrics::ICON_SMALL))
                        .text_color(foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .justify_center()
                        .max_h(theme.space(16.))
                        .overflow_hidden()
                        .child(body),
                )
                .when(announcement.dismissible, |bar| {
                    bar.child(
                        Button::new("announcement.close")
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::IconSm)
                            .aria_label("Close announcement")
                            .child(
                                lucide(LucideIcon::X)
                                    .size(scaled(&theme, metrics::ICON_SMALL))
                                    .text_color(foreground),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.announcement_closed = Some(text.clone());
                                cx.notify();
                            })),
                    )
                }),
        )
    }

    /// A 32px strip under the title bar: `muted` while reconnecting with a
    /// spinner, `destructive`-tinted once offline with a Retry button.
    fn connection_banner(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let theme = UiTheme::read(cx).clone();
        // The strip slides open and closed (DESIGN.md §1 motion); its row keeps
        // its full height inside and is clipped, so the text never squashes.
        let full = f32::from(theme.space(8.));
        let shown = self.connection != ConnectionState::Online;
        let height = transition_value(
            "banner.height",
            if shown { full } else { 0. },
            theme.motion.normal,
            window,
            cx,
        );
        if height <= 0. {
            return None;
        }
        let state = if shown {
            &self.connection
        } else {
            &self.banner_last
        };
        let (text, offline) = banner_text(state, self.queued)?;
        let icon: gpui_kit::AnyElement = if offline {
            lucide(LucideIcon::WifiOff)
                .size(scaled(&theme, metrics::ICON_SMALL))
                .text_color(theme.colors.destructive)
                .into_any_element()
        } else if matches!(state, ConnectionState::Demo) {
            lucide(LucideIcon::Sparkles)
                .size(scaled(&theme, metrics::ICON_SMALL))
                .text_color(theme.colors.link())
                .into_any_element()
        } else {
            crate::ui::spinner::Spinner::new("banner.spinner")
                .color(theme.colors.muted_foreground)
                .into_any_element()
        };
        let foreground = if offline {
            theme.colors.destructive
        } else {
            theme.colors.foreground
        };
        let row = div()
            .flex_shrink_0()
            .h(theme.space(8.))
            .px(scaled(&theme, metrics::GUTTER))
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.space(2.))
            .bg(if offline {
                theme.colors.destructive.opacity(0.08)
            } else {
                theme.colors.muted
            })
            .border_b(style::hairline())
            .border_color(theme.colors.border)
            .type_style(style::UI, &theme)
            .text_color(foreground)
            .child(icon)
            .child(text)
            .when(matches!(state, ConnectionState::Demo), |row| {
                row.child(
                    Button::new("banner.connect")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Xs)
                        .aria_label("Connect your server")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !crate::open_app_from_demo() {
                                this.sign_out(window, cx);
                            }
                        }))
                        .child("Connect your server"),
                )
            })
            .when(offline, |row| {
                row.child(
                    Button::new("banner.retry")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Xs)
                        .aria_label("Retry now")
                        .text_color(theme.colors.destructive)
                        .on_click(cx.listener(|this, _, _, cx| this.retry_connection(cx)))
                        .child("Retry now"),
                )
            });
        Some(
            div()
                .flex_shrink_0()
                .w_full()
                .h(px(height))
                .overflow_hidden()
                .flex()
                .flex_col()
                .justify_end()
                .child(row),
        )
    }

    /// Escape in the channel (#147): closes the right pane when one is
    /// open, else views the open channel on the server and clears its
    /// unread mark.
    /// Returns whether it read the channel.
    fn mark_channel_read(&mut self, cx: &mut Context<Self>) -> bool {
        if self.right_pane_open {
            self.right_pane_open = false;
            cx.notify();
            return false;
        }
        if self.threads_open || self.drafts_open {
            return false;
        }
        let Some(id) = self.selected_channel.clone() else {
            return false;
        };
        self.kept_unread = None;
        self.view_channels(std::slice::from_ref(&id));
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.mark_read(&id, cx));
        true
    }

    /// Shift+Escape (#147): views every unread channel in the team on the
    /// server and clears the sidebar's unread marks.
    /// Shift+Esc: asks first, as the official client does, unless the
    /// user said not to.
    fn ask_mark_all_read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !SettingsStore::global(cx).read(cx).get().ask_mark_all_read {
            self.mark_all_read(cx);
            return;
        }
        self.mark_all_quiet = false;
        self.mark_all_dialog.open(window, cx);
        cx.notify();
    }

    /// Reads every channel, direct message and followed thread of the team.
    fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        let unread = self.sidebar.read(cx).unread_ids();
        self.view_channels(&unread);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.mark_all_read(cx));
        if let Some(live) = &self.live {
            live.read_all_threads();
        }
    }

    fn mark_all_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::ui::alert_dialog::{alert_dialog, alert_dialog_action, alert_dialog_cancel};
        use crate::ui::dialog::{dialog_description, dialog_title};
        let theme = UiTheme::read(cx).clone();
        let main = cx.entity().downgrade();
        let quiet = self.mark_all_quiet;
        let shortcut = crate::actions::shortcut_for("Mark all read").unwrap_or_default();
        let title = crate::t!("mark-all-read-title");
        let popup = dialog_popup("mark-all-read.popup", title.clone(), cx)
            .child(dialog_title("mark-all-read.title", cx).child(title))
            .child(
                dialog_description("mark-all-read.description", cx).child(crate::t!(
                    "mark-all-read-detail",
                    shortcut = shortcut.to_string()
                )),
            )
            .child({
                let main = main.clone();
                crate::ui::field::Field::from_control(
                    "mark-all-read.quiet",
                    crate::ui::checkbox::Checkbox::new("mark-all-read.quiet.box")
                        .checked(quiet)
                        .on_change(move |&next, _, cx| {
                            main.update(cx, |this, cx| {
                                this.mark_all_quiet = next;
                                cx.notify();
                            })
                            .ok();
                        }),
                )
                .label(crate::t!("mark-all-read-quiet"))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .child(
                        alert_dialog_cancel("mark-all-read.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(crate::t!("prefs-cancel")),
                    )
                    .child(
                        alert_dialog_action("mark-all-read.confirm")
                            .label(crate::t!("mark-all-read-confirm")),
                    ),
            );
        alert_dialog(
            "mark-all-read.dialog",
            &self.mark_all_dialog,
            popup,
            window,
            cx,
        )
        .on_ok(move |_, _, cx| {
            main.update(cx, |this, cx| {
                if this.mark_all_quiet {
                    SettingsStore::global(cx).update(cx, |store, cx| {
                        store.update(cx, |settings| settings.ask_mark_all_read = false)
                    });
                }
                this.mark_all_read(cx);
            })
            .ok();
            true
        })
    }

    /// Checks again a second after a post arrives in the open channel, so a
    /// burst of posts views the channel once.
    fn view_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._view_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(VIEW_DEBOUNCE).await;
            this.update_in(cx, |this, window, cx| this.view_if_seen(window, cx))
                .ok();
        }));
    }

    /// Views the open channel when it shows unread posts the user can see:
    /// the window has focus, nothing covers the channel, and the list is at
    /// its newest post. Otherwise the unread mark and the pill stay.
    fn view_if_seen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_channel.clone() else {
            return;
        };
        let seen = Seen {
            // In split view, only while the main pane has focus (#222).
            focused: window.is_window_active() && self.split.main_focused(),
            channel_shown: !self.threads_open && !self.drafts_open && !self.right_pane_expanded(),
            covered: self.right_drawer_shown || self.sidebar_drawer_shown,
            at_newest: self.channel.read(cx).at_newest(cx),
            unread: self.sidebar.read(cx).is_unread(&id),
            kept_unread: self.kept_unread.as_ref() == Some(&id),
        };
        if seen.views() {
            self.view_channels(std::slice::from_ref(&id));
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.mark_read(&id, cx));
        }
        self.view_split_if_seen(window, cx);
    }

    /// Tells the server the user viewed `ids`, one request each.
    fn view_channels(&self, ids: &[gpui_kit::SharedString]) {
        let Some(live) = &self.live else {
            return;
        };
        for id in ids {
            live.send(matty_sync::Command::ViewChannel {
                channel_id: id.to_string(),
                prev_channel_id: String::new(),
            });
        }
    }

    /// Shows a notification for a post that just arrived, unless the
    /// policy says the user already sees it or does not want it.
    fn notify(
        &mut self,
        arrival: &crate::live::Arrival,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let visible_thread = self
            .right_pane_open
            .then(|| match self.right_pane.read(cx).content() {
                Some(RightPaneContent::Thread(thread)) => Some(thread.root.id.to_string()),
                _ => None,
            })
            .flatten();
        let app = matty_notify::AppState {
            dnd: {
                let account = self.account.read(cx).account();
                account.presence == crate::sidebar::Presence::Dnd
                    && matty_notify::dnd_active(account.dnd_end, jiff::Timestamp::now().as_second())
            },
            focused: window.is_window_active(),
            visible_channel: (!self.threads_open && !self.drafts_open)
                .then(|| self.selected_channel.as_ref().map(|id| id.to_string()))
                .flatten(),
            visible_thread,
            show_preview: true,
            ..matty_notify::AppState::default()
        };
        // A pop-out with focus shows its own channel or thread (#222).
        let app = self.split_seen(app, cx);
        let app = crate::popout::seen_by_focused(app, cx);
        if let Some(mut notification) = arrival.decide(app) {
            notification.image = crate::avatars::notification_file(&arrival.event.author_id, cx);
            self.notifier.show(&notification);
            if !window.is_window_active() && self.settings.read(cx).get().get_attention {
                window.request_attention();
            }
            self.repeat_if_persistent(arrival, notification, window, cx);
        }
    }

    fn username(&self, cx: &gpui_kit::App) -> String {
        self.account.read(cx).account().username.to_string()
    }

    fn browse(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = self.browse.read(cx).handle().clone();
        // Wide enough for the type filter and "Hide joined" on one line.
        let popup = dialog_popup("browse.popup", "Browse channels", cx)
            .max_w(UiTheme::read(cx).space(140.))
            .child(self.browse.clone());
        dialog("browse", &handle, popup, window, cx)
    }

    /// The user confirmed a category dialog: sync saves it, and the
    /// sidebar follows the server's answer.
    /// The account menu and the saved account follow the user's name.
    fn renamed(&mut self, display_name: String, username: String, cx: &mut Context<Self>) {
        self.right_pane.update(cx, |pane, cx| {
            pane.set_me_username(username.clone().into(), cx)
        });
        self.account.update(cx, |view, cx| {
            let mut account = view.account().clone();
            account.display_name = display_name.clone().into();
            account.username = username.clone().into();
            view.set_account(account, cx);
        });
        self.settings.update(cx, |settings, cx| {
            settings.update(cx, |s| {
                if let Some(saved) = &mut s.account
                    && (saved.display_name != display_name || saved.username != username)
                {
                    saved.display_name = display_name;
                    saved.username = username;
                }
            })
        });
    }

    /// Opens "Edit profile" with the user's fields from the server, or the
    /// account menu's names in the preview.
    fn edit_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::profile_editor::ProfileFields;
        let fields = match self.live.as_ref().and_then(|live| live.me_user()) {
            Some(user) => ProfileFields {
                locks: self
                    .live
                    .as_ref()
                    .map(|live| live.profile_locks())
                    .unwrap_or_default(),
                ..ProfileFields::of(user)
            },
            None => {
                let account = self.account.read(cx).account();
                let mut names = account.display_name.splitn(2, ' ');
                ProfileFields {
                    first_name: names.next().unwrap_or_default().to_string(),
                    last_name: names.next().unwrap_or_default().to_string(),
                    username: account.username.to_string(),
                    user_id: account.user_id.to_string(),
                    email: format!("{}@example.com", account.username),
                    email_editable: true,
                    ..Default::default()
                }
            }
        };
        self.profile_editor
            .update(cx, |editor, cx| editor.open(fields, window, cx));
    }

    /// Opens "Security" (#964) and asks for the signed-in devices. The
    /// password part shows only for accounts that sign in with one.
    fn open_security(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let me = self.live.as_ref().and_then(|live| live.me_user());
        let password = me.is_none_or(matty_api::models::User::signs_in_with_password);
        let (sign_in, password_updated) = me.map_or_else(Default::default, |user| {
            let service = if user.signs_in_with_password() {
                String::new()
            } else {
                user.auth_service.clone()
            };
            (service, user.last_password_update)
        });
        let features = crate::priority::Features::read(cx);
        let oauth = features.oauth_apps;
        let mfa = features.mfa.then(|| {
            (
                me.is_some_and(|user| user.mfa_active),
                features.mfa_required,
            )
        });
        // Mattermost grants making tokens with a role an admin gives.
        let tokens = features.access_tokens
            && me.is_some_and(|user| {
                user.roles
                    .split_whitespace()
                    .any(|role| matches!(role, "system_admin" | "system_user_access_token"))
            });
        self.security.update(cx, |view, cx| {
            view.open(password, mfa, tokens, window, cx);
            view.set_account(&sign_in, password_updated, cx);
            view.set_oauth(oauth, cx);
        });
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::Sessions);
            if oauth {
                live.send(matty_sync::Command::AuthorizedApps);
            }
            if tokens {
                live.send(matty_sync::Command::AccessTokens);
            }
        }
    }

    /// Opens "Custom emoji" (#209) for the signed-in user.
    fn manage_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (me, admin) = match self.live.as_ref().and_then(|live| live.me_user()) {
            Some(user) => (
                user.id.clone(),
                user.roles
                    .split_whitespace()
                    .any(|role| role == "system_admin"),
            ),
            None => (self.account.read(cx).account().user_id.to_string(), false),
        };
        self.emoji_manager
            .update(cx, |manager, cx| manager.open(me, admin, window, cx));
    }

    fn category_changed(&mut self, event: &crate::categories::CategoryEvent) {
        use crate::categories::CategoryEvent;
        let Some(live) = &self.live else {
            return;
        };
        let command = match event {
            CategoryEvent::Create { name, channel_id } => {
                let Some(team_id) = live.team() else {
                    return;
                };
                matty_sync::Command::CreateCategory {
                    team_id: team_id.to_owned(),
                    name: name.clone(),
                    channel_id: channel_id.as_ref().map(ToString::to_string),
                }
            }
            CategoryEvent::Rename { category_id, name } => matty_sync::Command::RenameCategory {
                category_id: category_id.to_string(),
                name: name.clone(),
            },
            CategoryEvent::Delete { category_id } => matty_sync::Command::DeleteCategory {
                category_id: category_id.to_string(),
            },
        };
        live.send(command);
    }

    // Links in messages and the switcher (#85, #103). `links::route`
    // decides where a link goes; these act on it.

    /// Opens a link clicked in a message or pasted into the switcher.
    fn open_message_link(
        &mut self,
        url: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go_to_link(&url, true, window, cx);
    }

    /// Opens where `url` goes; anywhere outside Matty only when `external`,
    /// since a link from the OS that Matty cannot show should not bounce
    /// to the browser (#84).
    fn go_to_link(
        &mut self,
        url: &str,
        external: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::links::LinkTarget;
        let (server, teams, team) = if let Some(live) = &self.live {
            (
                Some(live.server().to_owned()),
                live.team_names(),
                live.team().map(str::to_owned),
            )
        } else if crate::preview::enabled() {
            let teams: Vec<(String, String)> = crate::preview::teams()
                .into_iter()
                .map(|team| (team.id.to_string(), team.id.to_string()))
                .collect();
            let team = teams.first().map(|(id, _)| id.clone());
            (Some(PREVIEW_SERVER.to_owned()), teams, team)
        } else {
            (None, Vec::new(), None)
        };
        let names: Vec<&str> = teams.iter().map(|(_, name)| name.as_str()).collect();
        match crate::links::route(url, server.as_deref(), &names) {
            LinkTarget::External(url) if external => {
                if !self.open_on_other_server(&url, window, cx) {
                    cx.open_url(&url)
                }
            }
            LinkTarget::External(url) => {
                tracing::info!(link = %crate::deeplink::redacted(&url), "ignored a link Matty cannot show");
            }
            LinkTarget::Nothing => {}
            // Only from a message, never from a link the OS hands over.
            LinkTarget::AddToChannel {
                channel_id,
                user_ids,
            } if external => {
                if let Some(live) = &self.live {
                    live.send(matty_sync::Command::AddMembers {
                        channel_id,
                        user_ids,
                    });
                }
            }
            LinkTarget::AddToChannel { .. } => {}
            LinkTarget::Hashtag(tag) => self.search(format!("#{tag}").into(), window, cx),
            LinkTarget::User(username) => self.open_user(username, window, cx),
            LinkTarget::Channel { team: named, name } => {
                let team_id = match named {
                    Some(named) => teams
                        .iter()
                        .find(|(_, team)| team.eq_ignore_ascii_case(&named))
                        .map(|(id, _)| id.clone()),
                    None => team,
                };
                if let Some(team_id) = team_id {
                    let query = matty_sync::LinkQuery::Channel { team_id, name };
                    self.resolve_link(query, None, window, cx);
                }
            }
            LinkTarget::Permalink { post_id, .. } => {
                let post = Some(post_id.as_str().into());
                self.resolve_link(matty_sync::LinkQuery::Post { post_id }, post, window, cx);
            }
        }
    }

    /// A user group's people, in the members dialog (#1057).
    fn open_group(
        &mut self,
        group: matty_api::models::Group,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.team_members
            .update(cx, |view, cx| view.open_group(&group, window, cx));
        if let Some(live) = &self.live {
            live.send(matty_sync::Command::GroupMembers { group_id: group.id });
        }
    }

    /// The group editor (#1068): a new group, or `group` with its `people`.
    /// The team's people fill the picker.
    pub(super) fn edit_group(
        &mut self,
        group: Option<matty_api::models::Group>,
        people: Vec<crate::profile::UserProfile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(live) = &self.live
            && let Some(team_id) = live.team()
        {
            live.send(matty_sync::Command::FindPeople {
                team_id: team_id.to_string(),
            });
        }
        self.group_editor
            .update(cx, |view, cx| view.open(group, people, window, cx));
    }

    /// `@name`: the direct message with them, found or started, or a
    /// group's people.
    fn open_user(&mut self, username: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(group) = crate::user_groups::UserGroups::named(cx, &username).cloned() {
            self.open_group(group, window, cx);
            return;
        }
        let known = match &self.live {
            Some(live) => live.known_user(&username),
            None => crate::preview::profiles()
                .into_iter()
                .find(|profile| profile.username.eq_ignore_ascii_case(&username)),
        };
        match known {
            Some(profile) => self.message(&profile, window, cx),
            None => {
                let query = matty_sync::LinkQuery::User { username };
                self.resolve_link(query, None, window, cx);
            }
        }
    }

    /// Jump on a permalink embed. A channel the person isn't in goes the
    /// way of the link itself, which offers to join it (#645).
    fn open_permalink(
        &mut self,
        channel: SharedString,
        post: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let member = self
            .live
            .as_ref()
            .is_none_or(|live| live.team_of(&channel).is_some());
        if member {
            self.open_channel(channel, window, cx);
            self.channel
                .update(cx, |channel, cx| channel.jump_to(post, cx));
        } else {
            let query = matty_sync::LinkQuery::Post {
                post_id: post.to_string(),
            };
            self.resolve_link(query, Some(post), window, cx);
        }
    }

    /// Asks sync what `query` names; the preview answers from its fixtures.
    fn resolve_link(
        &mut self,
        query: matty_sync::LinkQuery,
        post: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(live) = &self.live {
            self.link_asked = Some((query.clone(), post));
            live.send(matty_sync::Command::ResolveLink { query });
        } else if crate::preview::enabled() {
            self.resolve_preview_link(query, post, window, cx);
        }
    }

    fn resolve_preview_link(
        &mut self,
        query: matty_sync::LinkQuery,
        post: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows: Vec<crate::sidebar::ChannelRow> = self
            .sidebar
            .read(cx)
            .model()
            .categories
            .iter()
            .flat_map(|category| category.rows.iter().cloned())
            .collect();
        let found = match &query {
            matty_sync::LinkQuery::Post { post_id } => rows
                .iter()
                .find(|row| {
                    crate::preview::channel(&row.id).is_some_and(|channel| {
                        channel.posts.iter().any(|p| p.id.as_ref() == post_id)
                    })
                })
                .map(|row| row.id.clone()),
            matty_sync::LinkQuery::Channel { name, .. } => {
                let joined = rows
                    .iter()
                    .find(|row| row.id.as_ref() == name)
                    .map(|row| row.id.clone());
                if joined.is_none()
                    && let Some(channel) = crate::preview::directory()
                        .into_iter()
                        .find(|channel| channel.id.as_ref() == name)
                {
                    return self.offer_join(channel.id, channel.name, post, window, cx);
                }
                joined
            }
            matty_sync::LinkQuery::User { .. } => None,
        };
        match found {
            Some(id) => self.open_at(id, post, window, cx),
            None => self.link_not_found(&query, cx),
        }
    }

    /// Sync found (or did not find) what a link names.
    fn link_resolved(
        &mut self,
        query: matty_sync::LinkQuery,
        answer: Option<matty_sync::LinkAnswer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, post)) = self.link_asked.take_if(|(asked, _)| *asked == query) else {
            return;
        };
        let Some(live) = &self.live else {
            return;
        };
        match answer {
            None => self.link_not_found(&query, cx),
            Some(matty_sync::LinkAnswer::User(user)) => {
                let profile = live.user_profile(&user);
                self.message(&profile, window, cx);
            }
            Some(matty_sync::LinkAnswer::Channel(channel)) => {
                use crate::links::Opening;
                // Opening it shows its team first (#89).
                // An archived channel a search found opens to read (#965).
                let member =
                    live.team_of(&channel.id).is_some() || live.row_to_open(&channel.id).is_some();
                let on_team = channel.team_id.is_empty() || live.on_team(&channel.team_id);
                match crate::links::opening(&channel, member, on_team) {
                    Opening::Open => self.open_at(channel.id.clone().into(), post, window, cx),
                    Opening::Join => {
                        if !channel.team_id.is_empty() {
                            self.show_team(channel.team_id.clone().into(), window, cx);
                        }
                        self.offer_join(
                            channel.id.clone().into(),
                            channel.name.clone().into(),
                            post,
                            window,
                            cx,
                        )
                    }
                    Opening::OtherTeam => {
                        self.push_error("That channel is in a team you're not on.", cx)
                    }
                    Opening::Closed => {
                        self.push_error("You can't open that channel. Ask a member to add you.", cx)
                    }
                }
            }
        }
    }

    fn link_not_found(&mut self, query: &matty_sync::LinkQuery, cx: &mut Context<Self>) {
        self.push_error(
            match query {
                matty_sync::LinkQuery::Post { .. } => {
                    "That message was deleted, or it's in a channel you can't see."
                }
                matty_sync::LinkQuery::Channel { .. } => {
                    "That channel doesn't exist, or you can't see it."
                }
                matty_sync::LinkQuery::User { .. } => "No one on this server has that username.",
            },
            cx,
        );
    }

    /// Opens a channel, at `post` when a permalink named one.
    fn open_at(
        &mut self,
        id: SharedString,
        post: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_channel(id, window, cx);
        if let Some(post) = post {
            self.channel
                .update(cx, |channel, cx| channel.jump_to(post, cx));
        }
    }

    fn offer_join(
        &mut self,
        channel_id: SharedString,
        name: SharedString,
        post: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.link_join_offer = Some(crate::links::JoinOffer {
            channel_id,
            name,
            post,
        });
        self.link_join.open(window, cx);
        cx.notify();
    }

    /// Join on the link's join prompt: the channel opens once joined, at
    /// the permalink's post.
    fn join_from_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(offer) = self.link_join_offer.take() else {
            return;
        };
        self.link_jump = offer.post.map(|post| (offer.channel_id.clone(), post));
        self.join_channel(offer.channel_id, window, cx);
        self.finish_link_jump(cx);
    }

    /// Jumps to the post a joined channel's link named, once it is open.
    fn finish_link_jump(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected_channel.clone();
        if let Some((_, post)) = self
            .link_jump
            .take_if(|(channel, _)| selected.as_ref() == Some(channel))
        {
            self.channel.update(cx, |view, cx| view.jump_to(post, cx));
        }
    }

    fn link_join_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        crate::links::join_dialog(
            &self.link_join,
            self.link_join_offer.as_ref(),
            move |window, cx| {
                view.update(cx, |this, cx| this.join_from_link(window, cx))
                    .ok();
            },
            window,
            cx,
        )
    }

    /// Join a team, and "Leave {team}?" from a team tab's menu (#745).
    fn team_dialogs(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let join = self.join_team_view.read(cx).handle().clone();
        let name = self
            .leaving
            .borrow()
            .as_ref()
            .map(|(_, name)| name.to_string())
            .unwrap_or_default();
        let leaving = self.leaving.clone();
        let main = cx.entity().downgrade();
        let leave = crate::ui::alert_dialog::alert_dialog(
            "leave-team.dialog",
            &self.leave_team_dialog,
            settings_pages::confirm_popup(
                "leave-team",
                crate::t!("teams-leave-title", team = name),
                crate::t!("teams-leave-detail"),
                crate::t!("teams-leave-confirm"),
                cx,
            ),
            window,
            cx,
        )
        .on_ok(move |_, window, cx| {
            if let Some((team, _)) = leaving.borrow_mut().take() {
                main.update(cx, |this, cx| this.leave_team(team, window, cx))
                    .ok();
            }
            true
        });
        div()
            .child(dialog(
                "join-team",
                &join,
                dialog_popup("join-team.popup", crate::t!("teams-join-title"), cx)
                    .child(self.join_team_view.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "user-groups",
                &self.user_groups.read(cx).handle().clone(),
                dialog_popup("user-groups.popup", crate::t!("user-groups-title"), cx)
                    .child(self.user_groups.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "group-editor",
                &self.group_editor.read(cx).handle().clone(),
                dialog_popup(
                    "group-editor.popup",
                    crate::t!("group-editor-create-title"),
                    cx,
                )
                .child(self.group_editor.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "integrations",
                &self.integrations.read(cx).handle().clone(),
                dialog_popup("integrations.popup", crate::t!("integrations-title"), cx)
                    .max_w(UiTheme::read(cx).space(200.))
                    .child(self.integrations.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "team-members",
                &self.team_members.read(cx).handle().clone(),
                dialog_popup("team-members.popup", crate::t!("teams-view-members"), cx)
                    .child(self.team_members.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "about",
                &self.about.read(cx).handle().clone(),
                dialog_popup("about.popup", crate::t!("about-label"), cx).child(self.about.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "messaging-help",
                &self.messaging_help.read(cx).handle().clone(),
                dialog_popup("messaging-help.popup", crate::t!("help-label"), cx)
                    .max_w(UiTheme::read(cx).space(180.))
                    .child(self.messaging_help.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "file-preview",
                &self.file_preview.read(cx).handle().clone(),
                dialog_popup("file-preview.popup", crate::t!("file-preview-label"), cx)
                    .max_w(UiTheme::read(cx).space(200.))
                    .child(self.file_preview.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "team-settings",
                &self.team_settings.read(cx).handle().clone(),
                dialog_popup("team-settings.popup", crate::t!("team-settings-title"), cx)
                    .child(self.team_settings.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "team-invite",
                &self.team_invite_view.read(cx).handle().clone(),
                dialog_popup("team-invite.popup", crate::t!("teams-invite"), cx)
                    .child(self.team_invite_view.clone()),
                window,
                cx,
            ))
            .child(leave)
    }

    fn directory_dialogs(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = self.new_message.read(cx).handle().clone();
        let create = self.create_channel.read(cx).handle().clone();
        div()
            .child(self.categories.clone())
            .child(self.profile_editor.clone())
            .child(self.security.clone())
            .child(self.emoji_manager.clone())
            .child(dialog(
                "new-message",
                &message,
                dialog_popup("new-message.popup", "New message", cx)
                    .child(self.new_message.clone()),
                window,
                cx,
            ))
            .child(dialog(
                "create-channel",
                &create,
                // Taller than gpuicn's default so the form never scrolls.
                dialog_popup("create-channel.popup", "Create channel", cx)
                    .max_h(UiTheme::read(cx).space(140.))
                    .child(self.create_channel.clone()),
                window,
                cx,
            ))
    }
}

/// What the pointer rests on that keeps the hidden sidebar peeking.
#[derive(Clone, Copy, Debug, Default)]
struct PeekHover {
    toggle: bool,
    edge: bool,
    panel: bool,
}

impl PeekHover {
    fn any(self) -> bool {
        self.toggle || self.edge || self.panel
    }
}

/// A part of the window that peeks the hidden sidebar while hovered.
#[derive(Clone, Copy, Debug)]
enum PeekPart {
    /// Toggle sidebar, in the leading pane header.
    Toggle,
    /// The 14px zone at the window's left edge.
    Edge,
    /// The peeked sidebar itself.
    Panel,
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::decoded_images::frame_drawn();
        let reduce_motion = self.settings.read(cx).get().reduce_motion;
        style::set_reduced_motion(reduce_motion, cx);
        let theme = UiTheme::read(cx).clone();
        let sidebar_width = px(self.settings.read(cx).get().sidebar_width);
        let settings = self.settings.clone();
        self.sync_drawers(window, cx);
        self.file_preview
            .update(cx, |preview, cx| preview.open_pending(window, cx));
        let (banner, announcement) = if self.login.is_none() {
            (
                self.connection_banner(window, cx),
                self.announcement_banner(cx),
            )
        } else {
            (None, None)
        };
        let narrow_sidebar = Self::narrow_sidebar(window);
        self.sync_chrome(window, cx);
        let content = self.content(window, cx);
        let frame = if self.sidebar_visible && !narrow_sidebar {
            Resizable::new("main.sidebar-split", "Resize sidebar", sidebar_width)
                .first(cached_pane(&self.sidebar))
                .second(content)
                .first_limits(PaneLimits::new(px(SIDEBAR_MIN), px(SIDEBAR_MAX)))
                .second_limits(PaneLimits::new(px(CONTENT_MIN), px(100_000.)))
                .on_resize(move |width: &Pixels, _, cx| {
                    let width = f32::from(*width);
                    settings.update(cx, |store, cx| {
                        store.update(cx, |s| s.sidebar_width = width)
                    });
                })
                .into_any_element()
        } else {
            content
        };
        let peek = self.sidebar_peek_overlay(narrow_sidebar, sidebar_width, window, cx);
        let switcher_element = self.switcher.update(cx, |switcher, cx| {
            switcher.element(window, cx).into_any_element()
        });
        div()
            .key_context(actions::MAIN_WINDOW)
            .track_focus(&self.focus)
            .map(|root| Self::on_server_actions(root, cx))
            .map(|root| Self::on_team_actions(root, cx))
            .map(|root| Self::on_split_actions(root, cx))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| {
                if Self::narrow_sidebar(window) {
                    this.sidebar_drawer_open = !this.sidebar_drawer_open;
                } else {
                    this.sidebar_visible = !this.sidebar_visible;
                }
                // Clicking the toggle while peeking pins the sidebar.
                this.end_peek();
                cx.notify();
            }))
            .on_action(
                cx.listener(|this, _: &crate::profile::EditProfile, window, cx| {
                    this.edit_profile(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::profile::SetStatus, window, cx| {
                    this.account
                        .update(cx, |account, cx| account.open_status(window, cx))
                }),
            )
            .on_action(cx.listener(|this, _: &crate::chrome::PeekSidebar, _, cx| {
                this.peek_hover(PeekPart::Toggle, true, cx)
            }))
            .on_action(
                cx.listener(|this, _: &crate::chrome::UnpeekSidebar, _, cx| {
                    this.peek_hover(PeekPart::Toggle, false, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom(Some(ZOOM_STEP), cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom(Some(-ZOOM_STEP), cx)))
            .on_action(cx.listener(|this, _: &ResetZoom, _, cx| this.zoom(None, cx)))
            .on_action(
                cx.listener(|this, _: &crate::about::ShowAbout, window, cx| {
                    this.about.update(cx, |about, cx| about.open(window, cx));
                }),
            )
            .on_action(cx.listener(
                |this, _: &crate::messaging_help::ShowMessagingHelp, window, cx| {
                    this.messaging_help.update(cx, |help, cx| {
                        help.open(crate::messaging_help::Page::default(), window, cx)
                    });
                },
            ))
            .on_action(cx.listener(|this, _: &ShowShortcuts, window, cx| {
                this.open_settings(settings_pages::Section::Keyboard, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &HistoryBack, window, cx| this.go_history(-1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &HistoryForward, window, cx| this.go_history(1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &PreviousChannel, window, cx| {
                this.step_channel(Step::Previous, false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &NextChannel, window, cx| {
                this.step_channel(Step::Next, false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &PreviousUnreadChannel, window, cx| {
                this.step_unread(Step::Previous, window, cx)
            }))
            .on_action(cx.listener(|this, _: &NextUnreadChannel, window, cx| {
                this.step_unread(Step::Next, window, cx)
            }))
            // File > Upload files with focus outside both composers goes
            // to the channel's; each composer answers it first itself.
            .on_action(cx.listener(|this, _: &UploadFiles, window, cx| {
                this.channel
                    .update(cx, |view, cx| view.choose_files(window, cx))
            }))
            .on_action(cx.listener(|this, _: &UnreadsFilter, _, cx| {
                this.sidebar
                    .update(cx, |sidebar, cx| sidebar.toggle_unreads(cx))
            }))
            .on_action(cx.listener(|this, _: &MarkChannelRead, window, cx| {
                let triaging = this.triaging.is_some() && this.triaging == this.selected_channel;
                if this.mark_channel_read(cx) && triaging {
                    this.step_unread(Step::Next, window, cx);
                }
            }))
            .on_action(
                cx.listener(|this, _: &MarkAllRead, window, cx| this.ask_mark_all_read(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_settings(settings_pages::Section::General, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &crate::menu::SignOut, window, cx| this.sign_out(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &crate::menu::CheckForUpdates, window, cx| {
                    this.updater
                        .update(cx, |updater, cx| updater.check_now(window, cx))
                }),
            )
            .on_action(
                cx.listener(|this, _: &QuickSwitcher, window, cx| this.open_switcher(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleRightPane, _, cx| {
                this.right_pane_open = !this.right_pane_open;
                cx.notify();
            }))
            .on_action(
                cx.listener(|this, _: &ExpandRightPane, _, cx| this.toggle_right_pane_expanded(cx)),
            )
            // With focus outside the channel, as after a click on a header
            // button; the channel's own handler is the same.
            .on_action(cx.listener(|this, _: &ReactToLastMessage, _, cx| {
                this.channel
                    .update(cx, |channel, cx| channel.react_to_last_message(cx))
            }))
            .on_key_down(cx.listener(Self::type_to_composer))
            .on_action(cx.listener(|this, _: &ChannelInfo, _, cx| this.show_channel_info(cx)))
            .on_action(cx.listener(|_, _: &actions::CloseWindow, window, cx| {
                // Elsewhere the app-wide handler closes the window.
                if crate::close_hides(cx) {
                    crate::hide_for_close(cx);
                } else if crate::tray_up(cx) {
                    // As the window's close button does (#932).
                    crate::minimize_for_close(window, cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &OpenInNewWindow, window, cx| {
                this.open_in_new_window(window, cx)
            }))
            .on_action(cx.listener(|this, _: &RecentMentions, _, cx| this.show_mentions(cx)))
            .on_action(cx.listener(|this, _: &AllUnreads, _, cx| this.show_unreads(cx)))
            .on_action(cx.listener(|this, _: &SavedMessages, _, cx| this.show_saved(cx)))
            .on_action(
                cx.listener(|this, _: &DirectMessagesMenu, window, cx| {
                    this.new_message(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &BrowseChannels, window, cx| {
                    this.browse_channels(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &CreateChannel, window, cx| {
                this.open_create_channel(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &Search, window, cx| this.search("".into(), window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FocusSearch, window, cx| this.focus_search(window, cx)),
            )
            // From anywhere outside the channel view, such as the sidebar
            // or right after sign-in.
            .on_action(cx.listener(|this, _: &FocusComposer, window, cx| {
                this.focus_composer_in_pane(window, cx)
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .font_family(theme.fonts.body.clone())
            .type_style(style::UI, &theme)
            .color_emoji()
            // Signed in, the sidebar and the pane headers are the window's
            // top edge (spec §1); the sign-in card keeps a bar for the
            // window controls.
            .children(self.login.is_some().then(|| self.title_bar()))
            .children(announcement)
            .children(banner)
            .child(match &self.login {
                None if self.mfa_setup => self.mfa_setup_page(cx),
                None if self.terms.is_some() => self
                    .terms_page(cx)
                    .unwrap_or_else(|| div().into_any_element()),
                Some(login) => div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(login.clone())
                    .into_any_element(),
                // One selection root over the sidebar, channel and
                // right pane, so a drag can select text across messages and
                // Cmd/Ctrl+C copies it in reading order (PLAN §4.2).
                None => div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .relative()
                    .child(
                        selection_root("window.selection")
                            .flex()
                            .child(div().flex_1().min_w_0().h_full().child(frame)),
                    )
                    .children(peek)
                    .into_any_element(),
            })
            .child(self.right_drawer(window, cx))
            .child(self.sidebar_drawer(window, cx))
            .children(self.settings_overlay())
            .child(self.browse(window, cx))
            .child(self.team_dialogs(window, cx))
            .child(self.directory_dialogs(window, cx))
            .child(self.link_join_dialog(window, cx))
            .child(self.forward_dialog(window, cx))
            .child(self.flag_dialog(window, cx))
            .child(self.burn_dialog(window, cx))
            .child(self.mark_all_dialog(window, cx))
            .child(self.move_thread_dialog(window, cx))
            .child(self.interactive_dialog.clone())
            .child(switcher_element)
            .child(self.toasts.clone())
    }
}

/// `view` filling its pane, drawn again only when it changes: scrolling or
/// hovering the channel then leaves the sidebar's and the right pane's
/// layout and paint as they were. On the web every frame costs several times
/// what it does natively, and these panes were about a fifth of a scroll
/// frame. Theme and zoom changes refresh the window (`apply_theme`). The
/// split's second pane, Threads and Drafts are drawn this way too, so a
/// keystroke or scroll in one pane does not rebuild the others (#672). The
/// channel pane goes through [`channel_pane`].
pub(crate) fn cached_pane<V: Render>(view: &Entity<V>) -> gpui_kit::AnyElement {
    view.clone()
        .cached(gpui_kit::StyleRefinement::default().size_full())
        .into_any_element()
}

/// The channel view, cached like the other panes. Its messages are also a
/// cached view of their own ([`crate::channel::Transcript`]). Drawing the
/// pane every frame instead (#819) made typing on the web stall more often
/// on a Mac: about twice as many keys took over 100 ms to show (#818).
pub(crate) fn channel_pane(view: &Entity<ChannelView>) -> gpui_kit::AnyElement {
    cached_pane(view)
}

/// Opens or closes `handle` to match `wanted`, remembering in `shown`
/// whether this code opened it. Returns true when the drawer was dismissed
/// on its own (Escape, the backdrop) while still wanted, so the caller can
/// clear the state that wanted it.
fn sync_drawer(
    handle: &DrawerHandle,
    shown: &mut bool,
    wanted: bool,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> bool {
    if wanted && !*shown {
        handle.open(window, cx);
        *shown = true;
    } else if wanted && !handle.is_open() {
        *shown = false;
        return true;
    } else if !wanted && *shown {
        handle.close(window, cx);
        *shown = false;
    }
    false
}

/// Where downloads go: the chosen folder, else the system's Downloads
/// folder, else home, else the temporary folder.
pub(crate) fn download_folder(chosen: Option<std::path::PathBuf>) -> std::path::PathBuf {
    chosen
        .or_else(dirs::download_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(fallback_folder)
}

/// Opens a saved file in its app when it is a kind that only shows
/// content; anything else, such as a program or a script, is shown in its
/// folder for the user to decide (PLAN §4.6 Files).
pub(crate) fn open_download(path: &std::path::Path, cx: &mut gpui_kit::App) {
    if opens_safely(path) {
        cx.open_with_system(path);
    } else {
        cx.reveal_path(path);
    }
}

/// Whether a file of this kind is safe to open without asking.
fn opens_safely(path: &std::path::Path) -> bool {
    const SAFE: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "heic", "pdf", "txt", "md", "csv",
        "json", "log", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf",
        "mp3", "m4a", "wav", "ogg", "mp4", "mov", "webm", "zip",
    ];
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| SAFE.contains(&extension.to_ascii_lowercase().as_str()))
}

/// Where a download goes when the OS names no folder: the temporary folder
/// on the desktop. In the browser, which picks the folder itself, only the
/// file name is used.
fn fallback_folder() -> std::path::PathBuf {
    #[cfg(target_family = "wasm")]
    return std::path::PathBuf::new();
    #[cfg(not(target_family = "wasm"))]
    std::env::temp_dir()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ConnectionState, Seen, banner_text, opens_safely};

    #[test]
    fn announcements_keep_their_links_and_drop_other_markup() {
        let (plain, links) = super::announcement_text(
            "**Maintenance** tonight.\nSee the [status page](https://status.example.com) or https://example.com/notes.",
        );
        assert_eq!(
            plain,
            "Maintenance tonight. See the status page or https://example.com/notes."
        );
        let shown: Vec<_> = links
            .iter()
            .map(|(range, url)| (&plain[range.clone()], url.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("status page", "https://status.example.com"),
                ("https://example.com/notes", "https://example.com/notes"),
            ]
        );
    }

    #[test]
    fn the_banner_says_what_the_connection_is_doing() {
        let say = |state, queued| {
            banner_text(&state, queued).map(|(text, offline)| (text.to_string(), offline))
        };
        assert_eq!(say(ConnectionState::Online, 0), None);
        assert_eq!(
            say(ConnectionState::Online, 3),
            None,
            "nothing shows while online"
        );
        assert_eq!(
            say(ConnectionState::Reconnecting { attempt: 1 }, 0),
            Some(("Connection lost. Reconnecting…".into(), false))
        );
        assert_eq!(
            say(ConnectionState::Reconnecting { attempt: 4 }, 0),
            Some(("Connection lost. Reconnecting (attempt 4)…".into(), false))
        );
        let offline = "You're offline. Matty shows what it has and sends when you're back.";
        assert_eq!(
            say(ConnectionState::Offline, 0),
            Some((offline.into(), true)),
            "only the offline banner offers Retry now"
        );
        assert_eq!(
            say(ConnectionState::Offline, 1),
            Some((format!("{offline} 1 message waiting to send."), true))
        );
        assert_eq!(
            say(ConnectionState::Reconnecting { attempt: 2 }, 5).map(|(text, _)| text),
            Some("Connection lost. Reconnecting (attempt 2)… 5 messages waiting to send.".into())
        );
    }

    #[test]
    fn the_open_channel_counts_as_viewed_only_when_seen() {
        let seen = Seen {
            focused: true,
            channel_shown: true,
            covered: false,
            at_newest: true,
            unread: true,
            kept_unread: false,
        };
        assert!(seen.views(), "focused and at the newest post");
        assert!(
            !Seen {
                focused: false,
                ..seen
            }
            .views(),
            "unfocused"
        );
        assert!(
            !Seen {
                at_newest: false,
                ..seen
            }
            .views(),
            "scrolled up"
        );
        assert!(
            !Seen {
                covered: true,
                ..seen
            }
            .views(),
            "a drawer covers it"
        );
        assert!(
            !Seen {
                channel_shown: false,
                ..seen
            }
            .views(),
            "Threads is open"
        );
        assert!(
            !Seen {
                unread: false,
                ..seen
            }
            .views(),
            "nothing to view"
        );
        assert!(
            !Seen {
                kept_unread: true,
                ..seen
            }
            .views(),
            "marked unread and not left since"
        );
    }

    #[test]
    fn only_content_opens_without_asking() {
        assert!(opens_safely(Path::new("/d/menu.PNG")));
        assert!(opens_safely(Path::new("/d/notes (1).pdf")));
        assert!(!opens_safely(Path::new("/d/setup.exe")));
        assert!(!opens_safely(Path::new("/d/run.sh")));
        assert!(!opens_safely(Path::new("/d/Makefile")));
    }
}
