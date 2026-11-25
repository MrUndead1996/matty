//! The right pane (DESIGN.md §4): threads first, later search results,
//! saved, pinned, mentions and channel info. It shares the headers' 48px
//! height, separates from the channel with a hairline, and closes on
//! Escape.

mod schedule;
mod slash;

use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::input::{MoveDown, MoveUp};
use gpui_kit::{
    App, AppContext as _, ClipboardEntry, Context, Entity, EventEmitter, ExternalPaths,
    FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::actions::{self, CloseRightPane, UploadFiles};
use crate::attachments::{AttachmentStatus, PostFile, SendGate, UploadSource, UploadTray};
use crate::channel::{
    ChannelModel, Post, PostKind, PostStatus, delete_popup, edit_composer, plain_text,
    waiting_items, waiting_to_send,
};
use crate::channel_settings::ChannelField;
use crate::post_row::{self, PostHost, RowParts, post_message};
use crate::profile::{ProfileActions, UserProfile, profile_card, profile_pane};
use crate::settings::{ClockFormat, SettingsChanged, SettingsStore};
use crate::sidebar::{ChannelKind, Presence};
use crate::style::{self, Palette, TypeStyleExt as _, metrics, scaled};
use crate::t;
use crate::ui::{
    alert_dialog::{alert_dialog, alert_dialog_action, alert_dialog_cancel},
    attachment::Attachment,
    avatar::{Avatar, AvatarSize},
    badge::{Badge, BadgeVariant},
    button::{Button, ButtonSize, ButtonVariant},
    composer::{Composer, ComposerEvent, ComposerState, ComposerSuggestion},
    dialog::{DialogHandle, dialog_description, dialog_popup, dialog_title},
    emoji_picker::{EmojiPickerEvent, EmojiPickerState},
    input::{Input, InputEvent, InputState},
    lightbox::{LightboxImage, LightboxState, lightbox},
    menu::{Menu, MenuItem, MenuState},
    message::MessageHighlight,
    message_list::{MessageList, MessageListState},
    popover::popover,
    spinner::Spinner,
    theme::UiTheme,
};

/// The reply tray's upload ids start with this, so the window can tell
/// them from the channel tray's.
pub const UPLOAD_PREFIX: &str = "thread-upload";
/// Where the edit box's added files' upload ids start; under
/// [`UPLOAD_PREFIX`], so their progress comes to the pane.
const EDIT_UPLOAD_PREFIX: &str = "thread-upload-edit";

/// A thread: its root post and the replies loaded for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadModel {
    /// The thread's channel, where its reply draft belongs.
    pub channel_id: SharedString,
    pub channel_name: SharedString,
    /// The channel is a direct or group message: its name shows as a
    /// person's, without `#`.
    pub direct: bool,
    /// Why no reply can be posted (an archived channel, or a deactivated
    /// person's direct message), shown in place of the composer.
    pub closed: Option<SharedString>,
    pub root: Post,
    pub replies: Vec<Post>,
    pub following: bool,
    /// The thread's replies on the server, loaded or not.
    pub reply_count: usize,
    /// Older replies than the first in `replies` are on the server; the
    /// row above the replies pages them in (#122).
    pub older: bool,
    /// The last older page failed; that row offers Retry.
    pub failed_older: bool,
    /// A moderated channel took `add_reaction` from the user: no
    /// reacting in the thread either.
    pub no_reactions: bool,
}

impl ThreadModel {
    /// Where the thread is, as its header names it: `#channel`, or a
    /// direct or group message's people as they are.
    pub fn place(&self) -> SharedString {
        match self.channel_name.as_ref() {
            name if self.direct || name.contains(' ') => self.channel_name.clone(),
            name => format!("#{name}").into(),
        }
    }
}

/// A post listed outside its channel: saved, pinned or a mention.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedPost {
    pub channel_id: SharedString,
    pub channel_name: SharedString,
    pub post: Post,
}

impl ListedPost {
    /// The posts a listing shows, if `content` is one.
    pub fn of(content: &RightPaneContent) -> &[ListedPost] {
        match content {
            RightPaneContent::Pinned { posts, .. }
            | RightPaneContent::Saved(posts)
            | RightPaneContent::Mentions(posts)
            | RightPaneContent::Unreads(posts)
            | RightPaneContent::EditHistory(posts) => posts,
            _ => &[],
        }
    }
}

/// The kinds of file the Files lists filter by, as in Mattermost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileKind {
    All,
    Documents,
    Spreadsheets,
    Presentations,
    Code,
    Images,
    Audio,
    Video,
}

impl FileKind {
    const ALL: [Self; 8] = [
        Self::All,
        Self::Documents,
        Self::Spreadsheets,
        Self::Presentations,
        Self::Code,
        Self::Images,
        Self::Audio,
        Self::Video,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Documents => "documents",
            Self::Spreadsheets => "spreadsheets",
            Self::Presentations => "presentations",
            Self::Code => "code",
            Self::Images => "images",
            Self::Audio => "audio",
            Self::Video => "video",
        }
    }

    fn of_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    fn label(self) -> SharedString {
        match self {
            Self::All => t!("pane-file-kind-all"),
            Self::Documents => t!("pane-file-kind-documents"),
            Self::Spreadsheets => t!("pane-file-kind-spreadsheets"),
            Self::Presentations => t!("pane-file-kind-presentations"),
            Self::Code => t!("pane-file-kind-code"),
            Self::Images => t!("pane-file-kind-images"),
            Self::Audio => t!("pane-file-kind-audio"),
            Self::Video => t!("pane-file-kind-video"),
        }
    }

    /// Whether a file named `name` is of this kind, by its extension, with
    /// Mattermost's lists of extensions per kind.
    fn matches(self, name: &str) -> bool {
        let extension = std::path::Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let listed: &[&str] = match self {
            Self::All => return true,
            Self::Documents => &["doc", "docx", "odt", "pdf", "txt", "rtf", "md"],
            Self::Spreadsheets => &["xls", "xlsx", "ods", "csv"],
            Self::Presentations => &["ppt", "pptx", "odp", "key"],
            Self::Code => {
                return crate::file_preview::language(std::path::Path::new(name))
                    .is_some_and(|language| !language.is_empty() && language != "markdown");
            }
            Self::Images => &[
                "png", "jpg", "jpeg", "gif", "bmp", "webp", "svg", "heic", "tif", "tiff",
            ],
            Self::Audio => &["mp3", "m4a", "wav", "ogg", "flac", "aac"],
            Self::Video => &["mp4", "mov", "webm", "avi", "mkv", "m4v"],
        };
        listed.contains(&extension.as_str())
    }
}

/// When the mentions Recent mentions shows were posted, as the official
/// client's mention filters offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MentionDate {
    Any,
    Today,
    LastWeek,
}

impl MentionDate {
    const ALL: [Self; 3] = [Self::Any, Self::Today, Self::LastWeek];

    fn id(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Today => "today",
            Self::LastWeek => "week",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::Any => t!("pane-mentions-date-any"),
            Self::Today => t!("pane-mentions-date-today"),
            Self::LastWeek => t!("pane-mentions-date-week"),
        }
    }

    /// The earliest post time shown, in milliseconds, given `now` on the
    /// user's clock: today starts at local midnight, the week six days
    /// before it.
    fn since(self, now: &jiff::Zoned) -> Option<i64> {
        let days = match self {
            Self::Any => return None,
            Self::Today => 0,
            Self::LastWeek => 6,
        };
        let start = now.start_of_day().ok()?;
        let start = start.checked_sub(jiff::Span::new().days(days)).ok()?;
        Some(start.timestamp().as_millisecond())
    }
}

/// Why a post mentions the user, as the official client's mention filters
/// split them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MentionType {
    All,
    Direct,
    Group,
    Keyword,
}

impl MentionType {
    const ALL: [Self; 4] = [Self::All, Self::Direct, Self::Group, Self::Keyword];

    fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Direct => "direct",
            Self::Group => "group",
            Self::Keyword => "keyword",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::All => t!("pane-mentions-type-all"),
            Self::Direct => t!("pane-mentions-type-direct"),
            Self::Group => t!("pane-mentions-type-group"),
            Self::Keyword => t!("pane-mentions-type-keyword"),
        }
    }

    /// Why `post` mentions the user: their `@username` first, then
    /// `@channel`, `@all`, `@here` or one of their groups, else a keyword
    /// or their first name, which is all the server matches besides.
    fn of(post: &Post) -> Self {
        use matty_notify::mention::{has_word, without_code};
        let own = &post.own_mentions;
        let body = without_code(&post.body);
        if !own.username.is_empty() && has_word(&body, &format!("@{}", own.username)) {
            Self::Direct
        } else if ["@channel", "@all", "@here"]
            .into_iter()
            .any(|key| has_word(&body, key))
            || own
                .groups
                .iter()
                .any(|group| has_word(&body, &format!("@{group}")))
        {
            Self::Group
        } else {
            Self::Keyword
        }
    }
}

/// A file a search found (#207), with where and when it was posted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    pub file: crate::attachments::PostFile,
    pub channel_id: SharedString,
    pub channel_name: SharedString,
    pub post_id: SharedString,
    pub author: SharedString,
    pub day: SharedString,
}

/// A message search and what came back (PLAN §3 M1 "Search").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchModel {
    /// The files that matched, from the first page (#207).
    pub files: Vec<FoundFile>,
    pub query: SharedString,
    pub results: Vec<ListedPost>,
    /// True while sync runs the query.
    pub searching: bool,
    /// Another page of results may follow.
    pub more: bool,
    /// The next page is on its way.
    pub loading_more: bool,
    /// Whether the search covers every team, for someone on more than
    /// one; `None` leaves the choice out.
    pub all_teams: Option<bool>,
}

/// What search's `in:` and `from:` suggest: channels as (handle, shown
/// name) pairs, people as (handle, shown name, user id) for their picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchHints {
    pub channels: Vec<(SharedString, SharedString)>,
    pub people: Vec<(SharedString, SharedString, SharedString)>,
    /// Today in the user's time zone, for the dates `on:`, `before:` and
    /// `after:` suggest (#207).
    pub today: Option<jiff::civil::Date>,
}

/// One suggestion under the search field: what replaces the word being
/// typed, and how it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Suggestion {
    insert: SharedString,
    label: SharedString,
    detail: SharedString,
    /// The person a `from:` suggestion names, for their picture.
    user_id: Option<SharedString>,
}

/// Where the highlight lands after one arrow press among `count` rows:
/// down from nothing starts at the top, up from nothing at the bottom, and
/// both wrap around.
fn step(at: Option<usize>, count: usize, down: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (at, down) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => (at + count - 1) % count,
    })
}

/// At most this many suggestions show at once.
const SUGGESTIONS: usize = 6;

/// The date modifiers search takes, as the server reads them (#207).
const DATE_MODIFIERS: [&str; 3] = ["on:", "before:", "after:"];

/// The suggestions for a date modifier: today, yesterday and the five days
/// before, by name, each inserting the date as the server reads it
/// (`on:2026-11-05`). What was typed narrows them by name or by date.
/// A weekday's name in the user's language.
fn weekday(day: jiff::civil::Weekday) -> SharedString {
    use jiff::civil::Weekday::*;
    match day {
        Monday => t!("pane-weekday-monday"),
        Tuesday => t!("pane-weekday-tuesday"),
        Wednesday => t!("pane-weekday-wednesday"),
        Thursday => t!("pane-weekday-thursday"),
        Friday => t!("pane-weekday-friday"),
        Saturday => t!("pane-weekday-saturday"),
        Sunday => t!("pane-weekday-sunday"),
    }
}

fn date_suggestions(prefix: &str, typed: &str, today: jiff::civil::Date) -> Vec<Suggestion> {
    let typed = typed.to_lowercase();
    (0..7)
        .filter_map(|back| {
            let date = today.checked_sub(jiff::Span::new().days(back)).ok()?;
            let label = match back {
                0 => t!("pane-today").to_string(),
                1 => t!("pane-yesterday").to_string(),
                _ => weekday(date.weekday()).to_string(),
            };
            let iso = date.strftime("%Y-%m-%d").to_string();
            (iso.starts_with(&typed) || label.to_lowercase().starts_with(&typed)).then(|| {
                Suggestion {
                    insert: format!("{prefix}{iso}").into(),
                    label: label.into(),
                    detail: date.strftime("%B %-d").to_string().into(),
                    user_id: None,
                }
            })
        })
        .filter(|suggestion| suggestion.insert.as_ref() != format!("{prefix}{typed}"))
        .take(SUGGESTIONS)
        .collect()
}

/// The suggestions for `query`'s last word when it starts with `from:` or
/// `in:` (#129), or a date modifier (#207).
fn suggestions(query: &str, hints: &SearchHints) -> Vec<Suggestion> {
    if query.ends_with(char::is_whitespace) {
        return Vec::new();
    }
    let word = query.rsplit(char::is_whitespace).next().unwrap_or("");
    if let Some(today) = hints.today
        && let Some((prefix, typed)) = DATE_MODIFIERS
            .iter()
            .find_map(|prefix| Some((*prefix, word.strip_prefix(prefix)?)))
    {
        return date_suggestions(prefix, typed, today);
    }
    // `-from:` and `-in:` leave a person or a channel out, and suggest the
    // same names.
    let (minus, word) = match word.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", word),
    };
    let (prefix, typed, options): (_, _, Vec<_>) = if let Some(typed) = word.strip_prefix("from:") {
        (
            "from:",
            typed.trim_start_matches('@'),
            hints
                .people
                .iter()
                .map(|(handle, shown, id)| (handle, shown, Some(id)))
                .collect(),
        )
    } else if let Some(typed) = word.strip_prefix("in:") {
        (
            "in:",
            typed.trim_start_matches('~'),
            hints
                .channels
                .iter()
                .map(|(handle, shown)| (handle, shown, None))
                .collect(),
        )
    } else {
        return Vec::new();
    };
    let typed = typed.to_lowercase();
    options
        .into_iter()
        .filter(|(handle, shown, _)| {
            handle.to_lowercase().starts_with(&typed)
                || shown
                    .to_lowercase()
                    .split_whitespace()
                    .any(|part| part.starts_with(&typed))
        })
        .filter(|(handle, _, _)| handle.as_ref() != typed)
        .take(SUGGESTIONS)
        .map(|(handle, shown, user_id)| Suggestion {
            insert: format!("{minus}{prefix}{handle}").into(),
            label: shown.clone(),
            detail: if prefix == "from:" {
                format!("@{handle}").into()
            } else {
                format!("~{handle}").into()
            },
            user_id: user_id.cloned(),
        })
        .collect()
}

/// The name typed after `from:` in `query`'s last word, which the server
/// can suggest more people for than Matty has seen.
fn typed_author(query: &str) -> Option<&str> {
    if query.ends_with(char::is_whitespace) {
        return None;
    }
    let word = query.rsplit(char::is_whitespace).next()?;
    let word = word.strip_prefix('-').unwrap_or(word);
    Some(word.strip_prefix("from:")?.trim_start_matches('@'))
}

/// What the pane shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RightPaneContent {
    Thread(Box<ThreadModel>),
    ChannelInfo(ChannelModel),
    /// The current channel's files, newest first (#208); `None` while
    /// they load.
    ChannelFiles {
        channel_name: SharedString,
        files: Option<Vec<FoundFile>>,
    },
    /// The current channel's pinned posts, newest first.
    Pinned {
        channel_name: SharedString,
        posts: Vec<ListedPost>,
    },
    /// The user's saved posts across channels, newest first.
    Saved(Vec<ListedPost>),
    /// Posts that mention the user, newest first.
    Mentions(Vec<ListedPost>),
    /// The unread digest (#223): each unread channel's first unread
    /// posts, channel by channel.
    Unreads(Vec<ListedPost>),
    Search(SearchModel),
    /// Someone's profile (#212).
    Profile(UserProfile),
    /// One of the user's posts as it is now, then its earlier versions,
    /// newest first (#963).
    EditHistory(Vec<ListedPost>),
}

/// What the pane asks the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RightPaneEvent {
    /// See all on the thread's scheduled-messages note.
    OpenScheduled,
    /// Offline, the user asked for this action (as sync names it), which
    /// needs the server; nothing changed, and the window says so (#163).
    Offline(&'static str),
    Close,
    /// Expand in the header: the pane takes the channel's place, or goes
    /// back beside it.
    ToggleExpand,
    /// The user confirmed deleting their sent reply; the pane already
    /// dropped it.
    Delete(SharedString),
    /// "Remove from channel" on a member in the channel info (#208).
    RemoveMember {
        user_id: SharedString,
    },
    /// "Make channel admin" or "Remove channel admin" on a member (#208).
    SetChannelAdmin {
        user_id: SharedString,
        admin: bool,
    },
    /// The user submitted a message search; sync runs it and calls
    /// `set_search` with the results.
    Search(SharedString),
    /// The user asked for the search's next page.
    SearchMore,
    /// The user picked This team or All teams; `query` runs again.
    SearchScope {
        all: bool,
        query: SharedString,
    },
    /// The reply composer typed `@` and this much of a name; sync asks
    /// the server and [`RightPaneView::set_suggested`] takes the answer.
    SuggestPeople(SharedString),
    /// Asks the server for people on the team whose name starts with this,
    /// for search's `from:`.
    SuggestAuthors(SharedString),
    /// Message menu actions on a thread post, as in the channel (#213).
    CopyLink(SharedString),
    SetSaved {
        post: SharedString,
        saved: bool,
    },
    SetPinned {
        post: SharedString,
        pinned: bool,
    },
    Forward(SharedString),
    /// Mark the channel unread from this reply on.
    MarkUnread(SharedString),
    Remind {
        post: SharedString,
        at: crate::channel::RemindAt,
    },
    /// The user replied under `root`; the pane already shows the reply
    /// pending (PLAN §4.3).
    Reply {
        root: SharedString,
        text: SharedString,
        /// Tray ids of the reply's files, all uploaded.
        files: Vec<SharedString>,
        /// False when the user removed the link's preview while replying.
        unfurl: bool,
    },
    /// The user scheduled the reply composer's text and these uploads for
    /// `at` (ms since the epoch) under `root` in `channel` (#220); the
    /// composer is already clear.
    Schedule {
        channel: SharedString,
        root: SharedString,
        text: SharedString,
        files: Vec<SharedString>,
        at: i64,
    },
    /// A file went into the reply tray; sync uploads it to the thread's
    /// channel and reports back through `set_upload_status`.
    Upload {
        id: SharedString,
        name: SharedString,
        source: UploadSource,
    },
    /// A file left the reply tray; sync stops its upload.
    CancelUpload(SharedString),
    /// The user asked to upload a failed reply file again.
    RetryUpload(SharedString),
    /// The reply draft has this link; sync asks the server for its
    /// preview and calls `set_link_preview` (#188).
    PreviewLink(SharedString),
    /// The reply draft changed, after a pause in typing, on leaving the
    /// thread or on sending; sync stores it (#114).
    SaveDraft(crate::composer_draft::DraftSave),
    /// Retry a reply that failed; the pane shows it pending again.
    Retry(SharedString),
    /// The user edited a reply waiting to send; it goes with this text
    /// (#195).
    SaveEdit {
        post: SharedString,
        text: SharedString,
        /// The ids of the post's files it keeps, when the edit removed or
        /// added some.
        file_ids: Option<Vec<String>>,
        /// The upload ids of the files it adds.
        uploads: Vec<SharedString>,
    },
    /// The user discarded a reply the server never got; the row is
    /// already gone and sync drops it from the outbox (#195).
    Discard(SharedString),
    /// The user opened the thread under a listed root post.
    OpenThread(SharedString),
    /// The user went back from a thread to the listing it was opened from.
    Back,
    /// The user toggled following the thread under `root`.
    ToggleFollow {
        root: SharedString,
        following: bool,
    },
    /// The user acknowledged a post that asked for it, or took it back
    /// (#220).
    Acknowledge {
        post: SharedString,
        acknowledged: bool,
    },
    ToggleReaction {
        post: SharedString,
        emoji: SharedString,
    },
    /// Jump to `post` in `channel` from a listing.
    Jump {
        channel: SharedString,
        post: SharedString,
    },
    /// The user clicked a file on a post; sync opens or downloads it.
    OpenFile(SharedString),
    /// The user asked for a file's public link, to copy.
    CopyPublicLink(SharedString),
    /// The lightbox opened on these image files; the window hands their
    /// full size back through `set_full_image`.
    ViewImages(Vec<SharedString>),
    /// The channel info pane asked for the pinned listing.
    OpenPinned,
    /// "View edit history" on one of the user's edited posts (#963).
    OpenEditHistory(SharedString),
    /// "Restore" on an earlier version in the edit history (#963).
    RestoreVersion {
        post: SharedString,
        text: SharedString,
    },
    /// "Files" in the channel info (#208).
    OpenChannelFiles,
    /// "Copy link" in the channel info: the channel's address.
    CopyChannelLink(SharedString),
    /// "Notifications" in the channel info: the channel's preferences.
    OpenChannelNotifications,
    /// "Add members" in the channel info (#208).
    AddMembers,
    /// "Add a channel purpose" or "Add a channel header" in the channel
    /// info, where it has none.
    EditChannel(crate::channel_settings::ChannelField),
    /// Unarchive on an archived channel's info.
    Unarchive,
    /// The user clicked a link or an entity chip in a message (#103).
    /// A slash command in the reply composer needs the server or the
    /// window (#210).
    Slash(crate::slash::Request),
    OpenLink(SharedString),
    /// Open a post the client can't draw in the browser.
    OpenInBrowser(SharedString),
    /// Reveal, burn now, or drop a burn-on-read post.
    Burn(crate::burn::BurnRequest),
    /// View profile on a member's profile card; the window shows it here.
    ViewProfile(UserProfile),
    /// A profile card opened: load the person's custom attributes.
    ProfileShown(SharedString),
    /// "Add to channel" on a profile card or the profile pane (#212).
    AddToChannel(UserProfile),
    /// Message on a member's profile card.
    OpenDirect {
        user_id: SharedString,
        username: SharedString,
        display_name: SharedString,
    },
    /// Mention on a member's profile card; the window puts `@username `
    /// in the channel composer.
    Mention(SharedString),
    /// The info pane starred or unstarred the channel; it already shows it.
    ToggleFavorite {
        channel: SharedString,
        favorite: bool,
    },
    /// The info pane muted or unmuted the channel; it already shows it.
    ToggleMute {
        channel: SharedString,
        muted: bool,
    },
    /// The user confirmed leaving the channel.
    Leave(SharedString),
    /// The pane lists only the loaded profiles; sync fetches the rest.
    LoadMembers(SharedString),
    /// The thread transcript reached its oldest loaded reply under `root`;
    /// sync pages in the replies before it (#122).
    LoadOlderReplies(SharedString),
    /// "Open in new window" on the thread under `root` (#222).
    PopOut(SharedString),
    /// A button pressed or a menu option picked on an attachment in the
    /// thread (#211); sync runs it as it does from the channel.
    PostAction(crate::interactive::ActionChoice),
    /// Take the link preview off the user's own post.
    RemoveLinkPreview(SharedString),
    /// The user dismissed an ephemeral reply; the pane already dropped it.
    DismissEphemeral(SharedString),
}

/// Rows of the thread transcript before the replies: the root, the
/// replies divider, and the row that pages in older replies (#122).
const THREAD_HEAD: usize = 3;

/// What a lightbox image is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum LightboxItem {
    /// A file on the post, by id.
    File(SharedString),
    /// An image the message links to, by URL.
    Link(SharedString),
}

pub struct RightPaneView {
    /// Its part in the window's chrome (`crate::chrome`).
    chrome: crate::chrome::PaneChrome,
    /// `style::composer_cap` as of the last render.
    composer_cap: gpui_kit::Pixels,
    content: Option<RightPaneContent>,
    /// Redraws revealed burn-on-read posts' countdowns.
    burn_ticker: crate::burn::Ticker,
    list: Entity<MessageListState>,
    composer: Entity<ComposerState>,
    /// The formatting row's text style menu over `composer`.
    heading_menu: Entity<MenuState>,
    focus: FocusHandle,
    /// Focus of the thread transcript while a row is keyboard-selected.
    thread_focus: FocusHandle,
    /// The keyboard-selected row of the thread transcript (PLAN §4.2).
    selection: Option<usize>,
    /// An older page of the thread's replies is on its way (#122).
    loading_older: bool,
    /// The shared right-click menu over thread rows.
    menu: Entity<MenuState>,
    /// The current user's display name, for optimistic rows.
    me: SharedString,
    /// The current user's username once the server named them, so the
    /// member list leaves their own row alone.
    me_username: SharedString,
    /// People the thread's authors are looked up in for their presence
    /// dots (#135); the window keeps it in step with the channel's.
    profiles: Vec<UserProfile>,
    /// What the server said about names typed after `@` in a reply.
    people: crate::channel::PeopleAsk,
    /// The server's people for the name typed after search's `from:`.
    authors: crate::channel::PeopleAsk,
    /// The channels `~` can complete in a reply.
    directory: std::sync::Arc<[crate::sidebar::ChannelRow]>,
    /// Who is typing a reply in the thread (#137).
    typing: Vec<SharedString>,
    draft_len: usize,
    /// Whether the reply's preview shows above its composer (#906).
    previewing: bool,
    /// Which thread's draft the composer holds, and what was saved of it.
    draft: crate::composer_draft::ComposerDraft,
    _draft_task: Option<gpui_kit::Task<()>>,
    /// This pane's window, to put a thread's draft in the composer once the
    /// pane switches threads.
    window: gpui_kit::AnyWindowHandle,
    /// The preview above the reply composer (#188).
    link: crate::draft_link::DraftLink,
    /// Files waiting to go with the reply, and a reply waiting on them.
    tray: UploadTray,
    _link_task: Option<gpui_kit::Task<()>>,
    pending_seq: usize,
    /// The search field at the top of the Search listing.
    search: Entity<InputState>,
    /// Channel info's member search, and the channel it was typed for:
    /// another channel's list shows unfiltered.
    member_filter: Entity<InputState>,
    member_filter_channel: SharedString,
    /// The channel whose member list shows each person's role menu, after
    /// Manage in Channel info, as Mattermost's members pane has it.
    managing_members: Option<SharedString>,
    /// The listing a thread was opened from, by its root, for the thread
    /// header's Back button, as in Mattermost.
    back: Option<(SharedString, RightPaneContent)>,
    /// The saved, pinned or mentions listing has yet to come from sync.
    loading: bool,
    /// The reply box takes the caret once the thread is on screen: a thread
    /// opened to reply arrives from sync after the pane opens.
    focus_reply: bool,
    /// What `from:` and `in:` can suggest, and what they suggest now.
    hints: SearchHints,
    /// The search shows its Files tab, not its Messages one (#207).
    search_files_tab: bool,
    /// Which kinds of file the Files lists show (#1006).
    file_kind: Entity<crate::ui::select::SelectState>,
    /// When the mentions Recent mentions shows were posted.
    mention_date: Entity<crate::ui::select::SelectState>,
    /// Why the mentions Recent mentions shows mention the user.
    mention_type: Entity<crate::ui::select::SelectState>,
    suggestions: Vec<Suggestion>,
    /// The suggestion the arrow keys point at, which Enter picks.
    suggestion_at: Option<usize>,
    /// The image viewer over a post's images.
    lightbox: Entity<LightboxState>,
    lightbox_handle: DialogHandle,
    /// What each lightbox image is: a file id to download, or the URL of
    /// an image the message links to (#683).
    lightbox_items: Vec<LightboxItem>,
    /// The "Leave channel?" confirmation.
    leave: DialogHandle,
    /// The connection is down, so pending replies wait for it (#195).
    away: bool,
    /// The banner says the user is offline: actions that need the server
    /// are refused before the pane changes, and empty listings say why
    /// (#163).
    offline: bool,
    /// The reply being edited in place, waiting to send (#195).
    editing: Option<ReplyEdit>,
    /// "Discard this message?" and the reply it is about.
    discard: DialogHandle,
    discarding: Option<SharedString>,
    /// The reply a notification opened the thread at, tinted for a few
    /// seconds as the channel tints a permalink's post (#141).
    permalink: Option<SharedString>,
    _permalink_task: Option<gpui_kit::Task<()>>,
    /// A jump waiting for its thread to arrive: the root and the post.
    pending_jump: Option<(SharedString, SharedString)>,
    /// The pane is a pop-out window's whole content (#222): its header
    /// offers neither Expand nor another window.
    popped_out: bool,
    /// The pane shows in the channel's place; its header offers Collapse.
    expanded: bool,
    /// The menus on the thread's attachments (#211).
    action_menus: std::rc::Rc<std::cell::RefCell<crate::interactive::Menus>>,
    /// Slash commands typed in the reply composer (#210).
    slash: crate::slash::Slash,
    /// Picks a custom time for "Schedule message" (#220).
    schedule_dialog: Entity<crate::scheduled::ScheduleDialog>,
    /// Picks the time for "Remind me → Custom…" (#1021).
    remind_dialog: Entity<crate::scheduled::ScheduleDialog>,
    /// The reply the reminder dialog is for.
    remind_post: Option<SharedString>,
    /// Where Ctrl+Up has got to in the sent messages (#1023).
    sent: crate::composer_history::Browse,
    /// The full emoji picker, on the reply composer's emoji button, for the
    /// reply or for a reaction, as in the channel (#679).
    picker: Entity<EmojiPickerState>,
    /// The picker's GIFs tab, when the server offers GIFs (#958).
    gifs: Entity<crate::gifs::ComposerGifs>,
    picker_open: bool,
    /// Where a post's reaction picker opened, beside the button that asked;
    /// `None` opens it at the composer's emoji button.
    /// The picker is open for the edit box, not to react.
    picker_edits: bool,
    picker_at: Option<gpui_kit::Point<gpui_kit::Pixels>>,
    /// The post and press that last closed the reaction picker from outside.
    picker_closed_by: Option<(SharedString, gpui_kit::Point<gpui_kit::Pixels>)>,
    /// The post the picker reacts to; `None` types into the reply.
    picker_target: Option<SharedString>,
    _subscriptions: Vec<gpui_kit::Subscription>,
}

/// A reply open in its in-place editor.
struct ReplyEdit {
    post: SharedString,
    composer: Entity<ComposerState>,
    heading: Entity<MenuState>,
    /// Files taken off the reply, which go when the edit is saved.
    removed: Vec<SharedString>,
    /// Files added to the reply, uploading until the edit is saved.
    added: UploadTray,
    _subscription: gpui_kit::Subscription,
}

impl EventEmitter<RightPaneEvent> for RightPaneView {}

impl Focusable for RightPaneView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PostHost for RightPaneView {
    const PREFIX: &'static str = "thread";

    fn retry_post(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.retry(id, cx);
    }

    fn discard_post(&mut self, id: SharedString, _: &mut Window, cx: &mut Context<Self>) {
        let ephemeral = self
            .thread_post(&id)
            .is_some_and(|post| post.status == PostStatus::Ephemeral);
        if ephemeral {
            self.dismiss(id, cx);
        } else {
            self.discard(id, cx);
        }
    }

    fn react_to(&mut self, id: SharedString, emoji: SharedString, cx: &mut Context<Self>) {
        self.toggle_reaction(id, emoji, cx);
    }

    fn may_react(&self) -> bool {
        match &self.content {
            Some(RightPaneContent::Thread(thread)) => !thread.no_reactions,
            _ => true,
        }
    }

    fn pick_reaction(
        &mut self,
        id: SharedString,
        at: Option<gpui_kit::Point<gpui_kit::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        if crate::post_row::closed_by_press(self.picker_closed_by.take(), &id, at) {
            return;
        }
        if self.picker_open && self.picker_target.as_ref() == Some(&id) {
            self.picker_open = false;
            self.picker_target = None;
            self.picker_at = None;
            cx.notify();
            return;
        }
        self.open_picker(Some(id), cx);
        self.picker_at = at;
    }

    fn pick_edit_emoji(
        &mut self,
        id: SharedString,
        at: Option<gpui_kit::Point<gpui_kit::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let edits = !(self.picker_open && self.picker_target.as_ref() == Some(&id));
        self.pick_reaction(id, at, cx);
        self.picker_edits = edits && self.picker_open;
    }

    fn post_menu_open(&self, cx: &App) -> bool {
        // A post's reaction picker counts too: its button's tooltip would
        // sit over it.
        self.menu.read(cx).is_open() || (self.picker_open && self.picker_at.is_some())
    }

    fn open_post_menu_at(
        &mut self,
        post: &Post,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reply = match self.content.as_ref() {
            Some(RightPaneContent::Thread(thread)) => thread.root.id != post.id,
            _ => false,
        };
        let items = Self::thread_items_for(
            &cx.entity().downgrade(),
            post,
            self.away,
            reply,
            self.may_react(),
            self.may_quote(),
            crate::priority::Features::read(cx),
        );
        self.open_menu(items, at, window, cx);
    }

    fn open_post_link(&mut self, url: SharedString, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::OpenLink(url));
    }

    fn open_link_menu(
        &mut self,
        id: SharedString,
        url: SharedString,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(post) = self.thread_post(&id).cloned() else {
            return;
        };
        let reply = match self.content.as_ref() {
            Some(RightPaneContent::Thread(thread)) => thread.root.id != post.id,
            _ => false,
        };
        let view = cx.entity().downgrade();
        let mut items = crate::post_row::link_items(&view, &url);
        items.extend(Self::thread_items_for(
            &view,
            &post,
            self.away,
            reply,
            self.may_react(),
            self.may_quote(),
            crate::priority::Features::read(cx),
        ));
        self.select_post(&id, window, cx);
        self.open_menu(items, at, window, cx);
    }

    fn open_post_file(&mut self, file: SharedString, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::OpenFile(file));
    }

    fn copy_post_file_link(&mut self, file: SharedString, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::CopyPublicLink(file));
    }

    fn open_file_menu(
        &mut self,
        id: SharedString,
        file: SharedString,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(post) = self.thread_post(&id).cloned() else {
            return;
        };
        let reply = match self.content.as_ref() {
            Some(RightPaneContent::Thread(thread)) => thread.root.id != post.id,
            _ => false,
        };
        let view = cx.entity().downgrade();
        let mut items = crate::post_row::file_items(&view, &file, &post.files, cx);
        items.extend(Self::thread_items_for(
            &view,
            &post,
            self.away,
            reply,
            self.may_react(),
            self.may_quote(),
            crate::priority::Features::read(cx),
        ));
        self.select_post(&id, window, cx);
        self.open_menu(items, at, window, cx);
    }

    fn open_in_browser(&mut self, post: SharedString, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::OpenInBrowser(post));
    }

    fn reveal_post(&mut self, id: SharedString, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::Burn(crate::burn::BurnRequest::Reveal(id)));
    }

    fn burn_post_now(&mut self, post: SharedString, mine: bool, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::Burn(crate::burn::BurnRequest::Now {
            post,
            mine,
        }));
    }

    fn open_post_image(
        &mut self,
        post: &Post,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_lightbox(post, index, window, cx);
    }

    fn open_linked_post_image(
        &mut self,
        post: &Post,
        url: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_linked_image(post, url, window, cx);
    }

    fn acknowledge_post(&mut self, post: SharedString, acknowledged: bool, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::Acknowledge { post, acknowledged });
    }

    fn remove_link_preview(&mut self, post: SharedString, cx: &mut Context<Self>) {
        let key = "remove link preview"; // i18n-ignore: an offline key
        if !self.refused_offline(key, cx) {
            cx.emit(RightPaneEvent::RemoveLinkPreview(post));
        }
    }

    fn run_post_action(
        &mut self,
        choice: crate::interactive::ActionChoice,
        cx: &mut Context<Self>,
    ) {
        self.run_action(choice, cx);
    }

    fn jump_to_post(&mut self, channel: SharedString, post: SharedString, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::Jump { channel, post });
    }

    fn collapse_post_previews(
        &mut self,
        post: SharedString,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) {
        // Remembered with the channel's choice for the same post; the pane
        // remeasures on the settings change.
        let store = SettingsStore::global(cx);
        if store.read(cx).get().previews_collapsed(&post) != collapsed {
            store.update(cx, |store, cx| {
                store.update(cx, |settings| settings.choose_previews(&post, collapsed))
            });
        }
    }

    fn cancel_post_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_edit(window, cx);
    }

    fn save_post_edit(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.save_edit(text, window, cx);
    }

    fn remove_edit_file(&mut self, file: SharedString, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_mut() else {
            return;
        };
        if editing
            .added
            .uploads()
            .iter()
            .any(|upload| upload.id == file)
        {
            editing.added.remove(&file);
            cx.emit(RightPaneEvent::CancelUpload(file));
        } else {
            editing.removed.push(file);
        }
        self.list.update(cx, |list, cx| list.remeasure(cx));
        cx.notify();
    }

    fn open_edit_history(&mut self, id: SharedString, cx: &mut Context<Self>) {
        cx.emit(RightPaneEvent::OpenEditHistory(id));
    }

    fn attach_edit_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::attachments::pick_files(window, cx, |this: &mut Self, files, cx| {
            this.add_edit_sources(files, cx)
        });
    }

    fn retry_edit_upload(&mut self, file: SharedString, cx: &mut Context<Self>) {
        if let Some(editing) = self.editing.as_mut()
            && editing
                .added
                .uploads()
                .iter()
                .any(|upload| upload.id == file)
        {
            editing
                .added
                .set_status(&file, AttachmentStatus::Uploading(0.));
            cx.emit(RightPaneEvent::RetryUpload(file));
            cx.notify();
        }
    }
}

impl RightPaneView {
    /// Whether a post can be quoted into the reply box: a thread whose
    /// reply box is open.
    fn may_quote(&self) -> bool {
        matches!(&self.content, Some(RightPaneContent::Thread(thread)) if thread.closed.is_none())
    }

    /// Quote: the post's Markdown, quoted, at the end of the reply box.
    fn quote(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(body) = self.thread_post(id).map(|post| post.body.clone()) else {
            return;
        };
        self.composer.update(cx, |composer, cx| {
            let existing = composer.value(cx).to_string();
            let end = existing.len();
            composer.set_selection(end..end, cx);
            composer.insert(crate::channel::quoted(&existing, &body), window, cx);
            composer.focus(window, cx);
        });
    }

    pub fn new(me: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.subscribe(
            &SettingsStore::global(cx),
            |this, store, _: &SettingsChanged, cx| {
                let send_on = store.read(cx).get().send_on;
                crate::channel::follow_send_key(&this.composer, send_on, cx);
                this.list.update(cx, |list, cx| list.remeasure(cx));
                cx.notify();
            },
        )
        .detach();
        let send_on = SettingsStore::global(cx).read(cx).get().send_on;
        let list = cx.new(|cx| MessageListState::new(0, cx));
        let keys = cx.weak_entity();
        let paste = cx.weak_entity();
        let composer = cx.new(|cx| {
            let mut state = ComposerState::new(6, window, cx);
            state.set_placeholder(t!("pane-reply-placeholder"), window, cx);
            state.set_triggers(['@', '~', ':', '/'], cx);
            state.set_submit_on_enter(send_on.submits_on_enter(""));
            // Ctrl+Enter (Cmd+Enter on macOS) always sends; see ChannelView.
            state.set_on_key(move |keystroke, window, cx| {
                if let Some(composer) = keys.upgrade().map(|view| view.read(cx).composer.clone())
                    && crate::channel::apply_format(&composer, keystroke, window, cx)
                {
                    return true;
                }
                // Ctrl+Shift+Tab is Previous server.
                if keystroke.key == "tab"
                    && keystroke.modifiers.shift
                    && !keystroke.modifiers.control
                {
                    // Shift+Tab leaves the composer for keyboard selection of
                    // the thread's rows, as in the channel (PLAN §4.2).
                    return keys
                        .update(cx, |this, cx| {
                            this.select_newest(window, cx);
                            true
                        })
                        .unwrap_or(false);
                }
                if let Some(older) = crate::composer_history::direction(keystroke) {
                    // The key arrives from inside the composer's own update,
                    // so the composer changes once it has let go.
                    return keys
                        .update(cx, |this, cx| {
                            if !this.sent.claims(this.draft_len == 0) {
                                return false;
                            }
                            let view = cx.weak_entity();
                            window.defer(cx, move |window, cx| {
                                view.update(cx, |this, cx| this.browse_history(older, window, cx))
                                    .ok();
                            });
                            true
                        })
                        .unwrap_or(false);
                }
                if keystroke.key != "enter"
                    || !(keystroke.modifiers.control || keystroke.modifiers.platform)
                {
                    return false;
                }
                keys.update(cx, |this, cx| {
                    let text = this.composer.read(cx).value(cx);
                    this.reply(text, window, cx);
                    true
                })
                .unwrap_or(false)
            });
            // Images and files on the clipboard go to the tray, and a web
            // address over selected text links it, as in the channel
            // composer.
            state.set_on_paste(move |item, window, cx| {
                if let Some(composer) = paste.upgrade().map(|view| view.read(cx).composer.clone())
                    && crate::channel::format_bar::paste_link_over_selection(
                        &composer, item, window, cx,
                    )
                {
                    return true;
                }
                let sources: Vec<UploadSource> = item
                    .entries()
                    .iter()
                    .flat_map(|entry| match entry {
                        ClipboardEntry::Image(image) => {
                            vec![UploadSource::Image(std::sync::Arc::new(image.clone()))]
                        }
                        ClipboardEntry::ExternalPaths(paths) => paths
                            .paths()
                            .iter()
                            .cloned()
                            .map(UploadSource::Path)
                            .collect(),
                        ClipboardEntry::String(_) => vec![],
                    })
                    .collect();
                if sources.is_empty() {
                    return false;
                }
                paste
                    .update(cx, |this, cx| this.add_sources(sources, cx))
                    .is_ok()
            });
            state
        });
        crate::updater::watch_composer(&composer, cx);
        #[cfg(not(target_family = "wasm"))]
        crate::spelling::check(&composer, cx);
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("pane-search-placeholder")));
        let member_filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("pane-search-members")));
        let (schedule_dialog, scheduling) = schedule::schedule_dialog(window, cx);
        let (remind_dialog, reminding) = schedule::remind_dialog(window, cx);
        let composer_input = composer.read(cx).input().clone();
        let picker = cx.new(|cx| EmojiPickerState::new(crate::emoji::categories(), window, cx));
        let gifs = cx.new(|cx| crate::gifs::ComposerGifs::new(window, cx));
        let file_kind = cx.new(|cx| {
            let mut state = crate::ui::select::SelectState::new(
                FileKind::ALL
                    .map(|kind| crate::ui::select::SelectItem::new(kind.id(), kind.label())),
                window,
                cx,
            );
            state.set_value(Some(FileKind::All.id().into()), window, cx);
            state
        });
        let mention_date = cx.new(|cx| {
            let mut state = crate::ui::select::SelectState::new(
                MentionDate::ALL
                    .map(|date| crate::ui::select::SelectItem::new(date.id(), date.label())),
                window,
                cx,
            );
            state.set_value(Some(MentionDate::Any.id().into()), window, cx);
            state
        });
        let mention_type = cx.new(|cx| {
            let mut state = crate::ui::select::SelectState::new(
                MentionType::ALL
                    .map(|kind| crate::ui::select::SelectItem::new(kind.id(), kind.label())),
                window,
                cx,
            );
            state.set_value(Some(MentionType::All.id().into()), window, cx);
            state
        });
        let subscriptions = vec![
            cx.subscribe(&member_filter, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(RightPaneContent::ChannelInfo(channel)) = &this.content {
                        this.member_filter_channel = channel.id.clone();
                    }
                    cx.notify();
                }
            }),
            cx.subscribe(
                &file_kind,
                |_, _, _: &crate::ui::select::SelectEvent, cx| cx.notify(),
            ),
            cx.subscribe(
                &mention_date,
                |_, _, _: &crate::ui::select::SelectEvent, cx| cx.notify(),
            ),
            cx.subscribe(
                &mention_type,
                |_, _, _: &crate::ui::select::SelectEvent, cx| cx.notify(),
            ),
            cx.subscribe_in(
                &picker,
                window,
                |this, _, event: &EmojiPickerEvent, window, cx| match event {
                    EmojiPickerEvent::Pick(name) => this.pick_emoji(name.clone(), window, cx),
                    EmojiPickerEvent::Cancel => this.close_picker(window, cx),
                    EmojiPickerEvent::SkinTone(tone) => crate::emoji::save_skin_tone(*tone, cx),
                },
            ),
            cx.subscribe_in(
                &gifs,
                window,
                |this, _, event: &crate::gifs::ComposerGifsEvent, window, cx| match event {
                    crate::gifs::ComposerGifsEvent::Pick(markdown) => {
                        this.composer.update(cx, |composer, cx| {
                            composer.insert(format!("{markdown} "), window, cx);
                        });
                        this.close_picker(window, cx);
                    }
                    crate::gifs::ComposerGifsEvent::Cancel => this.close_picker(window, cx),
                },
            ),
            // Typed or set (a draft, a send, a cleared command): the slash
            // command line's suggestions follow the text.
            cx.observe(&composer_input, |this, input, cx| {
                let text = input.read(cx).value().to_string();
                this.slash_line(&text, cx);
            }),
            scheduling,
            reminding,
            cx.subscribe_in(
                &composer,
                window,
                |this, composer, event: &ComposerEvent, window, cx| match event {
                    ComposerEvent::Change => {
                        let send_on = SettingsStore::global(cx).read(cx).get().send_on;
                        crate::channel::follow_send_key(composer, send_on, cx);
                        let text = composer.read(cx).value(cx);
                        this.draft_len = text.chars().count();
                        this.sent.edited(&text);
                        this.draft_changed(&text, cx);
                        this.slash.edited(&text);
                        // A restored draft is not the user typing.
                        if !this.draft.is_saved(&text) {
                            this.schedule_draft_save(cx);
                        }
                        cx.notify();
                    }
                    ComposerEvent::Submit(text) => this.reply(text.clone(), window, cx),
                    ComposerEvent::Autocomplete {
                        trigger: '/',
                        query,
                    } => this.slash_typing(query, cx),
                    ComposerEvent::AutocompleteClosed => this.slash.closed(),
                    ComposerEvent::Autocomplete { trigger, query } => {
                        this.slash.closed();
                        if let Some(term) = this.people.ask(*trigger, query) {
                            cx.emit(RightPaneEvent::SuggestPeople(term.into()));
                        }
                        let suggestions = this.reply_suggestions(*trigger, query, cx);
                        composer
                            .update(cx, |composer, cx| composer.set_suggestions(suggestions, cx));
                    }
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &search,
                window,
                |this, input, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => {
                        if let Some(pick) =
                            this.suggestion_at.and_then(|at| this.suggestions.get(at))
                        {
                            let insert = pick.insert.clone();
                            this.accept_suggestion(insert, window, cx);
                            return;
                        }
                        this.suggestions.clear();
                        this.submit_search(cx);
                    }
                    InputEvent::Change => {
                        let query = input.read(cx).value().to_string();
                        let term =
                            typed_author(&query).and_then(|typed| this.authors.ask('@', typed));
                        if let Some(term) = term {
                            cx.emit(RightPaneEvent::SuggestAuthors(term.into()));
                        }
                        this.suggestions = suggestions(&query, &this.hints);
                        this.suggestion_at = None;
                        cx.notify();
                    }
                    _ => {}
                },
            ),
        ];
        Self {
            chrome: Default::default(),
            burn_ticker: Default::default(),
            expanded: false,
            composer_cap: px(320.),
            content: None,
            list,
            heading_menu: crate::channel::format_bar::heading_menu(&composer, cx),
            composer,
            focus: cx.focus_handle(),
            thread_focus: cx.focus_handle(),
            selection: None,
            loading_older: false,
            menu: cx.new(|cx| MenuState::new([], cx)),
            me: me.into(),
            me_username: SharedString::default(),
            profiles: Vec::new(),
            people: crate::channel::PeopleAsk::default(),
            authors: crate::channel::PeopleAsk::default(),
            directory: std::sync::Arc::default(),
            typing: Vec::new(),
            draft_len: 0,
            previewing: false,
            draft: Default::default(),
            _draft_task: None,
            window: window.window_handle(),
            link: Default::default(),
            tray: UploadTray::new(UPLOAD_PREFIX),
            _link_task: None,
            pending_seq: 0,
            search,
            member_filter,
            member_filter_channel: SharedString::default(),
            managing_members: None,
            back: None,
            loading: false,
            focus_reply: false,
            hints: SearchHints::default(),
            search_files_tab: false,
            file_kind,
            mention_date,
            mention_type,
            suggestions: Vec::new(),
            suggestion_at: None,
            lightbox: cx.new(|_| LightboxState::new([])),
            lightbox_handle: DialogHandle::new(false),
            lightbox_items: Vec::new(),
            leave: DialogHandle::new(false),
            away: crate::preview::connection() != crate::main_window::ConnectionState::Online,
            offline: crate::preview::connection() == crate::main_window::ConnectionState::Offline,
            editing: None,
            discard: DialogHandle::new(false),
            discarding: None,
            permalink: None,
            popped_out: false,
            action_menus: Default::default(),
            slash: Default::default(),
            schedule_dialog,
            remind_dialog,
            remind_post: None,
            sent: Default::default(),
            picker,
            gifs,
            picker_open: false,
            picker_at: None,
            picker_edits: false,
            picker_closed_by: None,
            picker_target: None,
            _permalink_task: None,
            pending_jump: None,
            _subscriptions: subscriptions,
        }
    }

    fn mutate_info(&mut self, change: impl FnOnce(&mut ChannelModel), cx: &mut Context<Self>) {
        if let Some(RightPaneContent::ChannelInfo(channel)) = self.content.as_mut() {
            change(channel);
            cx.notify();
        }
    }

    /// Opens the lightbox over `post`'s images at image `index`: its image
    /// files first, then the images its message links to, as the channel
    /// does.
    fn open_lightbox(
        &mut self,
        post: &Post,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut caption = Self::caption(post, cx);
        // A thread's images say where they were shared, as the channel's
        // do; a direct or group message's name is only the people in it.
        if let Some(RightPaneContent::Thread(thread)) = self.content.as_ref()
            && !thread.direct
        {
            caption = format!(
                "{caption} · {}",
                t!(
                    "lightbox-shared-in",
                    channel = thread.channel_name.to_string()
                )
            )
            .into();
        }
        let mut items = Vec::new();
        let mut images = Self::file_images(&post.files, &caption, &mut items);
        for embed in &post.embeds {
            if let crate::embeds::Embed::Image(image) = embed
                && let Some(loaded) = &image.loaded
            {
                items.push(LightboxItem::Link(image.url.clone()));
                images.push(
                    LightboxImage::new(
                        crate::decoded_images::source(loaded, crate::decoded_images::Fit::Full),
                        crate::embeds::image_name(&image.url),
                    )
                    .dimensions(image.width, image.height)
                    .caption(caption.clone()),
                );
            }
        }
        self.show_images(items, images, index, window, cx);
    }

    /// Opens the lightbox at the image `url` that `post` links to; one
    /// still loading opens in the browser.
    fn open_linked_image(
        &mut self,
        post: &Post,
        url: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = post
            .files
            .iter()
            .filter(|file| file.image().is_some())
            .count();
        let index = post
            .embeds
            .iter()
            .filter_map(|embed| match embed {
                crate::embeds::Embed::Image(image) if image.loaded.is_some() => Some(&image.url),
                _ => None,
            })
            .position(|linked| *linked == url);
        match index {
            Some(index) => self.open_lightbox(post, files + index, window, cx),
            None => cx.open_url(&url),
        }
    }

    fn caption(post: &Post, cx: &App) -> SharedString {
        format!(
            "{} · {}",
            post.author,
            ClockFormat::current(cx).format(post.time)
        )
        .into()
    }

    /// `files`' images for the lightbox, each under `caption`, noting each
    /// in `items`.
    fn file_images(
        files: &[crate::attachments::PostFile],
        caption: &SharedString,
        items: &mut Vec<LightboxItem>,
    ) -> Vec<LightboxImage> {
        files
            .iter()
            .filter_map(|file| {
                let image = file.image()?;
                items.push(LightboxItem::File(file.id.clone()));
                Some(
                    LightboxImage::new(image, file.name.clone())
                        .dimensions(file.width, file.height)
                        .caption(caption.clone()),
                )
            })
            .collect()
    }

    /// Opens `files`' images in the lightbox at the `index`th, each under
    /// `caption`.
    fn open_images(
        &mut self,
        files: &[crate::attachments::PostFile],
        caption: SharedString,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut items = Vec::new();
        let images = Self::file_images(files, &caption, &mut items);
        self.show_images(items, images, index, window, cx);
    }

    fn show_images(
        &mut self,
        items: Vec<LightboxItem>,
        images: Vec<LightboxImage>,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if images.is_empty() {
            return;
        }
        let files: Vec<SharedString> = items
            .iter()
            .filter_map(|item| match item {
                LightboxItem::File(id) => Some(id.clone()),
                LightboxItem::Link(_) => None,
            })
            .collect();
        self.lightbox_items = items;
        self.lightbox
            .update(cx, |lightbox, cx| lightbox.set_images(images, index, cx));
        self.lightbox_handle.open(window, cx);
        if !files.is_empty() {
            cx.emit(RightPaneEvent::ViewImages(files));
        }
        cx.notify();
    }

    /// Sync fetched a file's full-size image; the lightbox swaps it in for
    /// the thumbnail when it shows that file.
    pub fn set_full_image(
        &mut self,
        file_id: &SharedString,
        image: std::sync::Arc<gpui_kit::Image>,
        cx: &mut Context<Self>,
    ) {
        let Some(position) = self
            .lightbox_items
            .iter()
            .position(|item| *item == LightboxItem::File(file_id.clone()))
        else {
            return;
        };
        self.lightbox.update(cx, |lightbox, cx| {
            let mut images = lightbox.images().to_vec();
            if let Some(entry) = images.get_mut(position) {
                entry.source =
                    crate::decoded_images::source(&image, crate::decoded_images::Fit::Full);
                let index = lightbox.index();
                lightbox.set_images(images, index, cx);
            }
        });
    }

    fn lightbox(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let open = Button::new("right-pane.lightbox.open")
            .size(ButtonSize::Icon)
            .variant(ButtonVariant::Ghost)
            .aria_label(t!("pane-download"))
            .child(
                lucide(LucideIcon::Download)
                    .size(theme.space(4.5))
                    .text_color(gpui_kit::white()),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let index = this.lightbox.read(cx).index();
                match this.lightbox_items.get(index) {
                    Some(LightboxItem::File(id)) => cx.emit(RightPaneEvent::OpenFile(id.clone())),
                    Some(LightboxItem::Link(url)) => cx.open_url(url),
                    None => {}
                }
            }))
            .into_any_element();
        let index = self.lightbox.read(cx).index();
        let file = match self.lightbox_items.get(index) {
            Some(LightboxItem::File(id)) => Some(id.clone()),
            _ => None,
        };
        let public_link = file
            .filter(|_| crate::priority::Features::read(cx).public_links)
            .map(|id| {
                Button::new("right-pane.lightbox.public-link")
                    .size(ButtonSize::Icon)
                    .variant(ButtonVariant::Ghost)
                    .aria_label(t!("chan-copy-public-link"))
                    .child(
                        lucide(LucideIcon::Link)
                            .size(theme.space(4.5))
                            .text_color(gpui_kit::white()),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(RightPaneEvent::CopyPublicLink(id.clone()));
                    }))
                    .into_any_element()
            });
        lightbox(
            "right-pane.lightbox",
            &self.lightbox_handle,
            &self.lightbox,
            public_link.into_iter().chain([open]),
            window,
            cx,
        )
    }

    /// "Message scheduled for …" above the reply composer.
    fn scheduled_hint(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let RightPaneContent::Thread(thread) = self.content.as_ref()? else {
            return None;
        };
        let view = cx.entity().downgrade();
        crate::scheduled::composer_hint(
            "right-pane.scheduled.all",
            &thread.channel_id,
            &thread.root.id,
            move |_, cx| {
                view.update(cx, |_, cx| cx.emit(RightPaneEvent::OpenScheduled))
                    .ok();
            },
            cx,
        )
    }

    fn thread_mut(&mut self) -> Option<&mut ThreadModel> {
        match self.content.as_mut()? {
            RightPaneContent::Thread(thread) => Some(thread),
            _ => None,
        }
    }

    /// Appends the text and the tray's files as a pending reply by the
    /// current user, clears the composer and tells sync. Blank text with no
    /// files stays in the composer; Enter while files upload waits for them.
    /// Ctrl+Up or Ctrl+Down in the reply box, as in the channel (#1023).
    fn browse_history(&mut self, older: bool, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.composer.read(cx).value(cx);
        if let Some(text) = self.sent.step(&draft, older, cx) {
            self.composer
                .update(cx, |composer, cx| composer.set_value(text, window, cx));
        }
    }

    fn reply(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        crate::composer_history::record(&text, cx);
        self.sent.reset();
        if self.run_slash(&text, window, cx) {
            return;
        }
        // `+:name:` reacts to the thread's latest message, as in Mattermost.
        if let Some((add, emoji)) = crate::channel::reaction_shortcut(&text, cx)
            && let Some(RightPaneContent::Thread(thread)) = &self.content
            && let Some(post) = crate::channel::latest_reactable(
                std::iter::once(&thread.root).chain(thread.replies.iter()),
            )
        {
            let id = post.id.clone();
            if add != crate::channel::has_my_reaction(post, &emoji) {
                self.toggle_reaction(id, emoji, cx);
            }
            self._draft_task = None;
            if let Some(cleared) = self.draft.sent(cx) {
                cx.emit(RightPaneEvent::SaveDraft(cleared));
            }
            self.composer
                .update(cx, |composer, cx| composer.set_value("", window, cx));
            self.draft_len = 0;
            return;
        }
        let body: SharedString = text.trim().to_string().into();
        if self.thread_mut().is_none() {
            return;
        }
        if self.tray.request_send(!body.is_empty()) != SendGate::Now {
            cx.notify();
            return;
        }
        let files: Vec<PostFile> = self
            .tray
            .take()
            .into_iter()
            .map(PostFile::from_upload)
            .collect();
        let file_ids: Vec<SharedString> = files.iter().map(|file| file.id.clone()).collect();
        self.pending_seq += 1;
        let (me, seq) = (self.me.clone(), self.pending_seq);
        let Some(thread) = self.thread_mut() else {
            return;
        };
        let root = thread.root.id.clone();
        let last = thread.replies.last().unwrap_or(&thread.root);
        let own = crate::channel::own_id(
            &[std::slice::from_ref(&thread.root), &thread.replies[..]].concat(),
        );
        let reply = Post {
            burn: None,
            remote: false,
            webhook: None,
            tag: None,
            author_status: None,
            created_ms: 0,
            id: format!("{root}-pending-{seq}").into(),
            author: me.clone(),
            author_id: own,
            kind: crate::channel::PostKind::Regular,
            time: last.time,
            day: last.day.clone(),
            date: SharedString::default(),
            body: body.clone(),
            reactions: vec![],
            mentions_me: false,
            own_mentions: Default::default(),
            edited: false,
            // Never a continuation: the row's own "Sending…" must show.
            continues: false,
            mine: true,
            saved: false,
            pinned: false,
            status: PostStatus::Pending,
            replies: None,
            follow_message: None,
            root_id: root.clone(),
            reply_to: None,
            files,
            embeds: vec![],
            image_sizes: vec![],
            priority: None,
        };
        thread.replies.push(reply);
        let content = self.content.clone();
        self.set_content(content, cx);
        self._draft_task = None;
        if let Some(cleared) = self.draft.sent(cx) {
            cx.emit(RightPaneEvent::SaveDraft(cleared));
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        self.draft_len = 0;
        let unfurl = self.link.sent(&body);
        self._link_task = None;
        cx.emit(RightPaneEvent::Reply {
            root,
            text: body,
            files: file_ids,
            unfurl,
        });
    }

    /// The server's `MaxFileSize`, for checking files before they upload.
    pub fn set_max_file_size(&mut self, bytes: u64) {
        self.tray.set_max_file_size(bytes);
    }

    /// Whether a thread is open, so files can go into its reply.
    pub fn has_thread(&self) -> bool {
        matches!(self.content, Some(RightPaneContent::Thread(_)))
    }

    /// Opens the file picker for the reply; in preview it fills the tray
    /// with fixtures, as the channel composer does.
    pub fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_thread() {
            return;
        }
        if crate::preview::enabled() {
            self.tray.extend(crate::preview::uploads());
            self.tray.admit(vec![crate::preview::oversize_upload()]);
            cx.notify();
            return;
        }
        #[cfg(target_family = "wasm")]
        {
            let picked = crate::web_files::pick(true);
            cx.spawn_in(window, async move |this, cx| {
                if let Ok(files) = picked.recv().await {
                    this.update(cx, |this, cx| this.add_sources(files, cx)).ok();
                }
            })
            .detach();
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let receiver = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: None,
            });
            cx.spawn_in(window, async move |this, cx| {
                if let Ok(Ok(Some(paths))) = receiver.await {
                    this.update(cx, |this, cx| {
                        this.add_sources(paths.into_iter().map(UploadSource::Path), cx)
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    /// Adds what passes the size and count checks to the reply tray and
    /// asks sync to upload it.
    pub(crate) fn add_sources(
        &mut self,
        sources: impl IntoIterator<Item = UploadSource>,
        cx: &mut Context<Self>,
    ) {
        if !self.has_thread() {
            return;
        }
        if crate::priority::Features::read(cx).no_attachments {
            self.tray.refuse_all();
            cx.notify();
            return;
        }
        for upload in self.tray.add(sources) {
            cx.emit(RightPaneEvent::Upload {
                id: upload.id,
                name: upload.name,
                source: upload.source,
            });
        }
        cx.notify();
    }

    /// Sync reports progress for a reply file; a reply that waited on it
    /// goes once the last one is up. Ids from another tray are ignored.
    pub fn set_upload_status(
        &mut self,
        id: &str,
        status: AttachmentStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editing) = self
            .editing
            .as_mut()
            .filter(|editing| editing.added.uploads().iter().any(|upload| upload.id == id))
        {
            editing.added.set_status(id, status);
            cx.notify();
            return;
        }
        if !self.tray.uploads().iter().any(|upload| upload.id == id) {
            // A file in another thread's draft.
            if let Some(save) = crate::composer_draft::DraftBook::set_upload_status(id, status, cx)
            {
                cx.emit(RightPaneEvent::SaveDraft(save));
            }
            return;
        }
        if self.tray.set_status(id, status) {
            self.send_queued(window, cx);
        } else if status == AttachmentStatus::Ready {
            self.schedule_draft_save(cx);
        }
        cx.notify();
    }

    /// Sync is offline: the file waits in the tray, queued (#194).
    pub fn set_upload_queued(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.tray.set_queued(id) {
            self.send_queued(window, cx);
        }
        cx.notify();
    }

    fn remove_upload(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let due = self.tray.remove(id);
        self.schedule_draft_save(cx);
        cx.emit(RightPaneEvent::CancelUpload(id.clone()));
        if due {
            self.send_queued(window, cx);
        }
        cx.notify();
    }

    /// Adds what passes the size and count checks to the edit box and
    /// asks sync to upload it.
    fn add_edit_sources(&mut self, sources: Vec<UploadSource>, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_mut() else {
            return;
        };
        if crate::priority::Features::read(cx).no_attachments {
            return;
        }
        for upload in editing.added.add(sources) {
            cx.emit(RightPaneEvent::Upload {
                id: upload.id,
                name: upload.name,
                source: upload.source,
            });
        }
        self.list.update(cx, |list, cx| list.remeasure(cx));
        cx.notify();
    }

    fn retry_upload(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.tray.set_status(id, AttachmentStatus::Uploading(0.));
        cx.emit(RightPaneEvent::RetryUpload(id.clone()));
        cx.notify();
    }

    fn send_queued(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value(cx);
        self.reply(text, window, cx);
    }

    /// A reply tray chip with its remove and Retry wired to this pane.
    fn upload_chip(
        &self,
        upload: &crate::attachments::Upload,
        cx: &mut Context<Self>,
    ) -> Attachment {
        let (remove, retry) = (upload.id.clone(), upload.id.clone());
        upload.chip(
            "right-pane.upload",
            cx.listener(move |this, _, window, cx| this.remove_upload(&remove, window, cx)),
            cx.listener(move |this, _, _, cx| this.retry_upload(&retry, cx)),
        )
    }

    /// Follows the reply draft's first link, asked about after a pause in
    /// typing like the channel composer's.
    fn draft_changed(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(url) = self.link.follow(text) else {
            if !self.link.has_link() {
                self._link_task = None;
            }
            return;
        };
        self._link_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(crate::draft_link::PAUSE)
                .await;
            this.update(cx, |_, cx| cx.emit(RightPaneEvent::PreviewLink(url)))
                .ok();
        }));
    }

    /// What the server read from `url`; ignored once the draft moved on.
    pub fn set_link_preview(
        &mut self,
        url: &str,
        card: Option<crate::embeds::LinkCard>,
        cx: &mut Context<Self>,
    ) {
        if self.link.answer(url, card) {
            cx.notify();
        }
    }

    /// Applies `change` to the reply with `id`, if it is loaded, and redraws.
    fn mutate_reply(
        &mut self,
        id: &SharedString,
        change: impl FnOnce(&mut Post),
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(thread) = self.thread_mut() else {
            return false;
        };
        let Some(post) = std::iter::once(&mut thread.root)
            .chain(thread.replies.iter_mut())
            .find(|post| &post.id == id)
        else {
            return false;
        };
        change(post);
        cx.notify();
        true
    }

    fn retry(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let changed = self.mutate_reply(&id, |post| post.status = PostStatus::Pending, cx);
        if changed {
            cx.emit(RightPaneEvent::Retry(id));
        }
    }

    /// Removes a reply that never reached the server and tells sync.
    fn discard(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let Some(thread) = self.thread_mut() else {
            return;
        };
        let sent = thread
            .replies
            .iter()
            .any(|post| post.id == id && post.status == PostStatus::Sent);
        thread.replies.retain(|post| post.id != id);
        if self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.post == id)
        {
            self.editing = None;
        }
        let content = self.content.clone();
        self.set_content(content, cx);
        cx.emit(if sent {
            RightPaneEvent::Delete(id)
        } else {
            RightPaneEvent::Discard(id)
        });
    }

    /// Runs a button or menu choice on an attachment (#211), unless
    /// offline.
    fn run_action(&mut self, choice: crate::interactive::ActionChoice, cx: &mut Context<Self>) {
        let key = "run action"; // i18n-ignore: an offline key
        if !self.refused_offline(key, cx) {
            cx.emit(RightPaneEvent::PostAction(choice));
        }
    }

    /// Drops an ephemeral reply the user dismissed and tells the window,
    /// which forgets it.
    fn dismiss(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let Some(thread) = self.thread_mut() else {
            return;
        };
        thread.replies.retain(|post| post.id != id);
        let content = self.content.clone();
        self.set_content(content, cx);
        cx.emit(RightPaneEvent::DismissEphemeral(id));
    }

    /// The banner went to or from "You're offline" (#163).
    pub fn set_offline(&mut self, offline: bool, cx: &mut Context<Self>) {
        if self.offline != offline {
            self.offline = offline;
            // The older-replies row changes, and asks for its page once back.
            self.list.update(cx, |list, cx| list.remeasure(cx));
            cx.notify();
        }
    }

    /// Offline, refuses an action that needs the server before anything
    /// changes here, and asks the window to say so; `true` when refused.
    fn refused_offline(&self, action: &'static str, cx: &mut Context<Self>) -> bool {
        if self.offline {
            cx.emit(RightPaneEvent::Offline(action));
        }
        self.offline
    }

    /// The thread's root or one of its replies.
    fn thread_post(&self, id: &SharedString) -> Option<&Post> {
        match self.content.as_ref()? {
            RightPaneContent::Thread(thread) => std::iter::once(&thread.root)
                .chain(thread.replies.iter())
                .find(|post| &post.id == id),
            _ => None,
        }
    }

    /// The connection went down or came back: waiting replies read "Will
    /// send when back online" meanwhile (#195).
    pub fn set_away(&mut self, away: bool, cx: &mut Context<Self>) {
        if self.away != away {
            self.away = away;
            self.list.update(cx, |list, cx| list.remeasure(cx));
            cx.notify();
        }
    }

    /// Opens "Discard this message?" for a reply waiting to send, or
    /// "Delete this message?" for one sent.
    fn ask_discard(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        // A waiting reply is discarded here; a sent one needs the server.
        let sent = self
            .thread_post(&id)
            .is_some_and(|post| post.status == PostStatus::Sent);
        if sent && self.refused_offline("delete", cx) {
            return;
        }
        self.discarding = Some(id);
        self.discard.open(window, cx);
        cx.notify();
    }

    /// The presence of a post's author among the pane's people.
    fn presence_of(&self, author: &str) -> Option<Presence> {
        self.profiles
            .iter()
            .find(|profile| profile.display_name == author)
            .map(|profile| profile.presence)
    }

    /// [`Self::presence_of`] from a row drawn outside the pane's own render;
    /// inside it the pane is being updated and cannot be read.
    fn presence_in(view: &gpui_kit::WeakEntity<Self>, author: &str, cx: &App) -> Option<Presence> {
        view.upgrade()
            .and_then(|pane| pane.read(cx).presence_of(author))
    }

    fn reply_post(&self, id: &SharedString) -> Option<&Post> {
        match self.content.as_ref()? {
            RightPaneContent::Thread(thread) => thread.replies.iter().find(|post| &post.id == id),
            _ => None,
        }
    }

    /// Turns the user's reply, sent or waiting to send, into a composer
    /// holding its text, as in the channel (#117, #195). Enter saves,
    /// Escape cancels.
    fn start_edit(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(post) = self.reply_post(&id).filter(|post| {
            post.mine
                && post.kind == PostKind::Regular
                && ((post.status == PostStatus::Sent && crate::channel::editable_now(post, cx))
                    || waiting_to_send(post, self.away))
        }) else {
            return;
        };
        let view = cx.weak_entity();
        let composer = edit_composer(
            post.body.clone(),
            move |window, cx| {
                view.update(cx, |this, cx| this.cancel_edit(window, cx))
                    .ok();
            },
            window,
            cx,
        );
        let subscription = cx.subscribe_in(
            &composer,
            window,
            |this, composer, event: &ComposerEvent, window, cx| match event {
                ComposerEvent::Submit(text) => this.save_edit(text.clone(), window, cx),
                // `@`, `~` and `:` complete here as in the reply box.
                ComposerEvent::Autocomplete { trigger, query } if *trigger != '/' => {
                    let suggestions = this.reply_suggestions(*trigger, query, cx);
                    composer.update(cx, |composer, cx| composer.set_suggestions(suggestions, cx));
                }
                _ => {}
            },
        );
        self.editing = Some(ReplyEdit {
            post: id,
            heading: crate::channel::format_bar::heading_menu(&composer, cx),
            composer,
            removed: Vec::new(),
            added: UploadTray::new(EDIT_UPLOAD_PREFIX),
            _subscription: subscription,
        });
        self.list.update(cx, |list, cx| list.remeasure(cx));
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = self.editing.take() {
            for upload in editing.added.uploads() {
                cx.emit(RightPaneEvent::CancelUpload(upload.id.clone()));
            }
            self.composer
                .update(cx, |composer, cx| composer.focus(window, cx));
            self.list.update(cx, |list, cx| list.remeasure(cx));
            cx.notify();
        }
    }

    /// Keeps the new text and tells sync; an unchanged body just closes the
    /// editor and an emptied one asks to delete.
    fn save_edit(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_ref() else {
            return;
        };
        let id = editing.post.clone();
        let removed = editing.removed.clone();
        let added = editing.added.uploads().to_vec();
        if added.iter().any(|upload| !upload.is_ready()) {
            // Files are still uploading: the editor stays open until they
            // are up, or are removed.
            return;
        }
        let body: SharedString = text.trim().to_string().into();
        let stored = self.reply_post(&id);
        let unchanged =
            stored.is_none_or(|post| post.body == body) && removed.is_empty() && added.is_empty();
        let files = stored.map_or(&[][..], |post| post.files.as_slice());
        let file_ids = crate::post_row::kept_files(files, &removed, !added.is_empty());
        if body.is_empty() && crate::post_row::left_after(files, &removed) == 0 && added.is_empty()
        {
            // Emptying a message, files and all, asks to delete it, as the
            // webapp does.
            self.cancel_edit(window, cx);
            self.ask_discard(id, window, cx);
            return;
        }
        if unchanged {
            self.cancel_edit(window, cx);
            return;
        }
        // Offline a sent reply keeps its editor open for another try.
        let sent = self
            .thread_post(&id)
            .is_some_and(|post| post.status == PostStatus::Sent);
        if sent && self.refused_offline("edit", cx) {
            return;
        }
        // A waiting send just goes with the new text, without "Edited".
        let uploads = added.iter().map(|upload| upload.id.clone()).collect();
        // They go with the edit, so closing the editor doesn't stop them.
        if let Some(editing) = self.editing.as_mut() {
            editing.added.take();
        }
        self.mutate_reply(
            &id,
            |post| {
                post.body = body.clone();
                post.files.retain(|file| !removed.contains(&file.id));
                post.files.extend(
                    added
                        .into_iter()
                        .map(crate::attachments::PostFile::from_upload),
                );
                post.edited = post.status == PostStatus::Sent;
            },
            cx,
        );
        cx.emit(RightPaneEvent::SaveEdit {
            post: id,
            text: body,
            file_ids,
            uploads,
        });
        self.cancel_edit(window, cx);
    }

    fn discard_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let thread = match self.content.as_ref() {
            Some(RightPaneContent::Thread(thread)) => Some(thread),
            _ => None,
        };
        let unsent = self.discarding.as_ref().is_none_or(|id| {
            self.reply_post(id)
                .is_none_or(|post| post.status != PostStatus::Sent)
        });
        let place: SharedString = thread
            .map(|thread| thread.place())
            .unwrap_or_else(|| t!("pane-discard-place"));
        let remote = self
            .discarding
            .as_ref()
            .and_then(|id| crate::channel::Remote::of(self.reply_post(id)?));
        let popup = delete_popup("thread.discard", unsent, &place, 0, remote, cx);
        let view = cx.entity().downgrade();
        alert_dialog("thread.discard", &self.discard, popup, window, cx).on_ok(move |_, _, cx| {
            view.update(cx, |this, cx| {
                if let Some(id) = this.discarding.take() {
                    this.discard(id, cx);
                }
            })
            .ok();
            true
        })
    }

    fn toggle_reaction(&mut self, id: SharedString, emoji: SharedString, cx: &mut Context<Self>) {
        if !self.may_react() {
            return;
        }
        let mine = self.thread_post(&id).is_some_and(|post| {
            post.reactions
                .iter()
                .any(|reaction| reaction.emoji == emoji && reaction.mine)
        });
        if self.refused_offline(
            if mine {
                "remove reaction" // i18n-ignore: an offline key
            } else {
                "add reaction" // i18n-ignore: an offline key
            },
            cx,
        ) {
            return;
        }
        let changed = self.mutate_reply(
            &id,
            |post| {
                if let Some(at) = post.reactions.iter().position(|r| r.emoji == emoji) {
                    let reaction = &mut post.reactions[at];
                    if reaction.mine {
                        reaction.count -= 1;
                        reaction.mine = false;
                        if reaction.count == 0 {
                            post.reactions.remove(at);
                        }
                    } else {
                        reaction.count += 1;
                        reaction.mine = true;
                    }
                } else {
                    // A new emoji on this post (#620).
                    post.reactions.push(crate::channel::PostReaction {
                        emoji: emoji.clone(),
                        count: 1,
                        mine: true,
                        users: vec![],
                    });
                }
            },
            cx,
        );
        if changed {
            cx.emit(RightPaneEvent::ToggleReaction { post: id, emoji });
        }
    }

    fn toggle_follow(&mut self, cx: &mut Context<Self>) {
        let following = match self.content.as_ref() {
            Some(RightPaneContent::Thread(thread)) => thread.following,
            _ => return,
        };
        if self.refused_offline(
            if following {
                "unfollow thread" // i18n-ignore: an offline key
            } else {
                "follow thread" // i18n-ignore: an offline key
            },
            cx,
        ) {
            return;
        }
        let Some(thread) = self.thread_mut() else {
            return;
        };
        thread.following = !thread.following;
        let event = RightPaneEvent::ToggleFollow {
            root: thread.root.id.clone(),
            following: thread.following,
        };
        cx.notify();
        cx.emit(event);
    }

    pub fn content(&self) -> Option<&RightPaneContent> {
        self.content.as_ref()
    }

    /// Replaces what the pane shows and resets the transcript to its end.
    /// Sets what search's `from:` and `in:` suggest.
    pub fn set_search_hints(&mut self, hints: SearchHints) {
        self.hints = hints;
    }

    /// Puts a suggestion in place of the word being typed.
    fn accept_suggestion(
        &mut self,
        insert: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search.update(cx, |input, cx| {
            let value = input.value().to_string();
            let keep = value
                .rfind(char::is_whitespace)
                .map_or("", |at| &value[..=at]);
            input.set_value(format!("{keep}{insert} "), window, cx);
            input.focus(window, cx);
        });
        self.suggestions.clear();
        self.suggestion_at = None;
        cx.notify();
    }

    /// Moves the highlight through the suggestions with the arrow keys,
    /// leaving the keys to the field when nothing is suggested.
    fn step_suggestion(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.suggestions.len();
        if count == 0 {
            cx.propagate();
            return;
        }
        self.suggestion_at = step(self.suggestion_at, count, down);
        cx.stop_propagation();
        cx.notify();
    }

    /// Whether the thread's reply box has the caret.
    pub fn reply_focused(&self, window: &Window, cx: &App) -> bool {
        use gpui_kit::Focusable as _;
        self.composer
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
    }

    /// Puts the caret in the thread's reply box, now or as soon as the
    /// thread is on screen. Whoever opens a thread to reply (a click on its
    /// replies, Reply, Shift+Up) types next, and the keys went to the
    /// channel's composer or nowhere.
    pub fn focus_reply(&mut self, cx: &mut Context<Self>) {
        self.focus_reply = true;
        cx.notify();
    }

    /// Puts text at the reply box's caret and focuses it, for a character
    /// typed with focus resting on the thread's pane.
    pub fn type_reply(
        &mut self,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        self.composer.update(cx, |composer, cx| {
            composer.insert(text, window, cx);
            composer.focus(window, cx);
        });
    }

    /// Marks the listing on screen as still loading, so an empty one reads
    /// "Loading…" rather than its empty state.
    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        self.loading = loading;
        cx.notify();
    }

    /// Shows a search: the field takes the query and focus, the listing the
    /// results. Sync calls this again when results arrive.
    pub fn set_search(&mut self, model: SearchModel, window: &mut Window, cx: &mut Context<Self>) {
        let focus = model.query.is_empty() || model.searching;
        // A new search starts on its messages, or on its files when only
        // files matched.
        if model.searching {
            self.search_files_tab = false;
        } else if model.results.is_empty() && !model.files.is_empty() {
            self.search_files_tab = true;
        }
        self.search.update(cx, |input, cx| {
            if input.value() != model.query {
                input.set_value(model.query.clone(), window, cx);
            }
        });
        self.set_content(Some(RightPaneContent::Search(model)), cx);
        if focus {
            let handle = self.search.read(cx).focus_handle(cx);
            window.on_next_frame(move |window, cx| window.focus(&handle, cx));
        }
    }

    fn submit_search(&mut self, cx: &mut Context<Self>) {
        let query: SharedString = self.search.read(cx).value().trim().to_string().into();
        if query.is_empty() {
            return;
        }
        if let Some(RightPaneContent::Search(model)) = self.content.as_mut() {
            model.query = query.clone();
            model.searching = true;
            cx.notify();
        }
        cx.emit(RightPaneEvent::Search(query));
    }

    /// Puts channel `id`'s members list in manage mode.
    pub fn manage_members(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.managing_members = Some(id);
        cx.notify();
    }

    fn revealed_burns(&self) -> Vec<(SharedString, i64)> {
        match &self.content {
            Some(RightPaneContent::Thread(thread)) => {
                crate::burn::revealed(std::iter::once(&thread.root).chain(&thread.replies))
            }
            _ => Vec::new(),
        }
    }

    fn watch_burns(&mut self, cx: &mut Context<Self>) {
        let counting = self.revealed_burns();
        self.burn_ticker.watch(
            &counting,
            cx,
            |this| &mut this.burn_ticker,
            Self::revealed_burns,
            |this, cx| {
                this.list.update(cx, |list, cx| list.remeasure(cx));
                cx.notify();
            },
            |_, id, cx| cx.emit(RightPaneEvent::Burn(crate::burn::BurnRequest::Expired(id))),
        );
    }

    pub fn set_content(&mut self, content: Option<RightPaneContent>, cx: &mut Context<Self>) {
        self.loading = false;
        // Back stays while the thread opened from a listing loads and
        // shows, and goes with anything else.
        let keep_back = match &content {
            None => true,
            Some(RightPaneContent::Thread(thread)) => self
                .back
                .as_ref()
                .is_some_and(|(root, _)| *root == thread.root.id),
            Some(_) => false,
        };
        if !keep_back {
            self.back = None;
        }
        let rows = match &content {
            Some(RightPaneContent::Thread(thread)) => thread.replies.len() + THREAD_HEAD,
            _ => 0,
        };
        self.list = cx.new(|cx| MessageListState::new(rows, cx));
        let same_thread = match (&self.content, &content) {
            (Some(RightPaneContent::Thread(a)), Some(RightPaneContent::Thread(b))) => {
                a.root.id == b.root.id
            }
            _ => false,
        };
        if !same_thread {
            self.link = Default::default();
            self._link_task = None;
            self.editing = None;
            self.permalink = None;
            self._permalink_task = None;
        }
        // A jump waits through an empty pane, not past another thread.
        if let (Some(RightPaneContent::Thread(thread)), Some((root, _))) =
            (&content, &self.pending_jump)
            && thread.root.id != *root
        {
            self.pending_jump = None;
        }
        // A listing took the pane before the thread came.
        if !matches!(content, None | Some(RightPaneContent::Thread(_))) {
            self.focus_reply = false;
        }
        self.content = content;
        self.selection = None;
        self.loading_older = false;
        self.apply_pending_jump(cx);
        let key = self.draft_key();
        let moved = self.draft.key() != key.as_ref();
        if moved
            && self
                .draft
                .switches_quietly(key.as_ref(), &self.composer, cx)
        {
            // Nothing typed and nothing to restore: switch now, without
            // touching the window (an update there redraws it).
            self.switch_draft(key, None, cx);
        } else if moved {
            // The composer needs the window to change its text.
            let window = self.window;
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                window
                    .update(cx, |_, window, cx| {
                        this.update(cx, |this, cx| this.sync_draft(window, cx))
                    })
                    .ok();
            });
        }
        cx.notify();
    }

    /// Where the composer's draft belongs: the shown thread.
    fn draft_key(&self) -> Option<crate::composer_draft::DraftKey> {
        match &self.content {
            Some(RightPaneContent::Thread(thread)) => {
                Some(crate::composer_draft::DraftKey::thread(
                    thread.channel_id.clone(),
                    thread.root.id.clone(),
                ))
            }
            _ => None,
        }
    }

    /// Puts the composer on the shown thread's draft, saving the one it
    /// leaves.
    fn sync_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.draft_key();
        if self.draft.key() == key.as_ref() {
            return;
        }
        self.switch_draft(key, Some(window), cx);
    }

    fn switch_draft(
        &mut self,
        key: Option<crate::composer_draft::DraftKey>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self._draft_task = None;
        self.slash.reset();
        let left = self
            .draft
            .switch(key, &self.composer, &mut self.tray, window, cx);
        if let Some(left) = left {
            cx.emit(RightPaneEvent::SaveDraft(left));
        }
        self.draft_len = self.composer.read(cx).value(cx).chars().count();
        cx.notify();
    }

    /// Saves the reply draft once typing pauses (#114).
    fn schedule_draft_save(&mut self, cx: &mut Context<Self>) {
        self._draft_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(crate::composer_draft::SAVE_PAUSE)
                .await;
            this.update(cx, |this, cx| this.save_draft(cx)).ok();
        }));
    }

    fn save_draft(&mut self, cx: &mut Context<Self>) {
        self._draft_task = None;
        if let Some(save) = self.draft.save(&self.composer, &self.tray, cx) {
            cx.emit(RightPaneEvent::SaveDraft(save));
        }
    }

    /// The thread's draft changed elsewhere; the composer follows unless
    /// the user has typed since it was saved.
    pub fn refresh_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .draft
            .refresh(&self.composer, &mut self.tray, window, cx)
        {
            self.draft_len = self.composer.read(cx).value(cx).chars().count();
            cx.notify();
        }
    }

    /// Sync's latest of the open thread. The same thread keeps its scroll
    /// and its composer; new replies join the end of the list, and an
    /// older page goes in above the first reply without moving what the
    /// reader sees (#122).
    pub fn set_thread(&mut self, thread: ThreadModel, cx: &mut Context<Self>) {
        let Some(RightPaneContent::Thread(shown)) = &self.content else {
            self.set_content(Some(RightPaneContent::Thread(Box::new(thread))), cx);
            return;
        };
        if shown.root.id != thread.root.id {
            self.set_content(Some(RightPaneContent::Thread(Box::new(thread))), cx);
            return;
        }
        // Replies before the one that was first came from an older page.
        let older = match shown.replies.first() {
            Some(first) => thread.replies.iter().position(|reply| reply.id == first.id),
            None => Some(0),
        };
        let Some(older) = older.filter(|older| shown.replies.len() + older <= thread.replies.len())
        else {
            self.set_content(Some(RightPaneContent::Thread(Box::new(thread))), cx);
            return;
        };
        let newer = thread.replies.len() - shown.replies.len() - older;
        let paged = older > 0 || !thread.older || thread.failed_older;
        self.content = Some(RightPaneContent::Thread(Box::new(thread)));
        if paged {
            self.loading_older = false;
        }
        if older > 0 {
            self.selection = self
                .selection
                .map(|row| if row >= THREAD_HEAD { row + older } else { row });
        }
        self.list.update(cx, |list, cx| {
            if older > 0 {
                // The list keeps the row at the top of the viewport where
                // it was, so the reader's place holds.
                list.splice(THREAD_HEAD..THREAD_HEAD, older, cx);
                list.remeasure_items(0..THREAD_HEAD, cx);
            } else {
                list.remeasure(cx);
            }
            if newer > 0 {
                list.append(newer, cx);
            }
        });
        self.apply_pending_jump(cx);
        cx.notify();
    }

    /// Scrolls the thread under `root` to `post` and tints it for a few
    /// seconds, as a notification's click asks (#141). Until that thread
    /// is shown with the post in it, the jump waits for sync to bring it.
    pub fn jump_to(&mut self, root: SharedString, post: SharedString, cx: &mut Context<Self>) {
        self.pending_jump = Some((root, post));
        self.apply_pending_jump(cx);
    }

    fn apply_pending_jump(&mut self, cx: &mut Context<Self>) {
        let Some((root, post)) = self.pending_jump.clone() else {
            return;
        };
        let Some(RightPaneContent::Thread(thread)) = &self.content else {
            return;
        };
        if thread.root.id != root {
            return;
        }
        let row = if thread.root.id == post {
            Some(0)
        } else {
            thread
                .replies
                .iter()
                .position(|reply| reply.id == post)
                .map(|index| index + THREAD_HEAD)
        };
        let Some(row) = row else {
            return;
        };
        self.pending_jump = None;
        self.list
            .update(cx, |list, cx| list.scroll_to_item(row, cx));
        self.permalink = Some(post);
        self._permalink_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(4))
                .await;
            this.update(cx, |this, cx| {
                this.permalink = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Makes the pane a pop-out window's content (#222).
    pub fn set_popped_out(&mut self, popped_out: bool, cx: &mut Context<Self>) {
        self.popped_out = popped_out;
        cx.notify();
    }

    /// The post a notification opened the thread at, while it is tinted.
    pub fn permalink(&self) -> Option<&SharedString> {
        self.permalink.as_ref()
    }

    /// Asks for the replies before the oldest loaded one when the row
    /// above the replies shows and nothing stops it.
    fn request_older(&mut self, cx: &mut Context<Self>) {
        let Some(RightPaneContent::Thread(thread)) = &self.content else {
            return;
        };
        // Offline the page could only fail: the row waits instead (#163).
        if !thread.older || thread.failed_older || self.loading_older || self.offline {
            return;
        }
        self.loading_older = true;
        cx.emit(RightPaneEvent::LoadOlderReplies(thread.root.id.clone()));
        // This runs while the list lays out the row, so the remeasure
        // waits until the list has let go of its state.
        let view = cx.entity().downgrade();
        cx.defer(move |cx| {
            view.update(cx, |this, cx| {
                this.list.update(cx, |list, cx| {
                    list.remeasure_items(THREAD_HEAD - 1..THREAD_HEAD, cx)
                });
                cx.notify();
            })
            .ok();
        });
    }

    /// The row between the divider and the replies: nothing once every
    /// reply is loaded, otherwise the older page's progress.
    fn older_row(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let Some(RightPaneContent::Thread(thread)) = &self.content else {
            return div().into_any_element();
        };
        if !thread.older {
            return div().into_any_element();
        }
        let row = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.space(2.))
            .px(theme.space(4.))
            .py(theme.space(3.))
            .text_size(theme.text(12.))
            .text_color(theme.colors.muted_foreground)
            .debug_selector(|| "right-pane.older".into());
        if self.offline && !self.loading_older {
            // Not a spinner that never ends: what is cached shows, and the
            // rest when the connection is back (#163).
            row.child(
                lucide(LucideIcon::WifiOff)
                    .size(theme.space(3.5))
                    .text_color(theme.colors.muted_foreground),
            )
            .child(t!("pane-older-offline"))
            .into_any_element()
        } else if thread.failed_older {
            row.child(t!("pane-older-failed"))
                .child(
                    div()
                        .debug_selector(|| "right-pane.older.retry".into())
                        .child(
                            Button::new("right-pane.older.retry")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .label(t!("pane-older-retry"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(RightPaneContent::Thread(thread)) =
                                        &mut this.content
                                    {
                                        thread.failed_older = false;
                                    }
                                    this.request_older(cx);
                                })),
                        ),
                )
                .into_any_element()
        } else {
            row.child(
                Spinner::new("right-pane.older.spinner")
                    .label(t!("pane-older-loading"))
                    .size(gpui_kit::px(14.)),
            )
            .child(t!("pane-older-loading-text"))
            .into_any_element()
        }
    }

    /// Rows of the thread transcript: the root, the divider, then replies.
    fn thread_rows(&self) -> usize {
        match &self.content {
            Some(RightPaneContent::Thread(thread)) => thread.replies.len() + THREAD_HEAD,
            _ => 0,
        }
    }

    fn select_row(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.selection = index;
        if index.is_none() {
            self.composer
                .update(cx, |composer, cx| composer.focus(window, cx));
        }
        cx.notify();
    }

    /// The post on thread row `row`: the root, or a reply after the
    /// divider.
    fn row_post(&self, row: usize) -> Option<&Post> {
        let Some(RightPaneContent::Thread(thread)) = &self.content else {
            return None;
        };
        match row {
            0 => Some(&thread.root),
            row => thread.replies.get(row.checked_sub(THREAD_HEAD)?),
        }
    }

    /// Single keys on the selected row, as in the channel (#107): R
    /// replies, E edits and Delete removes the user's own reply, P pins, S
    /// saves, U marks unread, F forwards, T follows the thread, C copies
    /// the text, L the link and Q quotes it in the reply box.
    fn selection_key(
        &mut self,
        keystroke: &gpui_kit::Keystroke,
        selected: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt {
            return false;
        }
        let Some(row) = selected else {
            return false;
        };
        let Some(post) = self.row_post(row).cloned() else {
            return false;
        };
        let reply = row >= THREAD_HEAD;
        let own = reply && post.mine && post.kind == PostKind::Regular;
        let sent = post.status == PostStatus::Sent;
        let id = post.id.clone();
        match keystroke.key.as_str() {
            "r" => self.select_row(None, window, cx),
            "e" if own
                && ((sent && crate::channel::editable_now(&post, cx))
                    || waiting_to_send(&post, self.away)) =>
            {
                self.selection = None;
                self.start_edit(id, window, cx);
            }
            "delete" | "backspace" if own && (sent || waiting_to_send(&post, self.away)) => {
                self.ask_discard(id, window, cx)
            }
            "p" if sent => cx.emit(RightPaneEvent::SetPinned {
                post: id,
                pinned: !post.pinned,
            }),
            "s" if sent => cx.emit(RightPaneEvent::SetSaved {
                post: id,
                saved: !post.saved,
            }),
            "u" if sent => cx.emit(RightPaneEvent::MarkUnread(id)),
            "f" if sent => cx.emit(RightPaneEvent::Forward(id)),
            "t" => self.toggle_follow(cx),
            "c" => {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(plain_text(&post.body)))
            }
            "l" if sent => cx.emit(RightPaneEvent::CopyLink(id)),
            "q" if self.may_quote() && crate::channel::quotable(&post) => {
                self.selection = None;
                self.quote(&id, window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Selects the newest reply, or the root when there is none.
    fn select_newest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.thread_rows();
        if rows == 0 {
            return;
        }
        self.selection = Some(if rows > THREAD_HEAD { rows - 1 } else { 0 });
        window.focus(&self.thread_focus, cx);
        cx.notify();
    }

    /// Selects the row showing `id`.
    fn select_post(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(RightPaneContent::Thread(thread)) = &self.content else {
            return;
        };
        let row = if thread.root.id == *id {
            Some(0)
        } else {
            thread
                .replies
                .iter()
                .position(|post| post.id == *id)
                .map(|index| index + THREAD_HEAD)
        };
        if row.is_some() {
            self.selection = row;
            window.focus(&self.thread_focus, cx);
            cx.notify();
        }
    }

    /// Opens the shared menu at the pointer with `items`.
    fn open_menu(
        &mut self,
        items: Vec<MenuItem>,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu.update(cx, |menu, cx| {
            menu.set_items(items, cx);
            menu.open_at(Some(at), window, cx);
        });
    }

    /// Opens the picker for `target` (a post to react to, or the reply).
    fn open_picker(&mut self, target: Option<SharedString>, cx: &mut Context<Self>) {
        if target.is_some() && crate::priority::Features::read(cx).no_emoji_picker {
            return;
        }
        self.picker.update(cx, crate::emoji::prepare_picker);
        self.picker_target = target;
        self.picker_at = None;
        self.picker_edits = false;
        self.picker_open = true;
        cx.notify();
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker_open {
            self.gifs.update(cx, |gifs, cx| gifs.closed(cx));
            self.picker_open = false;
            self.picker_target = None;
            self.picker_at = None;
            let composer = match self.editing.as_ref() {
                Some(editing) if std::mem::take(&mut self.picker_edits) => &editing.composer,
                _ => &self.composer,
            };
            composer.update(cx, |composer, cx| composer.focus(window, cx));
            cx.notify();
        }
    }

    /// The reaction picker of a post, open beside the button that asked
    /// for it; a picker opened from the keyboard uses the composer's.
    fn post_picker(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let at = self.picker_at.filter(|_| self.picker_open)?;
        let view = cx.entity().downgrade();
        Some(crate::post_row::reaction_picker(
            &self.picker,
            at,
            move |pressed, window, cx| {
                view.update(cx, |this, cx| {
                    this.picker_closed_by = this.picker_target.clone().map(|id| (id, pressed));
                    this.close_picker(window, cx);
                })
                .ok();
            },
            window,
            cx,
        ))
    }

    /// The signed-in user's username, from the server.
    pub fn set_me_username(&mut self, username: SharedString, cx: &mut Context<Self>) {
        self.me_username = username;
        cx.notify();
    }

    fn pick_emoji(&mut self, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let glyph = crate::emoji::glyph(&name).unwrap_or_else(|| format!(":{name}:").into());
        if self.picker_edits {
            crate::emoji::record_pick(&name, cx);
            if let Some(editing) = self.editing.as_ref() {
                editing.composer.update(cx, |composer, cx| {
                    composer.insert(format!("{glyph} "), window, cx);
                });
            }
            self.close_picker(window, cx);
            return;
        }
        match self.picker_target.take() {
            // Reacting counts the pick itself.
            Some(post) => self.toggle_reaction(post, glyph, cx),
            None => {
                crate::emoji::record_pick(&name, cx);
                self.composer.update(cx, |composer, cx| {
                    composer.insert(format!("{glyph} "), window, cx);
                })
            }
        }
        self.close_picker(window, cx);
    }

    /// The right-click menu of a thread row: a reaction submenu and copy;
    /// on a reply the server does not have yet, copy, Retry if it failed,
    /// and the channel's Edit and Discard… while it waits to send (#195).
    fn thread_items_for(
        view: &gpui_kit::WeakEntity<Self>,
        post: &Post,
        away: bool,
        reply: bool,
        react: bool,
        quote: bool,
        features: crate::priority::Features,
    ) -> Vec<MenuItem> {
        let body = post.body.clone();
        let markdown_body = post.body.clone();
        // The server does not have an unsent reply yet: nothing to react to.
        let mut items = if react
            && post.status == PostStatus::Sent
            && features.can_react_anew(post.reactions.len())
        {
            let (view, id) = (view.clone(), post.id.clone());
            vec![
                MenuItem::new("thread.context.react", t!("pane-add-reaction-menu")).on_click(
                    move |event, _, cx| {
                        let (id, at) = (id.clone(), crate::post_row::pointer(event));
                        view.update(cx, |this, cx| this.pick_reaction(id, at, cx))
                            .ok();
                    },
                ),
                MenuItem::separator(),
            ]
        } else {
            Vec::new()
        };
        let copy_items = [
            MenuItem::new("thread.context.copy", t!("pane-copy-text"))
                .shortcut("c")
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(plain_text(&body)))
                }),
            MenuItem::new("thread.context.copy-markdown", t!("pane-copy-markdown")).on_click(
                move |_, _, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                        markdown_body.to_string(),
                    ))
                },
            ),
        ];
        let sent = post.status == PostStatus::Sent;
        // A sent post puts copying with the owner's changes, as the
        // channel's menu does (#213); others start with it.
        if !sent {
            items.extend(copy_items.iter().cloned());
        }
        if post.status == PostStatus::Ephemeral {
            let (view, id) = (view.clone(), post.id.clone());
            items.push(
                MenuItem::new("thread.context.dismiss", t!("pane-dismiss")).on_click(
                    move |_, _, cx| {
                        let id = id.clone();
                        view.update(cx, |this, cx| this.dismiss(id, cx)).ok();
                    },
                ),
            );
        }
        if sent {
            let emit = |name: &str, label: SharedString, event: RightPaneEvent| {
                let view = view.clone();
                let item = MenuItem::new(
                    gpui_kit::ElementId::Name(format!("thread.context.{name}").into()),
                    label,
                );
                match crate::channel::menu_key(name) {
                    Some(key) => item.shortcut(key),
                    None => item,
                }
                .on_click(move |_, _, cx| {
                    let event = event.clone();
                    view.update(cx, |_, cx| cx.emit(event)).ok();
                })
            };
            let id = post.id.clone();
            items.extend([emit(
                "forward",
                t!("pane-forward"),
                RightPaneEvent::Forward(id.clone()),
            )]);
            if quote && crate::channel::quotable(post) {
                let (view, id) = (view.clone(), id.clone());
                items.push(
                    MenuItem::new("thread.context.quote", t!("chan-quote"))
                        .shortcut("q")
                        .on_click(move |_, window, cx| {
                            view.update(cx, |this, cx| this.quote(&id, window, cx)).ok();
                        }),
                );
            }
            items.extend([emit(
                "unread",
                t!("pane-mark-unread"),
                RightPaneEvent::MarkUnread(id.clone()),
            )]);
            if post.mine && post.edited {
                items.push(emit(
                    "history",
                    t!("chan-edit-history"),
                    RightPaneEvent::OpenEditHistory(id.clone()),
                ));
            }
            items.extend([
                MenuItem::submenu(
                    "thread.context.remind",
                    t!("pane-remind"),
                    crate::channel::RemindAt::ALL
                        .map(|at| {
                            emit(
                                &format!("remind.{at:?}"),
                                at.label(),
                                RightPaneEvent::Remind {
                                    post: id.clone(),
                                    at,
                                },
                            )
                        })
                        .into_iter()
                        .chain([{
                            let id = id.clone();
                            let view = view.clone();
                            MenuItem::new("thread.context.remind.custom", t!("chan-remind-custom"))
                                .on_click(move |_, window, cx| {
                                    view.update(cx, |this, cx| {
                                        this.remind_post = Some(id.clone());
                                        this.remind_dialog.update(cx, |dialog, cx| {
                                            dialog.open(None, None, window, cx)
                                        });
                                    })
                                    .ok();
                                })
                        }]),
                ),
                emit(
                    "save",
                    if post.saved {
                        t!("pane-unsave")
                    } else {
                        t!("pane-save")
                    },
                    RightPaneEvent::SetSaved {
                        post: id.clone(),
                        saved: !post.saved,
                    },
                ),
                emit(
                    "pin",
                    if post.pinned {
                        t!("pane-unpin")
                    } else {
                        t!("pane-pin")
                    },
                    RightPaneEvent::SetPinned {
                        post: id.clone(),
                        pinned: !post.pinned,
                    },
                ),
                emit(
                    "copy-link",
                    t!("pane-copy-link"),
                    RightPaneEvent::CopyLink(id.clone()),
                ),
                MenuItem::separator(),
            ]);
        }
        if post.status == PostStatus::Failed {
            let (retry_view, retry_id) = (view.clone(), post.id.clone());
            items.push(MenuItem::separator());
            items.push(
                MenuItem::new("thread.context.retry", t!("pane-retry")).on_click(
                    move |_, _, cx| {
                        let id = retry_id.clone();
                        retry_view.update(cx, |this, cx| this.retry(id, cx)).ok();
                    },
                ),
            );
        }
        // The user's own sent replies are edited and deleted here, as in
        // the channel (#117, #118); the root is the channel's to change.
        let own_sent =
            reply && post.mine && post.kind == PostKind::Regular && post.status == PostStatus::Sent;
        if own_sent
            && crate::channel::editable(post, features.edit_limit_secs, crate::channel::now_ms())
        {
            let (edit_view, edit_id) = (view.clone(), post.id.clone());
            items.push(
                MenuItem::new("thread.context.edit", t!("pane-edit"))
                    .shortcut("e")
                    .on_click(move |_, window, cx| {
                        edit_view
                            .update(cx, |this, cx| this.start_edit(edit_id.clone(), window, cx))
                            .ok();
                    }),
            );
        }
        if sent {
            items.extend(copy_items);
        }
        if own_sent {
            let (delete_view, delete_id) = (view.clone(), post.id.clone());
            items.push(
                MenuItem::new("thread.context.delete", t!("pane-delete"))
                    .shortcut("delete")
                    .destructive()
                    .on_click(move |_, window, cx| {
                        delete_view
                            .update(cx, |this, cx| {
                                this.ask_discard(delete_id.clone(), window, cx)
                            })
                            .ok();
                    }),
            );
        }
        let (edit_view, edit_id) = (view.clone(), post.id.clone());
        let (discard_view, discard_id) = (view.clone(), post.id.clone());
        items.extend(waiting_items(
            "thread.context",
            post,
            away,
            move |window, cx| {
                edit_view
                    .update(cx, |this, cx| this.start_edit(edit_id.clone(), window, cx))
                    .ok();
            },
            move |window, cx| {
                discard_view
                    .update(cx, |this, cx| {
                        this.ask_discard(discard_id.clone(), window, cx)
                    })
                    .ok();
            },
        ));
        items
    }

    /// The header as the window's top edge where this pane has a part in
    /// the chrome (`crate::chrome`).
    fn chromed_header(
        &self,
        window: &mut Window,
        title: SharedString,
        subtitle: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let header = self.header(title, subtitle, cx);
        crate::chrome::frame("pane.header", self.chrome, header, window, cx)
    }

    /// Opens the thread under a listed root, remembering the listing for
    /// the thread's Back button.
    fn open_listed_thread(&mut self, root: SharedString, cx: &mut Context<Self>) {
        self.back = self.content.clone().map(|content| (root.clone(), content));
        cx.emit(RightPaneEvent::OpenThread(root));
    }

    /// Back from a thread to the listing it was opened from.
    fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some((_, listing)) = self.back.take() {
            self.set_content(Some(listing), cx);
            cx.emit(RightPaneEvent::Back);
        }
    }

    /// Whether the pane shows in the channel's place.
    pub fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        if self.expanded != expanded {
            self.expanded = expanded;
            cx.notify();
        }
    }

    /// Gives the pane its part in the window's chrome.
    pub fn set_chrome(&mut self, chrome: crate::chrome::PaneChrome, cx: &mut Context<Self>) {
        if self.chrome != chrome {
            self.chrome = chrome;
            cx.notify();
        }
    }

    fn header(
        &self,
        title: SharedString,
        subtitle: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let muted = theme.colors.muted_foreground;
        // A thread can move to its own window, unless it is in one (#222).
        let thread_root = match &self.content {
            Some(RightPaneContent::Thread(thread)) if !self.popped_out => {
                Some(thread.root.id.clone())
            }
            _ => None,
        };
        let has_back = self.back.is_some()
            && matches!(&self.content, Some(RightPaneContent::Thread(_)) | None);
        // Named for where it goes, as Mattermost's "Back to search results".
        let back_label = match self.back.as_ref().map(|(_, listing)| listing) {
            Some(RightPaneContent::Search(_)) => t!("pane-back-search"),
            Some(RightPaneContent::Saved(_)) => t!("pane-back-saved"),
            Some(RightPaneContent::Pinned { .. }) => t!("pane-back-pinned"),
            Some(RightPaneContent::Mentions(_)) => t!("pane-back-mentions"),
            Some(RightPaneContent::ChannelFiles { .. }) => t!("pane-back-files"),
            _ => t!("pane-back"),
        };
        let action = |id: &'static str, label: SharedString, glyph: LucideIcon| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::IconSm)
                .aria_label(label)
                .child(
                    lucide(glyph)
                        .size(scaled(&theme, metrics::ICON))
                        .text_color(muted),
                )
        };
        div()
            .flex_shrink_0()
            .h(scaled(&theme, metrics::HEADER_HEIGHT))
            .pl(theme.space(4.))
            .pr(theme.space(2.))
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.space(2.))
            .border_b(style::hairline())
            .border_color(theme.colors.border)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(theme.space(2.))
                    .min_w_0()
                    .when(has_back, |row| {
                        row.child(style::tipped(
                            "right-pane.back.tip",
                            back_label.clone(),
                            action("right-pane.back", back_label.clone(), LucideIcon::ArrowLeft)
                                .ml(-theme.space(2.))
                                .on_click(cx.listener(|this, _, _, cx| this.go_back(cx))),
                        ))
                    })
                    .child(
                        div()
                            .type_style(style::TITLE, &theme)
                            .text_color(theme.colors.foreground)
                            .child(title),
                    )
                    .children(subtitle.map(|text| {
                        div()
                            .min_w_0()
                            .truncate()
                            .type_style(style::META, &theme)
                            .text_color(muted)
                            .child(text)
                    })),
            )
            .child(
                crate::chrome::exclude_from_drag(div())
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(theme.space(0.5))
                    .when_some(thread_root, |row, root| {
                        row.child(style::tipped(
                            "right-pane.pop-out.tip",
                            actions::tooltip_text(&t!("pane-open-in-window"), "Open in new window"),
                            action(
                                "right-pane.pop-out",
                                t!("pane-open-in-window"),
                                LucideIcon::SquareArrowOutUpRight,
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| cx.emit(RightPaneEvent::PopOut(root.clone())),
                            )),
                        ))
                    })
                    .when(!self.popped_out, |row| {
                        let (label, glyph) = if self.expanded {
                            (t!("pane-collapse"), LucideIcon::Minimize2)
                        } else {
                            (t!("pane-expand"), LucideIcon::Maximize2)
                        };
                        row.child(style::tipped(
                            "right-pane.expand.tip",
                            actions::tooltip_text(
                                &label,
                                "Expand right pane", // i18n-ignore: a keymap row
                            ),
                            action("right-pane.expand", label, glyph).on_click(
                                cx.listener(|_, _, _, cx| cx.emit(RightPaneEvent::ToggleExpand)),
                            ),
                        ))
                    })
                    .child(style::tipped(
                        "right-pane.close.tip",
                        actions::tooltip_text(&t!("pane-close"), "Close right pane"),
                        action("right-pane.close", t!("pane-close"), LucideIcon::X)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(RightPaneEvent::Close))),
                    )),
            )
    }

    /// Who is typing a reply in the open thread.
    pub fn set_typing(&mut self, names: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.typing != names {
            self.typing = names;
            cx.notify();
        }
    }

    /// Keeps the people whose presence the thread's avatars show.
    /// Suggestions for the reply composer's triggers, as in the channel's;
    /// the server's matches stand in for the thread's people.
    fn reply_suggestions(&self, trigger: char, query: &str, cx: &App) -> Vec<ComposerSuggestion> {
        crate::channel::composer_suggestions(
            trigger,
            query,
            std::iter::empty(),
            &self.people,
            &self.directory,
            &crate::channel::OtherChannels::read(cx),
            true,
            crate::user_groups::UserGroups::read(cx),
            &crate::emoji::frequent(cx),
        )
    }

    /// Takes the server's matches for `term` and, while the reply composer
    /// still asks for it, shows them.
    pub fn set_suggested(
        &mut self,
        term: String,
        people: Vec<UserProfile>,
        cx: &mut Context<Self>,
    ) {
        if self.authors.answer(&term, people.clone()) {
            for person in &people {
                if !self
                    .hints
                    .people
                    .iter()
                    .any(|(handle, ..)| *handle == person.username)
                {
                    self.hints.people.push((
                        person.username.clone(),
                        person.display_name.clone(),
                        person.user_id.clone(),
                    ));
                }
            }
            self.hints.people.sort();
            let query = self.search.read(cx).value().to_string();
            self.suggestions = suggestions(&query, &self.hints);
            self.suggestion_at = None;
            cx.notify();
        }
        if self.people.answer(&term, people) {
            let suggestions = self.reply_suggestions('@', &term, cx);
            self.composer
                .update(cx, |composer, cx| composer.set_suggestions(suggestions, cx));
        }
    }

    /// The channels `~` can complete in a reply.
    pub fn set_directory(&mut self, rows: std::sync::Arc<[crate::sidebar::ChannelRow]>) {
        self.directory = rows;
    }

    /// Shows `profile` in place of the same person's, once their custom
    /// attributes loaded.
    pub fn refresh_profile(&mut self, profile: UserProfile, cx: &mut Context<Self>) {
        if let Some(RightPaneContent::Profile(shown)) = &mut self.content
            && shown.user_id == profile.user_id
            && *shown != profile
        {
            *shown = profile;
            cx.notify();
        }
    }

    pub fn set_profiles(&mut self, profiles: Vec<UserProfile>, cx: &mut Context<Self>) {
        if self.profiles != profiles {
            self.profiles = profiles.clone();
            cx.notify();
        }
        self.mutate_info(|channel| channel.profiles = profiles, cx);
    }

    /// The open channel's admins, once its full member list loaded (#208).
    pub fn set_admins(&mut self, admins: Vec<SharedString>, cx: &mut Context<Self>) {
        self.mutate_info(|channel| channel.admins = admins, cx);
    }

    /// A post's avatar, with the author's presence dot when the author is
    /// a known person (#135).
    fn avatar(
        id: &str,
        post: &Post,
        presence: Option<Presence>,
        initial: String,
        cx: &App,
    ) -> gpui_kit::AnyElement {
        if let Some(webhook) = &post.webhook {
            let id = format!("thread.{id}.avatar").into();
            return crate::webhooks::avatar(id, webhook, &post.author, cx);
        }
        let avatar = crate::avatars::with_picture(
            Avatar::new(gpui_kit::ElementId::Name(
                format!("thread.{id}.avatar").into(),
            ))
            .size(AvatarSize::Default)
            .fallback(initial),
            &post.author_id,
            cx,
        );
        let Some(presence) = presence else {
            return avatar.aria_label(post.author.clone()).into_any_element();
        };
        let theme = UiTheme::read(cx);
        avatar
            .aria_label(post.author.clone())
            .status(style::avatar_status(presence, &Palette::read(cx)))
            .ring_color(theme.colors.background)
            .into_any_element()
    }

    fn post_row(
        view: &gpui_kit::WeakEntity<Self>,
        post: &Post,
        root: bool,
        highlight: MessageHighlight,
        (away, editor, menus, in_thread): (
            bool,
            Option<&crate::post_row::EditBox>,
            Option<&crate::interactive::Menus>,
            bool,
        ),
        presence: Option<Presence>,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let id = post.id.clone();
        let initial: String = post.author.chars().take(1).collect();
        // The thread's posts get the hover toolbar, as in the channel
        // (#620). Listings' don't: their posts are not the pane's thread.
        // Both show cards when given menus.
        let collapsed = SettingsStore::global(cx)
            .read(cx)
            .get()
            .previews_collapsed(&id);
        let row = post_message(
            view,
            post,
            RowParts {
                away,
                highlight,
                continuation: post.continues && !root,
                avatar: Self::avatar(&id, post, presence, initial, cx),
                author: None,
                editor,
                above_body: None,
                embeds: menus.map(|menus| (menus, collapsed)),
                reactable: in_thread
                    && post.status == PostStatus::Sent
                    && view.upgrade().is_none_or(|pane| pane.read(cx).may_react()),
            },
            cx,
        )
        // The hover toolbar is built only for the hovered or selected row
        // (#674).
        .when(in_thread, |row| {
            let (view, post) = (view.clone(), post.clone());
            row.actions_with(move |_, cx| post_row::hover_actions(&view, &post, Vec::new(), cx))
        })
        .px(theme.space(4.));
        // Right-click selects the row and opens its menu (design-42).
        // Menus are built when they open, not for every row on every frame
        // (#674).
        let menu_post = std::rc::Rc::new(post.clone());
        let menu_view = view.clone();
        let selector = format!("thread.{id}");
        div()
            .debug_selector(move || selector.clone())
            // On release, after a link under the pointer has had the
            // chance to open its own menu instead (#757).
            .on_mouse_up(
                gpui_kit::MouseButton::Right,
                move |event: &gpui_kit::MouseUpEvent, window, cx| {
                    let items = Self::thread_items_for(
                        &menu_view,
                        &menu_post,
                        away,
                        !root,
                        menu_view
                            .upgrade()
                            .is_none_or(|pane| pane.read(cx).may_react()),
                        menu_view
                            .upgrade()
                            .is_some_and(|pane| pane.read(cx).may_quote()),
                        crate::priority::Features::read(cx),
                    );
                    menu_view
                        .update(cx, |this, cx| {
                            this.select_post(&id, window, cx);
                            this.open_menu(items, event.position, window, cx);
                        })
                        .ok();
                },
            )
            .child(row)
    }

    fn replies_divider(
        view: &gpui_kit::WeakEntity<Self>,
        thread: &ThreadModel,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let view = view.clone();
        // Older replies may not be loaded yet; the server's count holds.
        let count = thread.reply_count.max(thread.replies.len());
        let label = t!("pane-replies", count = count);
        div()
            .flex()
            .items_center()
            .gap(theme.space(3.))
            .px(theme.space(4.))
            .py(theme.space(2.))
            .child(
                div()
                    .type_style(style::META, &theme)
                    .text_color(theme.colors.muted_foreground)
                    .child(label),
            )
            .child(div().flex_1().h(style::hairline()).bg(theme.colors.border))
            .child(
                Button::new("right-pane.follow")
                    .variant(if thread.following {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Outline
                    })
                    .size(ButtonSize::Xs)
                    .label(if thread.following {
                        t!("pane-following")
                    } else {
                        t!("pane-follow")
                    })
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.toggle_follow(cx)).ok();
                    }),
            )
    }

    fn thread(&self, thread: &ThreadModel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let model = thread.clone();
        let view = cx.entity().downgrade();
        let selection = self.selection;
        let permalink = self.permalink.clone();
        let highlight = move |index: usize, post: &Post| {
            if selection == Some(index) {
                MessageHighlight::Selected
            } else if permalink.as_ref() == Some(&post.id) {
                MessageHighlight::Permalink
            } else {
                MessageHighlight::None
            }
        };
        let away = self.away;
        let editing = self.editing.as_ref().map(|editing| {
            (
                editing.post.clone(),
                crate::post_row::EditBox {
                    composer: editing.composer.clone(),
                    heading: editing.heading.clone(),
                    cap: self.composer_cap,
                    removed: editing.removed.clone(),
                    added: editing.added.uploads().to_vec(),
                },
            )
        });
        let menus = self.action_menus.clone();
        let transcript =
            MessageList::new(
                "right-pane.thread",
                &self.list,
                move |index, _, cx| match index {
                    0 => Self::post_row(
                        &view,
                        &model.root,
                        true,
                        highlight(0, &model.root),
                        (away, None, Some(&menus.borrow()), true),
                        Self::presence_in(&view, &model.root.author, cx),
                        cx,
                    )
                    .into_any_element(),
                    1 => Self::replies_divider(&view, &model, cx).into_any_element(),
                    2 => view
                        .update(cx, |this, cx| {
                            this.request_older(cx);
                            this.older_row(cx).into_any_element()
                        })
                        .unwrap_or_else(|_| div().into_any_element()),
                    index => match model.replies.get(index - THREAD_HEAD) {
                        Some(reply) => {
                            let editor = editing
                                .as_ref()
                                .filter(|(post, _)| *post == reply.id)
                                .map(|(_, editor)| editor);
                            Self::post_row(
                                &view,
                                reply,
                                false,
                                highlight(index, reply),
                                (away, editor, Some(&menus.borrow()), true),
                                Self::presence_in(&view, &reply.author, cx),
                                cx,
                            )
                            .into_any_element()
                        }
                        None => div().into_any_element(),
                    },
                },
            )
            .size_full()
            .pt(theme.space(2.))
            .track_focus(&self.thread_focus)
            .selected(self.selection)
            .selectable(|index, _| index == 0 || index >= THREAD_HEAD)
            .on_select({
                let view = cx.entity().downgrade();
                move |&index, window, cx| {
                    view.update(cx, |this, cx| this.select_row(index, window, cx))
                        .ok();
                }
            })
            .on_key({
                let view = cx.entity().downgrade();
                move |event, selected, window, cx| {
                    view.update(cx, |this, cx| {
                        this.selection_key(&event.keystroke, selected, window, cx)
                    })
                    .unwrap_or(false)
                }
            });
        let send_on = SettingsStore::global(cx).read(cx).get().send_on;
        let send = Button::new("right-pane.send")
            .variant(ButtonVariant::Default)
            .size(ButtonSize::IconSm)
            .aria_label(t!("pane-reply"))
            .disabled(self.tray.gate(self.draft_len > 0) != SendGate::Now)
            .on_click(cx.listener(|this, _, window, cx| {
                let text = this.composer.read(cx).value(cx);
                this.reply(text, window, cx)
            }))
            .child(if self.tray.is_queued() {
                Spinner::new("right-pane.send.spinner")
                    .color(theme.colors.primary_foreground)
                    .into_any_element()
            } else {
                lucide(LucideIcon::SendHorizontal)
                    .size(scaled(&theme, metrics::ICON))
                    .text_color(theme.colors.primary_foreground)
                    .into_any_element()
            });
        let chips: Vec<Attachment> = self
            .tray
            .uploads()
            .iter()
            .map(|upload| self.upload_chip(upload, cx))
            .collect();
        let tray = crate::attachments::upload_tray("right-pane", &self.tray, chips, cx);
        // Files dropped anywhere on the thread go into the reply (#150).
        let overlay = crate::attachments::drop_overlay(
            "right-pane.drop",
            crate::attachments::drop_title(&thread.channel_name),
            t!("pane-drop"),
            crate::attachments::preview_drop(),
            cx,
        );
        let tool = |id: &'static str, label: SharedString, glyph: LucideIcon| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::IconSm)
                .aria_label(label)
                .child(
                    lucide(glyph)
                        .size(scaled(&theme, metrics::ICON))
                        .text_color(theme.colors.muted_foreground),
                )
        };
        // The full picker, for the reply or a reaction, as in the channel
        // (#679).
        let picker = self.picker.clone();
        let gifs = self.gifs.clone();
        let reacting = self.picker_target.is_some();
        let picker_open = self.picker_open;
        let picker_at = self.picker_at;
        let emoji_tool = tool(
            "right-pane.emoji",
            t!("pane-emoji"),
            LucideIcon::FaceSlightlySmiling,
        );
        // The web app drops the picker with EnableEmojiPicker; GIFs share it.
        let show_emoji = {
            let features = crate::priority::Features::read(cx);
            !features.no_emoji_picker || features.gifs
        };
        let emoji_popover = popover("right-pane.emoji.popover")
            .open(picker_open && picker_at.is_none())
            .offset(px(6.))
            .trigger_with(move |_, _, _| {
                style::tipped_when(
                    !picker_open,
                    "right-pane.emoji.tip",
                    actions::tooltip_text(&t!("pane-emoji"), "Emoji picker"),
                    emoji_tool,
                )
                .into_any_element()
            })
            .on_open_change(cx.listener(|this, open: &bool, window, cx| {
                if *open {
                    this.open_picker(None, cx);
                } else {
                    this.close_picker(window, cx);
                }
            }))
            .content(move |_, window, cx| {
                crate::channel::composer_emoji_popup(&picker, &gifs, reacting, window, cx)
            });
        let format_bar = SettingsStore::global(cx).read(cx).get().format_bar;
        let format_tool =
            |id: &'static str,
             label: SharedString,
             action: &'static str,
             glyph: LucideIcon,
             (before, after): (&'static str, &'static str)| {
                let composer = self.composer.clone();
                style::tipped(
                    SharedString::from(format!("{id}.tip")),
                    actions::tooltip_text(&label, action),
                    tool(id, label, glyph).on_click(move |_, window, cx| {
                        composer.update(cx, |composer, cx| {
                            crate::channel::format_bar::toggle_format(
                                composer, before, after, window, cx,
                            );
                            composer.focus(window, cx);
                        })
                    }),
                )
            };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_sources(paths.paths().iter().cloned().map(UploadSource::Path), cx)
            }))
            .child(div().flex_1().min_h_0().child(transcript))
            .map(|pane| match &thread.closed {
                // An archived channel, or a deactivated person's direct
                // message, takes no replies: a note stands in for the
                // composer, as in the channel.
                Some(note) => pane.child(closed_note(note.clone(), &theme)),
                None => pane.child(
                    div()
                        .flex_shrink_0()
                        .on_action(cx.listener(|this, _: &UploadFiles, window, cx| {
                            this.choose_files(window, cx)
                        }))
                        .on_action(cx.listener(|this, _: &actions::TogglePreview, _, cx| {
                            this.previewing = !this.previewing;
                            cx.notify();
                        }))
                        .on_action(cx.listener(
                            |this, _: &actions::ToggleEmojiPicker, window, cx| {
                                let features = crate::priority::Features::read(cx);
                                if features.no_emoji_picker && !features.gifs {
                                    return;
                                }
                                if this.picker_open {
                                    this.close_picker(window, cx);
                                } else {
                                    this.open_picker(None, cx);
                                }
                            },
                        ))
                        .on_action(|_: &actions::ToggleFormatting, _, cx| {
                            crate::channel::format_bar::toggle_format_bar(cx)
                        })
                        .px(theme.space(4.))
                        .pt(theme.space(1.))
                        .children(self.scheduled_hint(cx))
                        .children(self.link.preview(
                            "right-pane.link-preview",
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.link.remove();
                                cx.notify();
                            }),
                        ))
                        .children(tray)
                        .children(crate::channel::format_bar::format_row(
                            &self.composer,
                            &self.heading_menu,
                            cx,
                        ))
                        .children(crate::channel::format_bar::preview_box(
                            "right-pane.preview",
                            self.previewing,
                            &self.composer,
                            cx,
                        ))
                        .children(crate::slash::error_line(
                            "right-pane.command-error",
                            self.slash.error(),
                            cx,
                        ))
                        .child(
                            Composer::new(&self.composer)
                                .max_height(self.composer_cap)
                                .rounded(theme.radius.lg)
                                .when(
                                    !crate::priority::Features::read(cx).no_attachments,
                                    |composer| {
                                        composer.child(style::tipped(
                                            "right-pane.attach.tip",
                                            actions::tooltip_text(
                                                &t!("pane-attach"),
                                                "Upload files", // i18n-ignore: the shortcut table's action name
                                            ),
                                            tool(
                                                "right-pane.attach",
                                                t!("pane-attach"),
                                                LucideIcon::Plus,
                                            )
                                            .on_click(
                                                cx.listener(|this, _, window, cx| {
                                                    this.choose_files(window, cx)
                                                }),
                                            ),
                                        ))
                                    },
                                )
                                // The channel composer's formats, so a reply
                                // writes the same way (#683).
                                .child(format_tool(
                                    "right-pane.bold",
                                    t!("chan-bold"),
                                    "Bold", // i18n-ignore: the shortcut table's action name
                                    LucideIcon::Bold,
                                    ("**", "**"),
                                ))
                                .child(format_tool(
                                    "right-pane.italic",
                                    t!("chan-italic"),
                                    "Italic", // i18n-ignore: the shortcut table's action name
                                    LucideIcon::Italic,
                                    ("_", "_"),
                                ))
                                .child(format_tool(
                                    "right-pane.code",
                                    t!("chan-code"),
                                    "Inline code", // i18n-ignore: the shortcut table's action name
                                    LucideIcon::Code,
                                    ("`", "`"),
                                ))
                                .child(style::tipped(
                                    "right-pane.formatting.tip",
                                    actions::tooltip_text(
                                        &if format_bar {
                                            t!("chan-hide-formatting")
                                        } else {
                                            t!("chan-show-formatting")
                                        },
                                        "Formatting bar", // i18n-ignore: the shortcut table's action name
                                    ),
                                    tool(
                                        "right-pane.formatting",
                                        if format_bar {
                                            t!("chan-hide-formatting")
                                        } else {
                                            t!("chan-show-formatting")
                                        },
                                        LucideIcon::Type,
                                    )
                                    .variant(if format_bar {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .on_click(|_, _, cx| {
                                        crate::channel::format_bar::toggle_format_bar(cx)
                                    }),
                                ))
                                .child(style::tipped(
                                    "right-pane.preview.tip",
                                    actions::tooltip_text(&t!("chan-preview"), "Preview message"),
                                    tool("right-pane.preview", t!("chan-preview"), LucideIcon::Eye)
                                        .variant(if self.previewing {
                                            ButtonVariant::Secondary
                                        } else {
                                            ButtonVariant::Ghost
                                        })
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(
                                                Box::new(actions::TogglePreview),
                                                cx,
                                            )
                                        }),
                                ))
                                .when(show_emoji, |row| row.child(emoji_popover))
                                .child(div().flex_1())
                                .children(self.schedule_button(cx))
                                .child(style::tipped(
                                    "right-pane.send.tip",
                                    actions::send_tooltip(&t!("pane-reply"), send_on),
                                    send,
                                )),
                        ),
                ),
            })
            .child(crate::channel::typing_line(&self.typing, cx))
            .children(overlay)
    }

    /// Whether the reply's preview is drawn: on, over a reply with text.
    pub(crate) fn previewed_for_tests(&self, cx: &App) -> bool {
        self.previewing && !self.composer.read(cx).value(cx).is_empty()
    }

    /// Nothing open: one line on how to get a thread here.
    fn empty(cx: &App) -> impl IntoElement + use<> {
        style::centered_empty(
            LucideIcon::MessageSquareReply,
            t!("pane-no-thread"),
            t!("pane-no-thread-detail"),
            cx,
        )
    }

    /// The search's message results: a count, then the listing.
    fn search_messages(
        &self,
        body: gpui_kit::Div,
        model: &SearchModel,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let theme = UiTheme::read(cx).clone();
        body.when(
            !model.results.is_empty() && model.files.is_empty(),
            |body| {
                body.child(
                    div()
                        .px(theme.space(4.))
                        .pt(theme.space(2.))
                        .type_style(style::META, &theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(t!(
                            "pane-search-count",
                            count = model.results.len(),
                            query = model.query.to_string(),
                        )),
                )
            },
        )
        .child(self.listing(
            "right-pane.search",
            &model.results,
            (
                LucideIcon::SearchX,
                t!("pane-search-nothing"),
                t!("pane-search-nothing-detail"),
            ),
            model.more.then_some(model.loading_more),
            cx,
        ))
    }

    /// Messages and Files, with their counts, once a search found files
    /// (#207).
    fn search_tabs(&self, model: &SearchModel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let view = cx.entity().downgrade();
        let more = if model.more { "+" } else { "" };
        div().px(theme.space(4.)).pt(theme.space(2.)).child(
            crate::ui::tabs::Tabs::new("right-pane.search.tabs")
                .aria_label(t!("pane-search-results"))
                .selected(if self.search_files_tab {
                    "files"
                } else {
                    "messages"
                })
                .item(crate::ui::tabs::Tab::new(
                    "right-pane.search.tabs.messages",
                    "messages",
                    t!(
                        "pane-search-messages-tab",
                        count = model.results.len(),
                        more = more,
                    ),
                ))
                .item(crate::ui::tabs::Tab::new(
                    "right-pane.search.tabs.files",
                    "files",
                    t!("pane-search-files-tab", count = model.files.len()),
                ))
                .on_change(move |value, _, cx| {
                    view.update(cx, |this, cx| {
                        this.search_files_tab = value == "files";
                        cx.notify();
                    })
                    .ok();
                }),
        )
    }

    /// Channel files (#208): loading, empty, or the files under who posted
    /// them and when.
    fn channel_files(
        &self,
        files: Option<&[FoundFile]>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = UiTheme::read(cx).clone();
        match files {
            None if self.offline => {
                let (title, text) = crate::offline::pane_empty("files");
                style::centered_empty(LucideIcon::WifiOff, title, text, cx).into_any_element()
            }
            None => div()
                .flex_1()
                .px(theme.space(4.))
                .py(theme.space(3.))
                .type_style(style::META, &theme)
                .text_color(theme.colors.muted_foreground)
                .child(t!("pane-loading"))
                .into_any_element(),
            Some([]) => style::centered_empty(
                LucideIcon::Paperclip,
                t!("pane-files-empty"),
                t!("pane-files-empty-detail"),
                cx,
            )
            .into_any_element(),
            Some(files) => self.found_files(files, false, cx).into_any_element(),
        }
    }

    /// The files a search found (#207): each under its channel, who posted
    /// it and when, with Jump to its message. An image opens the lightbox
    /// and any other file downloads, as in the transcript.
    /// Channel files leaves out the channel, which its header names.
    fn found_files(
        &self,
        files: &[FoundFile],
        with_channel: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let view = cx.entity().downgrade();
        let kind = self
            .file_kind
            .read(cx)
            .value()
            .and_then(|id| FileKind::of_id(id))
            .unwrap_or(FileKind::All);
        let shown: Vec<&FoundFile> = files
            .iter()
            .filter(|found| kind.matches(&found.file.name))
            .collect();
        let filter = div()
            .px(theme.space(4.))
            .pb(theme.space(1.))
            .flex()
            .justify_end()
            .child(div().w(theme.space(44.)).child(
                crate::ui::select::Select::new(&self.file_kind).aria_label(t!("pane-file-kind")),
            ));
        let empty = shown.is_empty().then(|| {
            div()
                .py(theme.space(6.))
                .text_center()
                .type_style(style::UI, &theme)
                .text_color(theme.colors.muted_foreground)
                .child(t!("pane-file-kind-none"))
        });
        div()
            .id("right-pane.search.files")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .py(theme.space(2.))
            .child(filter)
            .children(empty)
            .children(shown.into_iter().map(|found| {
                let channel = match found.channel_name.as_ref() {
                    name if name.contains(' ') => name.to_string(),
                    name => format!("#{name}"),
                };
                let (jump_channel, jump_post) = (found.channel_id.clone(), found.post_id.clone());
                let (jump_view, image_view, file_view) = (view.clone(), view.clone(), view.clone());
                let image_files = vec![found.file.clone()];
                let caption: SharedString = format!("{} · {}", found.author, found.day).into();
                div()
                    .pb(theme.space(2.))
                    .mb(theme.space(2.))
                    .border_b(style::hairline())
                    .border_color(theme.colors.border)
                    .child(
                        div()
                            .px(theme.space(4.))
                            .pb(theme.space(1.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(theme.space(2.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .type_style(style::META, &theme)
                                    .text_color(theme.colors.muted_foreground)
                                    .child(if with_channel {
                                        format!("{channel} · {} · {}", found.author, found.day)
                                    } else {
                                        format!("{} · {}", found.author, found.day)
                                    }),
                            )
                            .child(
                                Button::new(gpui_kit::ElementId::Name(
                                    format!("right-pane.search.files.{}.jump", found.file.id)
                                        .into(),
                                ))
                                .variant(ButtonVariant::Link)
                                .size(ButtonSize::Xs)
                                .label(t!("pane-jump"))
                                .on_click(move |_, _, cx| {
                                    let event = RightPaneEvent::Jump {
                                        channel: jump_channel.clone(),
                                        post: jump_post.clone(),
                                    };
                                    jump_view.update(cx, |_, cx| cx.emit(event)).ok();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .px(theme.space(4.))
                            .child(crate::attachments::listed_file(
                                gpui_kit::ElementId::Name(
                                    format!("right-pane.search.files.{}", found.file.id).into(),
                                ),
                                &found.file,
                                move |window, cx| {
                                    let (files, caption) = (image_files.clone(), caption.clone());
                                    image_view
                                        .update(cx, |this, cx| {
                                            this.open_images(&files, caption, 0, window, cx)
                                        })
                                        .ok();
                                },
                                move |file, _, cx| {
                                    file_view
                                        .update(cx, |_, cx| cx.emit(RightPaneEvent::OpenFile(file)))
                                        .ok();
                                },
                                cx,
                            )),
                    )
            }))
    }

    /// The edit history: the post as it is now, then each earlier version
    /// under its time with Restore, as the web app's Edit history panel.
    fn edit_history(
        &self,
        versions: &[ListedPost],
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = UiTheme::read(cx).clone();
        if versions.is_empty() {
            return div()
                .flex_1()
                .px(theme.space(4.))
                .py(theme.space(3.))
                .type_style(style::META, &theme)
                .text_color(theme.colors.muted_foreground)
                .child(t!("pane-loading"))
                .into_any_element();
        }
        let view = cx.entity().downgrade();
        let current = versions.first().map(|item| item.post.id.clone());
        div()
            .id("right-pane.edit-history")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .py(theme.space(2.))
            .children(versions.iter().enumerate().map(|(index, item)| {
                let caption = if index == 0 {
                    t!("pane-current-version")
                } else {
                    t!("pane-earlier-version")
                };
                let restore = (index > 0).then(|| {
                    let (view, post, text) = (
                        view.clone(),
                        current.clone().unwrap_or_default(),
                        item.post.body.clone(),
                    );
                    Button::new(gpui_kit::ElementId::Name(
                        format!("right-pane.edit-history.{index}.restore").into(),
                    ))
                    .variant(ButtonVariant::Link)
                    .size(ButtonSize::Xs)
                    .label(t!("pane-restore"))
                    .on_click(move |_, _, cx| {
                        let event = RightPaneEvent::RestoreVersion {
                            post: post.clone(),
                            text: text.clone(),
                        };
                        view.update(cx, |_, cx| cx.emit(event)).ok();
                    })
                });
                div()
                    .pb(theme.space(2.))
                    .mb(theme.space(2.))
                    .border_b(style::hairline())
                    .border_color(theme.colors.border)
                    .child(
                        div()
                            .px(theme.space(4.))
                            .pb(theme.space(1.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .type_style(style::META, &theme)
                                    .text_color(theme.colors.muted_foreground)
                                    .child(caption),
                            )
                            .children(restore),
                    )
                    .child(Self::post_row(
                        &view,
                        &Post {
                            continues: false,
                            // An earlier version has no actions of its own.
                            mine: index == 0 && item.post.mine,
                            ..item.post.clone()
                        },
                        true,
                        MessageHighlight::None,
                        (false, None, None, false),
                        self.presence_of(&item.post.author),
                        cx,
                    ))
            }))
            .into_any_element()
    }

    /// Saved, pinned and mention listings: each post under a caption with
    /// its channel and a Jump link, separated by hairlines.
    /// Under a listed root with replies: how many, opening its thread
    /// with a way back, and Follow, as Mattermost's lists show them.
    fn listed_replies(
        root: &SharedString,
        summary: &crate::channel::ReplySummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let (open_root, follow_root) = (root.clone(), root.clone());
        let following = summary.following;
        div()
            .pl(scaled(&theme, metrics::GUTTER) + theme.space(8.))
            .pr(theme.space(4.))
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .child(
                Button::new(gpui_kit::ElementId::Name(
                    format!("listed.{root}.replies").into(),
                ))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Xs)
                .aria_label(t!("chan-replies", count = summary.count))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(1.))
                        .text_color(theme.colors.link())
                        .child(
                            lucide(LucideIcon::MessageSquare)
                                .size(scaled(&theme, metrics::ICON_SMALL))
                                .text_color(theme.colors.link()),
                        )
                        .child(t!("chan-replies", count = summary.count)),
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.open_listed_thread(open_root.clone(), cx)
                    }),
                ),
            )
            .child(
                Button::new(gpui_kit::ElementId::Name(
                    format!("listed.{root}.follow").into(),
                ))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Xs)
                .label(if following {
                    t!("chan-following")
                } else {
                    t!("chan-follow")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_listed_following(&follow_root, !following, cx);
                    cx.emit(RightPaneEvent::ToggleFollow {
                        root: follow_root.clone(),
                        following: !following,
                    });
                })),
            )
    }

    /// Shows a listed root as followed or not at once; the server has the
    /// last word the next time the listing loads.
    fn set_listed_following(&mut self, root: &str, following: bool, cx: &mut Context<Self>) {
        let posts: &mut [ListedPost] = match self.content.as_mut() {
            Some(RightPaneContent::Search(model)) => &mut model.results,
            Some(
                RightPaneContent::Pinned { posts, .. }
                | RightPaneContent::Saved(posts)
                | RightPaneContent::Mentions(posts)
                | RightPaneContent::Unreads(posts)
                | RightPaneContent::EditHistory(posts),
            ) => posts,
            _ => return,
        };
        for listed in posts
            .iter_mut()
            .filter(|listed| listed.post.id.as_ref() == root)
        {
            if let Some(summary) = listed.post.replies.as_mut() {
                summary.following = following;
            }
        }
        cx.notify();
    }

    /// The mentions the filters let through, and whether any filter is set.
    fn filtered_mentions(&self, posts: &[ListedPost], cx: &App) -> (Vec<ListedPost>, bool) {
        let date = self
            .mention_date
            .read(cx)
            .value()
            .and_then(|id| {
                MentionDate::ALL
                    .into_iter()
                    .find(|date| date.id() == id.as_ref())
            })
            .unwrap_or(MentionDate::Any);
        let kind = self
            .mention_type
            .read(cx)
            .value()
            .and_then(|id| {
                MentionType::ALL
                    .into_iter()
                    .find(|kind| kind.id() == id.as_ref())
            })
            .unwrap_or(MentionType::All);
        let since = date.since(&crate::clock::now());
        let shown = posts
            .iter()
            .filter(|item| since.is_none_or(|since| item.post.created_ms >= since))
            .filter(|item| kind == MentionType::All || MentionType::of(&item.post) == kind)
            .cloned()
            .collect();
        (shown, date != MentionDate::Any || kind != MentionType::All)
    }

    /// The date and mention type filters above Recent mentions.
    fn mention_filters(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx);
        div()
            .px(theme.space(4.))
            .py(theme.space(1.))
            .flex()
            .gap(theme.space(2.))
            .child(
                div().flex_1().min_w_0().child(
                    crate::ui::select::Select::new(&self.mention_date)
                        .aria_label(t!("pane-mentions-date")),
                ),
            )
            .child(
                div().flex_1().min_w_0().child(
                    crate::ui::select::Select::new(&self.mention_type)
                        .aria_label(t!("pane-mentions-type")),
                ),
            )
    }

    fn listing(
        &self,
        id: &'static str,
        items: &[ListedPost],
        empty: (LucideIcon, SharedString, SharedString),
        more: Option<bool>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = UiTheme::read(cx).clone();
        if items.is_empty() && self.loading {
            return div()
                .flex_1()
                .px(theme.space(4.))
                .py(theme.space(3.))
                .type_style(style::META, &theme)
                .text_color(theme.colors.muted_foreground)
                .child(t!("pane-loading"))
                .into_any_element();
        }
        if items.is_empty() && self.offline {
            let (title, text) = crate::offline::pane_empty(id.rsplit('.').next().unwrap_or(id));
            return style::centered_empty(LucideIcon::WifiOff, title, text, cx).into_any_element();
        }
        if items.is_empty() {
            return style::centered_empty(empty.0, empty.1, empty.2, cx).into_any_element();
        }
        let view = cx.entity().downgrade();
        div()
            .id(id)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .py(theme.space(2.))
            .children(items.iter().map(|item| {
                let listing_menus = crate::interactive::Menus::default();
                let channel = item.channel_name.to_string();
                let (jump_channel, jump_post) = (item.channel_id.clone(), item.post.id.clone());
                let jump_view = view.clone();
                div()
                    .pb(theme.space(2.))
                    .mb(theme.space(2.))
                    .border_b(style::hairline())
                    .border_color(theme.colors.border)
                    .child(
                        div()
                            .px(theme.space(4.))
                            .pb(theme.space(1.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .type_style(style::META, &theme)
                                    .text_color(theme.colors.muted_foreground)
                                    .child(if channel.is_empty() {
                                        item.post.day.to_string()
                                    } else {
                                        format!("{channel} · {}", item.post.day)
                                    }),
                            )
                            .child(
                                Button::new(gpui_kit::ElementId::Name(
                                    format!("{id}.{}.jump", item.post.id).into(),
                                ))
                                .variant(ButtonVariant::Link)
                                .size(ButtonSize::Xs)
                                .label(t!("pane-jump"))
                                .on_click(move |_, _, cx| {
                                    let event = RightPaneEvent::Jump {
                                        channel: jump_channel.clone(),
                                        post: jump_post.clone(),
                                    };
                                    jump_view.update(cx, |_, cx| cx.emit(event)).ok();
                                }),
                            ),
                    )
                    .child(Self::post_row(
                        &view,
                        &Post {
                            continues: false,
                            ..item.post.clone()
                        },
                        true,
                        MessageHighlight::None,
                        // Cards show as in Mattermost's lists: a permalink's
                        // preview, attachments, link previews. Their menus
                        // keep no state here.
                        (false, None, Some(&listing_menus), false),
                        self.presence_of(&item.post.author),
                        cx,
                    ))
                    .children(
                        item.post
                            .replies
                            .as_ref()
                            .map(|summary| Self::listed_replies(&item.post.id, summary, cx)),
                    )
            }))
            // `Some(loading)` when another page may follow.
            .when_some(more, |list, loading| {
                list.child(
                    div().px(theme.space(4.)).pb(theme.space(2.)).child(
                        Button::new(gpui_kit::ElementId::Name(format!("{id}.more").into()))
                            .variant(ButtonVariant::Outline)
                            .size(ButtonSize::Sm)
                            .w_full()
                            .disabled(loading)
                            .label(if loading {
                                t!("pane-search-loading-more")
                            } else {
                                t!("pane-search-more")
                            })
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(RightPaneEvent::SearchMore)),
                            ),
                    ),
                )
            })
            .into_any_element()
    }

    /// The Search listing: the field, a hint about modifiers, then the
    /// results under a count, or the state the search is in.
    fn search(&self, model: &SearchModel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let muted = theme.colors.muted_foreground;
        let recent = SettingsStore::global(cx)
            .read(cx)
            .get()
            .recent_searches
            .clone();
        let scope = model
            .all_teams
            .map(|all| self.search_scope(all, model.query.clone(), cx));
        let body = if model.query.is_empty() && !recent.is_empty() {
            self.recent_searches(&recent, cx).into_any_element()
        } else if model.query.is_empty() {
            style::centered_empty(
                LucideIcon::Search,
                t!("pane-search-empty"),
                t!("pane-search-empty-detail"),
                cx,
            )
            .into_any_element()
        } else if model.searching {
            div()
                .flex_1()
                .px(theme.space(4.))
                .py(theme.space(3.))
                .type_style(style::META, &theme)
                .text_color(muted)
                .child(t!("pane-searching", query = model.query.to_string()))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .when(!model.files.is_empty(), |body| {
                    body.child(self.search_tabs(model, cx))
                })
                .when(self.search_files_tab && !model.files.is_empty(), |body| {
                    body.child(self.found_files(&model.files, true, cx))
                })
                .when(!self.search_files_tab || model.files.is_empty(), |body| {
                    self.search_messages(body, model, cx)
                })
                .into_any_element()
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_shrink_0()
                    .px(theme.space(4.))
                    .pt(theme.space(3.))
                    .pb(theme.space(2.))
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.5))
                    .border_b(style::hairline())
                    .border_color(theme.colors.border)
                    // Caught on the way down, before the field moves its cursor.
                    .capture_action(
                        cx.listener(|this, _: &MoveDown, _, cx| this.step_suggestion(true, cx)),
                    )
                    .capture_action(
                        cx.listener(|this, _: &MoveUp, _, cx| this.step_suggestion(false, cx)),
                    )
                    .child(Input::new(&self.search).aria_label(t!("pane-search-placeholder")))
                    .when(!self.suggestions.is_empty(), |field| {
                        field.child(self.suggestion_list(cx))
                    })
                    .child(
                        div()
                            .type_style(style::META, &theme)
                            .text_color(muted)
                            .child(t!("pane-search-hint")),
                    )
                    .children(scope),
            )
            .child(body)
    }

    /// This team or All teams, as the web app's search offers someone on
    /// more than one team.
    fn search_scope(
        &self,
        all: bool,
        query: SharedString,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        crate::ui::toggle_group::ToggleGroup::new("right-pane.search.scope")
            .aria_label(t!("pane-search-scope"))
            .segmented(true)
            .value([SharedString::from(if all { "all" } else { "team" })])
            .item(
                crate::ui::toggle_group::ToggleGroupItem::new(
                    "right-pane.search.scope.team",
                    "team",
                )
                .child(t!("pane-search-this-team")),
            )
            .item(
                crate::ui::toggle_group::ToggleGroupItem::new("right-pane.search.scope.all", "all")
                    .child(t!("pane-search-all-teams")),
            )
            .on_change({
                move |next, _, cx| {
                    let Some(value) = next.first() else {
                        return;
                    };
                    let all = value.as_ref() == "all";
                    let query = query.clone();
                    view.update(cx, |_, cx| {
                        cx.emit(RightPaneEvent::SearchScope { all, query })
                    })
                    .ok();
                }
            })
    }

    /// The people or channels the word being typed could name.
    fn suggestion_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let muted = theme.colors.muted_foreground;
        div()
            .flex()
            .flex_col()
            .children(
                self.suggestions
                    .iter()
                    .enumerate()
                    .map(|(index, suggestion)| {
                        let insert = suggestion.insert.clone();
                        Button::new(gpui_kit::ElementId::Name(
                            format!("right-pane.search.suggestion.{index}").into(),
                        ))
                        .variant(if self.suggestion_at == Some(index) {
                            ButtonVariant::Secondary
                        } else {
                            ButtonVariant::Ghost
                        })
                        .w_full()
                        .justify_start()
                        .aria_label(t!(
                            "pane-search-suggestion",
                            query = suggestion.insert.to_string()
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(theme.space(2.))
                                .min_w_0()
                                .when_some(suggestion.user_id.clone(), |row, user_id| {
                                    let initial: String =
                                        suggestion.label.chars().take(1).collect();
                                    row.child(crate::avatars::with_picture(
                                        Avatar::new(gpui_kit::ElementId::Name(
                                            format!("right-pane.search.suggestion.{index}.avatar")
                                                .into(),
                                        ))
                                        .size(AvatarSize::Sm)
                                        .fallback(initial)
                                        .aria_label(suggestion.label.clone()),
                                        &user_id,
                                        cx,
                                    ))
                                })
                                .child(div().truncate().child(suggestion.label.clone()))
                                .child(
                                    div()
                                        .type_style(style::META, &theme)
                                        .text_color(muted)
                                        .child(suggestion.detail.clone()),
                                ),
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.accept_suggestion(insert.clone(), window, cx)
                            },
                        ))
                    }),
            )
    }

    /// The last searches, newest first, each one click from running again.
    fn recent_searches(
        &self,
        recent: &[String],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let muted = theme.colors.muted_foreground;
        div()
            .id("right-pane.recent-searches")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(theme.space(2.))
            .py(theme.space(2.))
            .flex()
            .flex_col()
            .child(
                div()
                    .px(theme.space(2.))
                    .pb(theme.space(1.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .type_style(style::LABEL, &theme)
                            .text_color(muted)
                            .child(t!("pane-recent-searches")),
                    )
                    .child(
                        Button::new("right-pane.recent-searches.clear")
                            .variant(ButtonVariant::Link)
                            .size(ButtonSize::Xs)
                            .label(t!("pane-recent-clear"))
                            .on_click(cx.listener(|_, _, _, cx| {
                                SettingsStore::global(cx).update(cx, |store, cx| {
                                    store.update(cx, |settings| settings.recent_searches.clear())
                                });
                                cx.notify();
                            })),
                    ),
            )
            .children(recent.iter().enumerate().map(|(index, query)| {
                let run: SharedString = query.clone().into();
                Button::new(gpui_kit::ElementId::Name(
                    format!("right-pane.recent-searches.{index}").into(),
                ))
                .variant(ButtonVariant::Ghost)
                .w_full()
                .justify_start()
                .aria_label(t!("pane-recent-again", query = query.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(2.))
                        .min_w_0()
                        .child(
                            lucide(LucideIcon::Clock)
                                .size(theme.space(4.))
                                .text_color(muted),
                        )
                        .child(div().truncate().child(query.clone())),
                )
                .on_click(
                    cx.listener(move |_, _, _, cx| cx.emit(RightPaneEvent::Search(run.clone()))),
                )
            }))
    }

    /// Channel info (PLAN §3 M1 navigation): what the channel is for, the
    /// actions on it, then its members with their presence.
    fn channel_info(
        &self,
        channel: &ChannelModel,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let muted = theme.colors.muted_foreground;
        let label = |text: String| {
            div()
                .type_style(style::LABEL, &theme)
                .text_color(muted)
                .child(text.to_uppercase())
        };
        let kind_icon = match channel.kind {
            ChannelKind::Public => Some(LucideIcon::Hash),
            ChannelKind::Private => Some(LucideIcon::Lock),
            ChannelKind::Direct { .. } | ChannelKind::Group { .. } => None,
        };
        let chip = |id: &'static str, text: SharedString, glyph: LucideIcon, on: bool| {
            Button::new(id)
                .variant(if on {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Outline
                })
                .size(ButtonSize::Sm)
                .aria_label(text.clone())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(1.5))
                        .child(
                            lucide(glyph)
                                .size(scaled(&theme, metrics::ICON_SMALL))
                                .text_color(if on { theme.colors.foreground } else { muted }),
                        )
                        .child(text),
                )
        };
        // As Mattermost's channel info offers, to people who may set them;
        // anyone in a group message may set its header.
        let may_edit = !channel.archived
            && match channel.kind {
                ChannelKind::Public | ChannelKind::Private => channel.rights.edit,
                ChannelKind::Group { .. } => true,
                ChannelKind::Direct { .. } => false,
            };
        let add_text = |id: &'static str, field: ChannelField, cx: &mut Context<Self>| {
            Button::new(id)
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Sm)
                .px_0()
                .label(match field {
                    ChannelField::Purpose => t!("pane-add-purpose"),
                    _ => t!("pane-add-header"),
                })
                .on_click(
                    cx.listener(move |_, _, _, cx| cx.emit(RightPaneEvent::EditChannel(field))),
                )
        };
        // As the official client's About area: a pencil shows beside the
        // name, purpose and header on hover, for people who may edit them.
        let pencil = |group: &'static str, field: ChannelField, cx: &mut Context<Self>| {
            let label = match field {
                ChannelField::Name => t!("pane-rename-channel"),
                ChannelField::Purpose => t!("pane-edit-purpose"),
                _ => t!("pane-edit-header"),
            };
            div()
                .flex_none()
                .invisible()
                .group_hover(group, |style| style.visible())
                .child(
                    Button::new(gpui_kit::ElementId::Name(format!("{group}.edit").into()))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::IconSm)
                        .aria_label(label)
                        .child(
                            lucide(LucideIcon::Pencil)
                                .size(scaled(&theme, metrics::ICON_SMALL))
                                .text_color(muted),
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(RightPaneEvent::EditChannel(field))
                        })),
                )
        };
        let channel_id = channel.id.clone();
        let (favorite_id, mute_id) = (channel_id.clone(), channel_id.clone());
        let (favorite, is_muted) = (channel.favorite, channel.muted);
        let leave = self.leave.clone();
        // A direct message is about its other person, as Mattermost's
        // info shows them: picture, name and position.
        let person = match channel.kind {
            ChannelKind::Direct { .. } => channel.person.as_deref().cloned(),
            _ => None,
        };
        let direct = person.is_some();
        let palette = Palette::read(cx);
        let about = div()
            .flex()
            .flex_col()
            .gap(theme.space(2.))
            .children(person.map(|person| {
                let initial: String = person.display_name.chars().take(1).collect();
                div()
                    .flex()
                    .items_center()
                    .gap(theme.space(3.))
                    .child(crate::avatars::with_picture(
                        Avatar::new("info.person.avatar")
                            .size(AvatarSize::Lg)
                            .fallback(initial)
                            .aria_label(person.display_name.clone())
                            .status(style::avatar_status(person.presence, &palette))
                            .ring_color(theme.colors.background),
                        &person.user_id,
                        cx,
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .type_style(style::TITLE, &theme)
                                    .text_color(theme.colors.foreground)
                                    .child(person.display_name.clone()),
                            )
                            .children(person.position.clone().map(|position| {
                                div()
                                    .truncate()
                                    .type_style(style::UI, &theme)
                                    .text_color(muted)
                                    .child(position)
                            })),
                    )
            }))
            .when(!direct, |about| {
                about.child(
                    div()
                        .group("info-name")
                        .flex()
                        .items_center()
                        .gap(theme.space(1.5))
                        .type_style(style::TITLE, &theme)
                        .text_color(theme.colors.foreground)
                        .children(kind_icon.map(|glyph| {
                            lucide(glyph)
                                .size(scaled(&theme, metrics::ICON))
                                .text_color(muted)
                        }))
                        .child(div().min_w_0().child(channel.name.clone()))
                        .when(may_edit && kind_icon.is_some(), |row| {
                            row.child(pencil("info-name", ChannelField::Name, cx))
                        }),
                )
            })
            .children(channel.purpose.clone().map(|text| {
                div()
                    .group("info-purpose")
                    .flex()
                    .items_start()
                    .gap(theme.space(1.5))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_style(style::BODY, &theme)
                            .text_color(theme.colors.foreground)
                            .child(text),
                    )
                    .when(may_edit && kind_icon.is_some(), |row| {
                        row.child(pencil("info-purpose", ChannelField::Purpose, cx))
                    })
            }))
            .when(
                may_edit && kind_icon.is_some() && channel.purpose.is_none(),
                |about| {
                    about.child(div().flex().child(add_text(
                        "info.add-purpose",
                        ChannelField::Purpose,
                        cx,
                    )))
                },
            )
            .children(channel.header.clone().map(|text| {
                // Rendered, as Mattermost shows it, not its Markdown source.
                let link_view = cx.weak_entity();
                div()
                    .group("info-header")
                    .flex()
                    .items_start()
                    .gap(theme.space(1.5))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_style(style::UI, &theme)
                            .text_color(muted)
                            .child(crate::links::markdown_body(
                                "info.header.body",
                                &text,
                                &[],
                                move |url, _, cx| {
                                    let url = url.clone();
                                    link_view
                                        .update(cx, |this, cx| this.open_post_link(url, cx))
                                        .ok();
                                },
                                None,
                                cx,
                            )),
                    )
                    .when(may_edit, |row| {
                        row.child(pencil("info-header", ChannelField::Header, cx))
                    })
            }))
            .when(may_edit && channel.header.is_none(), |about| {
                about.child(div().flex().child(add_text(
                    "info.add-header",
                    ChannelField::Header,
                    cx,
                )))
            })
            // The end of its address, which Rename channel edits, as the
            // official About area shows it.
            .children(
                channel
                    .link
                    .as_ref()
                    .filter(|_| kind_icon.is_some())
                    .and_then(|link| link.rsplit('/').next())
                    .filter(|handle| !handle.is_empty())
                    .map(|handle| {
                        div()
                            .type_style(style::META, &theme)
                            .text_color(muted)
                            .child(t!("pane-channel-handle", handle = handle.to_string()))
                    }),
            )
            // As in Mattermost, for people who script against the API or
            // report a problem.
            .child(
                div()
                    .type_style(style::META, &theme)
                    .text_color(muted)
                    .child(t!("pane-channel-id", id = channel.id.to_string())),
            );
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(theme.space(2.))
            .child(
                chip(
                    "info.favorite",
                    if favorite {
                        t!("pane-favorited")
                    } else {
                        t!("pane-favorite")
                    },
                    LucideIcon::Star,
                    favorite,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let favorite = !favorite;
                    this.mutate_info(|channel| channel.favorite = favorite, cx);
                    cx.emit(RightPaneEvent::ToggleFavorite {
                        channel: favorite_id.clone(),
                        favorite,
                    });
                })),
            )
            .child(
                chip(
                    "info.mute",
                    if is_muted {
                        t!("pane-muted")
                    } else {
                        t!("pane-mute")
                    },
                    if is_muted {
                        LucideIcon::BellOff
                    } else {
                        LucideIcon::Bell
                    },
                    is_muted,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let muted = !is_muted;
                    this.mutate_info(|channel| channel.muted = muted, cx);
                    cx.emit(RightPaneEvent::ToggleMute {
                        channel: mute_id.clone(),
                        muted,
                    });
                })),
            )
            .child(
                chip(
                    "info.pinned",
                    t!("pane-pinned-count", count = channel.pinned),
                    LucideIcon::Pin,
                    false,
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(RightPaneEvent::OpenPinned))),
            )
            .child(
                chip(
                    "info.files",
                    if channel.files > 0 {
                        t!("pane-files-count", count = channel.files)
                    } else {
                        t!("pane-files")
                    },
                    LucideIcon::Paperclip,
                    false,
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(RightPaneEvent::OpenChannelFiles))),
            )
            // As in Mattermost's channel info: its notification preferences
            // and its link.
            .child(
                chip(
                    "info.notifications",
                    t!("pane-notifications"),
                    LucideIcon::BellRing,
                    false,
                )
                .on_click(
                    cx.listener(|_, _, _, cx| cx.emit(RightPaneEvent::OpenChannelNotifications)),
                ),
            )
            .child({
                let channel_id = channel_id.clone();
                chip(
                    "info.copy-link",
                    t!("pane-copy-link"),
                    LucideIcon::Link,
                    false,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(RightPaneEvent::CopyChannelLink(channel_id.clone()))
                }))
            });
        // Leaving sits on its own line, away from the toggles.
        let actions = div()
            .flex()
            .flex_col()
            .gap(theme.space(2.))
            .items_start()
            .child(actions)
            .when(kind_icon.is_some(), |actions| {
                actions.child(
                    Button::new("info.leave")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .aria_label(t!("pane-leave-channel"))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(theme.space(1.5))
                                .text_color(theme.colors.destructive)
                                .child(
                                    lucide(LucideIcon::LogOut)
                                        .size(scaled(&theme, metrics::ICON_SMALL))
                                        .text_color(theme.colors.destructive),
                                )
                                .child(t!("pane-leave")),
                        )
                        .on_click(move |_, window, cx| leave.open(window, cx)),
                )
            });
        let is_channel = kind_icon.is_some();
        // An archived channel's members are fixed until it is unarchived;
        // the server refuses adds and removals.
        let manage_members = is_channel && channel.rights.members && !channel.archived;
        // A group message's "Add" starts a bigger group, which anyone may.
        let add_members =
            manage_members || matches!(channel.kind, crate::sidebar::ChannelKind::Group { .. });
        let view = cx.entity().downgrade();
        let me = self.me.clone();
        let me_username = self.me_username.clone();
        let can_manage = channel.rights.roles && !channel.archived;
        let manageable = is_channel && (can_manage || manage_members);
        let managing = manageable && self.managing_members.as_ref() == Some(&channel.id);
        let manage_channel = channel.id.clone();
        // As in Mattermost: channel admins first, then everyone else, each
        // A to Z, narrowed by the member search.
        let typed = self.member_filter.read(cx).value().trim().to_lowercase();
        let query = (is_channel && self.member_filter_channel == channel.id).then_some(typed);
        let mut shown: Vec<_> = channel
            .profiles
            .iter()
            .filter(|profile| {
                query.as_deref().is_none_or(|query| {
                    profile.display_name.to_lowercase().contains(query)
                        || profile.username.to_lowercase().contains(query)
                })
            })
            .map(|profile| (profile, channel.admins.contains(&profile.user_id)))
            .collect();
        shown.sort_by_cached_key(|(profile, _)| profile.display_name.to_lowercase());
        let (admins, others): (Vec<_>, Vec<_>) = shown.into_iter().partition(|(_, admin)| *admin);
        let sections = if is_channel && !admins.is_empty() {
            vec![
                (t!("pane-channel-admins"), admins),
                (t!("pane-channel-members"), others),
            ]
        } else {
            vec![(
                SharedString::default(),
                admins.into_iter().chain(others).collect(),
            )]
        };
        let members = div()
            .flex()
            .flex_col()
            .gap(theme.space(1.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb(theme.space(1.))
                    .child(label(
                        t!("pane-members", count = channel.members).to_string(),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme.space(1.))
                            .when(manageable, |row| {
                                row.child(
                                    Button::new("info.members.manage")
                                        .variant(if managing {
                                            ButtonVariant::Secondary
                                        } else {
                                            ButtonVariant::Ghost
                                        })
                                        .size(ButtonSize::Xs)
                                        .label(if managing {
                                            t!("pane-manage-done")
                                        } else {
                                            t!("pane-manage")
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.managing_members = if managing {
                                                None
                                            } else {
                                                Some(manage_channel.clone())
                                            };
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(add_members, |row| {
                                row.child(
                                    Button::new("info.members.add")
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Xs)
                                        .aria_label(t!("pane-add-members"))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(theme.space(1.))
                                                .child(
                                                    lucide(LucideIcon::UserPlus)
                                                        .size(scaled(&theme, metrics::ICON_SMALL))
                                                        .text_color(theme.colors.foreground),
                                                )
                                                .child(t!("pane-add")),
                                        )
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(RightPaneEvent::AddMembers)
                                        })),
                                )
                            }),
                    ),
            )
            .when(is_channel, |members| {
                members.child(
                    Input::new(&self.member_filter)
                        .aria_label(t!("pane-search-members"))
                        .mb(theme.space(1.)),
                )
            })
            .when(
                managing && channel.rights.guests_only_removable,
                |members| {
                    members.child(
                        div()
                            .mb(theme.space(1.))
                            .type_style(style::META, &theme)
                            .text_color(theme.colors.muted_foreground)
                            .child(t!("pane-guests-only-removable")),
                    )
                },
            )
            .children(sections.into_iter().flat_map(|(title, profiles)| {
                let rows: Vec<_> = profiles
                    .into_iter()
                    .map(|(profile, admin)| {
                        let others = if me_username.is_empty() {
                            profile.display_name != me
                        } else {
                            profile.username != me_username
                        };
                        let roles = can_manage && others;
                        // In a group-synced channel people come and go
                        // with their groups; only bots are removed by hand.
                        let removable = manage_members
                            && others
                            && (!channel.rights.group_synced
                                || profile.tag == Some(crate::profile::AuthorTag::Bot))
                            && (!channel.rights.guests_only_removable
                                || profile.tag == Some(crate::profile::AuthorTag::Guest));
                        Self::member_row(profile, admin, (roles, removable), managing, &view, cx)
                            .into_any_element()
                    })
                    .collect();
                let heading = (!rows.is_empty() && !title.is_empty()).then(|| {
                    div()
                        .pt(theme.space(2.))
                        .child(label(title.to_string()))
                        .into_any_element()
                });
                heading.into_iter().chain(rows)
            }))
            .when(channel.profiles.len() < channel.members, |members| {
                members.child(
                    Button::new("info.members.all")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .label(t!("pane-all-members", count = channel.members))
                        .on_click(move |_, _, cx| {
                            let event = RightPaneEvent::LoadMembers(channel_id.clone());
                            view.update(cx, |_, cx| cx.emit(event)).ok();
                        }),
                )
            });
        div()
            .id("right-pane.info")
            .overflow_y_scroll()
            .size_full()
            .flex()
            .flex_col()
            .gap(theme.space(5.))
            .p(theme.space(4.))
            .when(channel.archived, |pane| {
                pane.child(archived_note(channel.rights.unarchive, &theme, cx))
            })
            .child(about)
            .child(actions)
            .when(!direct, |pane| pane.child(members))
    }

    /// One member: avatar with presence, name and handle, opening the
    /// profile card.
    /// The right-click menu of a member the user manages: their admin role
    /// and removing them (#208).
    fn member_items(
        view: &gpui_kit::WeakEntity<Self>,
        profile: &UserProfile,
        admin: bool,
        (roles, removable): (bool, bool),
    ) -> Vec<MenuItem> {
        let (role_view, role_user) = (view.clone(), profile.user_id.clone());
        let (view, user_id) = (view.clone(), profile.user_id.clone());
        let role = if admin {
            t!("pane-remove-admin")
        } else {
            t!("pane-make-admin")
        };
        let mut items = Vec::new();
        if roles {
            items.push(
                MenuItem::new("info.member.admin", role).on_click(move |_, _, cx| {
                    let event = RightPaneEvent::SetChannelAdmin {
                        user_id: role_user.clone(),
                        admin: !admin,
                    };
                    role_view.update(cx, |_, cx| cx.emit(event)).ok();
                }),
            );
        }
        if removable {
            items.push(
                MenuItem::new("info.member.remove", t!("pane-remove-member"))
                    .destructive()
                    .on_click(move |_, _, cx| {
                        let event = RightPaneEvent::RemoveMember {
                            user_id: user_id.clone(),
                        };
                        view.update(cx, |_, cx| cx.emit(event)).ok();
                    }),
            );
        }
        items
    }

    /// One member, with an Admin badge for a channel admin. `roles` (a
    /// channel admin's) and `removable` (managing members) fill its
    /// right-click menu, [`Self::member_items`].
    fn member_row(
        profile: &UserProfile,
        admin: bool,
        (roles, removable): (bool, bool),
        managing: bool,
        view: &gpui_kit::WeakEntity<Self>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let menu_view = view.clone();
        let menu_profile = profile.clone();
        let theme = UiTheme::read(cx).clone();
        let palette = Palette::read(cx);
        let initial: String = profile.display_name.chars().take(1).collect();
        let username = profile.username.clone();
        let (row_profile, card_profile) = (profile.clone(), profile.clone());
        let (message_view, mention_view) = (view.clone(), view.clone());
        popover(gpui_kit::ElementId::Name(
            format!("info.member.{username}.popover").into(),
        ))
        .offset(px(4.))
        .trigger_with(move |_, _, cx| {
            let (role_view, role_profile) = (menu_view.clone(), menu_profile.clone());
            let (menu_view, menu_profile) = (menu_view.clone(), menu_profile.clone());
            div()
                .id(gpui_kit::ElementId::Name(
                    format!("info.member.{}", row_profile.username).into(),
                ))
                .when(roles || removable, |row| {
                    row.on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        move |event: &gpui_kit::MouseDownEvent, window, cx| {
                            let items = Self::member_items(
                                &menu_view,
                                &menu_profile,
                                admin,
                                (roles, removable),
                            );
                            let at = event.position;
                            menu_view
                                .update(cx, |this, cx| this.open_menu(items, at, window, cx))
                                .ok();
                        },
                    )
                })
                .h(scaled(&theme, metrics::ROW_HEIGHT + 8.))
                .px(theme.space(2.))
                .mx(theme.space(-2.))
                .rounded(theme.radius.md)
                .flex()
                .items_center()
                .gap(theme.space(3.))
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.accent))
                .child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .child(crate::avatars::with_picture(
                            Avatar::new(gpui_kit::ElementId::Name(
                                format!("info.member.{}.avatar", row_profile.username).into(),
                            ))
                            .size(AvatarSize::Sm)
                            .fallback(initial.clone())
                            .aria_label(row_profile.display_name.clone())
                            .status(style::avatar_status(row_profile.presence, &palette))
                            .ring_color(theme.colors.background),
                            &row_profile.user_id,
                            cx,
                        )),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .type_style(style::UI, &theme)
                        .text_color(theme.colors.foreground)
                        .child(row_profile.display_name.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .type_style(style::META, &theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(format!("@{}", row_profile.username)),
                )
                .when(managing && (roles || removable), |row| {
                    let (menu_view, menu_profile) = (role_view, role_profile);
                    // The row's own press opens the profile card; the role
                    // button keeps its press to itself.
                    row.child(div().flex_1()).child(
                        div()
                            .flex_shrink_0()
                            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .child(
                                Button::new(gpui_kit::ElementId::Name(
                                    format!("info.member.{}.role", row_profile.username).into(),
                                ))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Xs)
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(theme.space(1.))
                                        .child(if admin {
                                            t!("pane-admin")
                                        } else {
                                            t!("pane-member")
                                        })
                                        .child(
                                            lucide(LucideIcon::ChevronDown)
                                                .size(scaled(&theme, metrics::ICON_SMALL))
                                                .text_color(theme.colors.muted_foreground),
                                        ),
                                )
                                .on_click(
                                    move |event: &gpui_kit::ClickEvent, window, cx| {
                                        cx.stop_propagation();
                                        let items = Self::member_items(
                                            &menu_view,
                                            &menu_profile,
                                            admin,
                                            (roles, removable),
                                        );
                                        let at = event.position();
                                        menu_view
                                            .update(cx, |this, cx| {
                                                this.open_menu(items, at, window, cx)
                                            })
                                            .ok();
                                    },
                                ),
                            ),
                    )
                })
                .when(admin && !(managing && (roles || removable)), |row| {
                    row.child(
                        Badge::new(t!("pane-admin"))
                            .variant(BadgeVariant::Secondary)
                            .flex_shrink_0()
                            .h(theme.space(4.5))
                            .px(theme.space(1.5))
                            .text_size(theme.text(10.)),
                    )
                })
                .into_any_element()
        })
        .content(move |_, _, cx| {
            let (message_profile, mention_profile) = (card_profile.clone(), card_profile.clone());
            let (message_view, mention_view) = (message_view.clone(), mention_view.clone());
            if card_profile.attributes.is_none() {
                let (view, user_id) = (message_view.clone(), card_profile.user_id.clone());
                cx.defer(move |cx| {
                    view.update(cx, |_, cx| cx.emit(RightPaneEvent::ProfileShown(user_id)))
                        .ok();
                });
            }
            let (close_message, close_mention, close_view) =
                (cx.entity(), cx.entity(), cx.entity());
            let (view_view, view_profile) = (mention_view.clone(), card_profile.clone());
            let (add_view, add_profile, close_add) =
                (mention_view.clone(), card_profile.clone(), cx.entity());
            let own = card_profile.own;
            let close_status = cx.entity();
            profile_card(
                &username,
                &card_profile,
                ProfileActions {
                    on_message: Box::new(move |window, cx| {
                        close_message.update(cx, |state, cx| state.dismiss(window, cx));
                        let event = RightPaneEvent::OpenDirect {
                            user_id: message_profile.user_id.clone(),
                            username: message_profile.username.clone(),
                            display_name: message_profile.display_name.clone(),
                        };
                        message_view.update(cx, |_, cx| cx.emit(event)).ok();
                    }),
                    on_mention: Box::new(move |window, cx| {
                        close_mention.update(cx, |state, cx| state.dismiss(window, cx));
                        if own {
                            window.dispatch_action(Box::new(crate::profile::EditProfile), cx);
                            return;
                        }
                        let event = RightPaneEvent::Mention(mention_profile.username.clone());
                        mention_view.update(cx, |_, cx| cx.emit(event)).ok();
                    }),
                    on_view: Some(Box::new(move |window, cx| {
                        close_view.update(cx, |state, cx| state.dismiss(window, cx));
                        let event = RightPaneEvent::ViewProfile(view_profile.clone());
                        view_view.update(cx, |_, cx| cx.emit(event)).ok();
                    })),
                    on_add_to_channel: (!own).then(|| -> crate::profile::ProfileAction {
                        Box::new(move |window, cx| {
                            close_add.update(cx, |state, cx| state.dismiss(window, cx));
                            let event = RightPaneEvent::AddToChannel(add_profile.clone());
                            add_view.update(cx, |_, cx| cx.emit(event)).ok();
                        })
                    }),
                    on_set_status: own.then(|| -> crate::profile::ProfileAction {
                        Box::new(move |window, cx| {
                            close_status.update(cx, |state, cx| state.dismiss(window, cx));
                            window.dispatch_action(Box::new(crate::profile::SetStatus), cx);
                        })
                    }),
                },
                cx,
            )
        })
    }

    /// "Leave #design?" with the action named in the button.
    fn leave_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let name: SharedString = match self.content.as_ref() {
            Some(RightPaneContent::ChannelInfo(channel)) => format!("#{}", channel.name).into(),
            _ => t!("pane-leave-this-channel"),
        };
        let popup = dialog_popup("channel.leave.popup", t!("pane-leave-channel"), cx)
            .child(
                dialog_title("channel.leave.title", cx)
                    .child(t!("pane-leave-title", name = name.to_string())),
            )
            .child(
                dialog_description("channel.leave.description", cx)
                    .child(t!("pane-leave-description")),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(theme.space(2.))
                    .pt(theme.space(2.))
                    .child(
                        alert_dialog_cancel("channel.leave.cancel")
                            .variant(ButtonVariant::Outline)
                            .label(t!("pane-leave-cancel")),
                    )
                    .child(
                        alert_dialog_action("channel.leave.confirm")
                            .variant(ButtonVariant::Destructive)
                            .label(t!("pane-leave")),
                    ),
            );
        let view = cx.entity().downgrade();
        alert_dialog("channel.leave", &self.leave, popup, window, cx).on_ok(move |_, _, cx| {
            view.update(cx, |this, cx| {
                if let Some(RightPaneContent::ChannelInfo(channel)) = this.content.as_ref() {
                    cx.emit(RightPaneEvent::Leave(channel.id.clone()));
                }
            })
            .ok();
            true
        })
    }
}

impl Render for RightPaneView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.composer_cap = style::composer_cap(window);
        self.watch_burns(cx);
        if self.focus_reply && matches!(self.content, Some(RightPaneContent::Thread(_))) {
            self.focus_reply = false;
            self.composer
                .update(cx, |composer, cx| composer.focus(window, cx));
        }
        let theme = UiTheme::read(cx).clone();
        let root = div()
            .child(self.lightbox(window, cx))
            .child(self.leave_dialog(window, cx))
            .child(self.discard_dialog(window, cx))
            .child(self.schedule_dialog.clone())
            .child(self.remind_dialog.clone())
            .children(self.post_picker(window, cx))
            .child(
                Menu::new(&self.menu, t!("pane-message-actions"))
                    .context_area(div())
                    .disabled(true),
            )
            .key_context(actions::RIGHT_PANE)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &CloseRightPane, _, cx| cx.emit(RightPaneEvent::Close)))
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(theme.colors.background)
            .border_l(style::hairline())
            .border_color(theme.colors.border);
        if let Some(RightPaneContent::Thread(thread)) = &self.content {
            let posts: Vec<Post> = std::iter::once(&thread.root)
                .chain(&thread.replies)
                .filter(|post| !post.embeds.is_empty())
                .cloned()
                .collect();
            self.action_menus
                .borrow_mut()
                .sync(&posts, window, cx, |this, choice, cx| {
                    this.run_action(choice, cx)
                });
        }
        match self.content.clone() {
            Some(RightPaneContent::Thread(thread)) => root
                .child(self.chromed_header(window, t!("pane-thread"), Some(thread.place()), cx))
                .child(div().flex_1().min_h_0().child(self.thread(&thread, cx))),
            Some(RightPaneContent::ChannelInfo(channel)) => root
                .child(self.chromed_header(window, t!("pane-channel-info"), None, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(self.channel_info(&channel, cx)),
                ),
            Some(RightPaneContent::ChannelFiles {
                channel_name,
                files,
            }) => root
                .child(self.chromed_header(
                    window,
                    t!("pane-files"),
                    Some(match channel_name.as_ref() {
                        name if name.contains(' ') => name.to_string().into(),
                        name => format!("#{name}").into(),
                    }),
                    cx,
                ))
                .child(self.channel_files(files.as_deref(), cx)),
            Some(RightPaneContent::Pinned {
                channel_name,
                posts,
            }) => root
                .child(self.chromed_header(
                    window,
                    t!("pane-pinned"),
                    Some(match channel_name.as_ref() {
                        name if name.contains(' ') => name.to_string().into(),
                        name => format!("#{name}").into(),
                    }),
                    cx,
                ))
                .child(self.listing(
                    "right-pane.pinned",
                    &posts,
                    (
                        LucideIcon::Pin,
                        t!("pane-pinned-empty"),
                        t!("pane-pinned-empty-detail"),
                    ),
                    None,
                    cx,
                )),
            Some(RightPaneContent::EditHistory(versions)) => root
                .child(self.chromed_header(window, t!("pane-edit-history"), None, cx))
                .child(self.edit_history(&versions, cx)),
            Some(RightPaneContent::Saved(posts)) => root
                .child(self.chromed_header(window, t!("pane-saved"), None, cx))
                .child(self.listing(
                    "right-pane.saved",
                    &posts,
                    (
                        LucideIcon::Bookmark,
                        t!("pane-saved-empty"),
                        t!("pane-saved-empty-detail"),
                    ),
                    None,
                    cx,
                )),
            Some(RightPaneContent::Mentions(posts)) => {
                let (shown, filtered) = self.filtered_mentions(&posts, cx);
                let empty = if filtered {
                    (
                        LucideIcon::Funnel,
                        t!("pane-mentions-filtered-empty"),
                        t!("pane-mentions-filtered-empty-detail"),
                    )
                } else {
                    (
                        LucideIcon::AtSign,
                        t!("pane-mentions-empty"),
                        t!("pane-mentions-empty-detail"),
                    )
                };
                root.child(self.chromed_header(window, t!("pane-mentions"), None, cx))
                    .when(!posts.is_empty(), |root| {
                        root.child(self.mention_filters(cx))
                    })
                    .child(self.listing("right-pane.mentions", &shown, empty, None, cx))
            }
            Some(RightPaneContent::Unreads(posts)) => root
                .child(self.chromed_header(window, t!("pane-unreads"), None, cx))
                .child(self.listing(
                    "right-pane.unreads",
                    &posts,
                    (
                        LucideIcon::Inbox,
                        t!("pane-unreads-empty"),
                        t!("pane-unreads-empty-detail"),
                    ),
                    None,
                    cx,
                )),
            Some(RightPaneContent::Search(model)) => root
                .child(self.chromed_header(window, t!("pane-search"), None, cx))
                .child(self.search(&model, cx)),
            Some(RightPaneContent::Profile(profile)) => {
                let (message_view, mention_view) =
                    (cx.entity().downgrade(), cx.entity().downgrade());
                let (message_profile, username) = (profile.clone(), profile.username.clone());
                let own = profile.own;
                root.child(self.chromed_header(window, t!("pane-profile"), None, cx))
                    .child(div().flex_1().min_h_0().child(profile_pane(
                        &profile,
                        Box::new(move |_, cx| {
                            let event = RightPaneEvent::OpenDirect {
                                user_id: message_profile.user_id.clone(),
                                username: message_profile.username.clone(),
                                display_name: message_profile.display_name.clone(),
                            };
                            message_view.update(cx, |_, cx| cx.emit(event)).ok();
                        }),
                        Box::new(move |window, cx| {
                            if own {
                                window.dispatch_action(Box::new(crate::profile::EditProfile), cx);
                                return;
                            }
                            let event = RightPaneEvent::Mention(username.clone());
                            mention_view.update(cx, |_, cx| cx.emit(event)).ok();
                        }),
                        (!own).then(|| -> crate::profile::ProfileAction {
                            let (add_view, add_profile) =
                                (cx.entity().downgrade(), profile.clone());
                            Box::new(move |_, cx| {
                                let event = RightPaneEvent::AddToChannel(add_profile.clone());
                                add_view.update(cx, |_, cx| cx.emit(event)).ok();
                            })
                        }),
                        cx,
                    )))
            }
            // Offline, a thread that is not cached never arrives (#163).
            None if self.offline => {
                let (title, text) = crate::offline::pane_empty("thread");
                root.child(self.chromed_header(window, t!("pane-thread"), None, cx))
                    .child(style::centered_empty(LucideIcon::WifiOff, title, text, cx))
            }
            None => root
                .child(self.chromed_header(window, t!("pane-thread"), None, cx))
                .child(Self::empty(cx)),
        }
    }
}

/// The note a thread shows in place of its composer when no reply can be
/// posted.
fn closed_note(note: SharedString, theme: &UiTheme) -> impl IntoElement + use<> {
    div()
        .flex_shrink_0()
        .mx(theme.space(4.))
        .mb(theme.space(4.))
        .px(theme.space(4.))
        .py(theme.space(3.))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .bg(theme.colors.muted)
        .type_style(style::UI, theme)
        .text_color(theme.colors.foreground)
        .child(note)
}

/// The official Channel info's note on an archived channel, with
/// Unarchive for those who may.
fn archived_note(
    may_unarchive: bool,
    theme: &UiTheme,
    cx: &mut Context<RightPaneView>,
) -> impl IntoElement + use<> {
    div()
        .px(theme.space(3.))
        .py(theme.space(2.5))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .bg(theme.colors.muted)
        .flex()
        .items_center()
        .gap(theme.space(2.5))
        .child(
            lucide(LucideIcon::Archive)
                .size(scaled(theme, metrics::ICON_SMALL))
                .text_color(theme.colors.muted_foreground),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .type_style(style::UI, theme)
                .text_color(theme.colors.foreground)
                .child(t!("pane-archived")),
        )
        .when(may_unarchive, |note| {
            note.child(
                Button::new("info.unarchive")
                    .variant(ButtonVariant::Outline)
                    .size(ButtonSize::Sm)
                    .label(t!("chan-unarchive"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RightPaneEvent::Unarchive))),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::queued;

    #[test]
    fn arrows_walk_the_suggestions_and_wrap() {
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(2), 3, true), Some(0));
        assert_eq!(step(Some(0), 3, false), Some(2));
        assert_eq!(step(Some(1), 3, true), Some(2));
        assert_eq!(step(None, 0, true), None);
    }

    #[test]
    fn from_and_in_suggest_people_and_channels_for_the_last_word() {
        let hints = SearchHints {
            channels: vec![
                ("town-square".into(), "Town Square".into()),
                ("random".into(), "Random".into()),
            ],
            people: vec![
                ("ada".into(), "Ada Lovelace".into(), "u1".into()),
                ("alan".into(), "Alan Turing".into(), "u2".into()),
            ],
            today: None,
        };
        let inserts = |query: &str| {
            suggestions(query, &hints)
                .into_iter()
                .map(|s| s.insert.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(inserts("deploy from:a"), ["from:ada", "from:alan"]);
        assert_eq!(inserts("from:@tur"), ["from:alan"]);
        assert_eq!(inserts("in:squ"), ["in:town-square"]);
        assert_eq!(inserts("in:"), ["in:town-square", "in:random"]);
        // A finished word, a plain word and an exact match suggest nothing.
        assert!(inserts("from:ada ").is_empty());
        assert!(inserts("lunch").is_empty());
        assert!(inserts("in:random").is_empty());
        assert_eq!(typed_author("deploy from:@ad"), Some("ad"));
        assert_eq!(typed_author("from:ada "), None);
        assert_eq!(typed_author("in:ra"), None);
        // Leaving someone or a channel out suggests the same names.
        assert_eq!(inserts("deploy -from:al"), ["-from:alan"]);
        assert_eq!(inserts("-in:ran"), ["-in:random"]);
        assert!(inserts("-in:random").is_empty());
        assert_eq!(typed_author("-from:@ad"), Some("ad"));
    }

    #[test]
    fn date_modifiers_suggest_recent_days() {
        let hints = SearchHints {
            today: Some(jiff::civil::date(2026, 11, 5)),
            ..SearchHints::default()
        };
        let shown = |query: &str| {
            suggestions(query, &hints)
                .into_iter()
                .map(|s| format!("{} {}", s.insert, s.label))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shown("deploy on:")[..3],
            [
                "on:2026-11-05 Today",
                "on:2026-11-04 Yesterday",
                "on:2026-11-03 Tuesday"
            ]
        );
        assert_eq!(shown("on:").len(), SUGGESTIONS);
        // By name or by date, for each modifier.
        assert_eq!(shown("before:yes"), ["before:2026-11-04 Yesterday"]);
        // November 5 back to November 1.
        assert_eq!(shown("after:2026-11-0").len(), 5);
        assert_eq!(shown("on:mon"), ["on:2026-11-02 Monday"]);
        // A whole date, or one further back, suggests nothing.
        assert!(shown("on:2026-11-05").is_empty());
        assert!(shown("on:2025").is_empty());
        // Without today, the modifiers suggest nothing.
        assert!(suggestions("on:", &SearchHints::default()).is_empty());
    }

    use std::cell::RefCell;
    use std::rc::Rc;

    fn post(id: &str) -> Post {
        Post {
            burn: None,
            remote: false,
            webhook: None,
            tag: None,
            author_status: None,
            created_ms: 0,
            id: id.to_string().into(),
            author: "Ada".into(),
            author_id: SharedString::default(),
            kind: crate::channel::PostKind::Regular,
            time: 600,
            day: "Today".into(),
            date: SharedString::default(),
            body: format!("Reply {id}").into(),
            reactions: vec![],
            mentions_me: false,
            own_mentions: Default::default(),
            edited: false,
            continues: false,
            mine: false,
            saved: false,
            pinned: false,
            status: PostStatus::Sent,
            replies: None,
            follow_message: None,
            root_id: "root".into(),
            reply_to: None,
            files: vec![],
            embeds: vec![],
            image_sizes: vec![],
            priority: None,
        }
    }

    /// The thread with replies `r{from}` to `r{to - 1}` of 500 loaded.
    fn thread(replies: std::ops::Range<usize>, older: bool, failed: bool) -> ThreadModel {
        ThreadModel {
            channel_id: "c-town".into(),
            channel_name: "town".into(),
            direct: false,
            closed: None,
            root: Post {
                root_id: SharedString::default(),
                ..post("root")
            },
            replies: replies.map(|i| post(&format!("r{i}"))).collect(),
            following: false,
            reply_count: 500,
            older,
            failed_older: failed,
            no_reactions: false,
        }
    }

    fn pane(
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        Entity<RightPaneView>,
        Rc<RefCell<Vec<RightPaneEvent>>>,
        gpui_kit::VisualTestContext,
    ) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let window = cx.add_window(|window, cx| RightPaneView::new("me", window, cx));
        let view = window.root(cx).unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &RightPaneEvent, _| {
                events.borrow_mut().push(event.clone());
            })
            .detach();
        });
        let cx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        (view, events, cx)
    }

    fn draw(cx: &mut gpui_kit::VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// A listing draws inside the pane's own render, where the pane cannot
    /// read itself: its authors' presence comes from the pane directly.
    /// Before, opening Saved, Pinned, Mentions or a search with results
    /// panicked.
    #[gpui_kit::test]
    fn a_listing_draws_with_its_authors_presence(cx: &mut gpui_kit::TestAppContext) {
        let (view, _, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_profiles(
                    vec![UserProfile {
                        attributes: None,
                        user_id: "ada".into(),
                        username: "ada".into(),
                        display_name: "Ada".into(),
                        position: None,
                        presence: Presence::Online,
                        status: None,
                        time_zone: None,
                        tag: None,
                        email: None,
                        last_active: None,
                        full_name: None,
                        role: None,
                        own: false,
                    }],
                    cx,
                );
                pane.set_content(
                    Some(RightPaneContent::Saved(vec![ListedPost {
                        channel_id: "c-town".into(),
                        channel_name: "town".into(),
                        post: post("s1"),
                    }])),
                    cx,
                );
            })
        });
        draw(&mut cx);
        assert_eq!(
            view.read_with(&cx, |pane, _| pane.presence_of("Ada")),
            Some(Presence::Online)
        );
    }

    /// #620, #680: a thread post shows the channel's hover toolbar, and
    /// its add-reaction button opens the full emoji picker.
    #[gpui_kit::test]
    fn a_thread_post_can_be_reacted_to_from_its_hover_toolbar(cx: &mut gpui_kit::TestAppContext) {
        let (view, _, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(thread(0..2, false, false), cx)
            })
        });
        draw(&mut cx);
        let row = cx.debug_bounds("thread.r1").expect("the reply is drawn");
        cx.simulate_mouse_move(row.center(), None, Default::default());
        draw(&mut cx);
        let react = cx
            .debug_bounds("thread.r1.react")
            .expect("hovering shows the add-reaction button");
        cx.simulate_click(react.center(), Default::default());
        assert!(view.read_with(&cx, |pane, _| pane.picker_open));
    }

    /// #620: a reaction a reply doesn't have yet shows at once and is
    /// sent. Before, only an emoji already on the reply could be added.
    #[gpui_kit::test]
    fn a_new_reaction_on_a_reply_shows_and_is_sent(cx: &mut gpui_kit::TestAppContext) {
        let (view, events, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(thread(0..2, false, false), cx);
                pane.toggle_reaction("r1".into(), "👍".into(), cx);
            })
        });
        let reactions = view.read_with(&cx, |pane, _| {
            pane.thread_post(&"r1".into())
                .map(|post| post.reactions.clone())
                .unwrap_or_default()
        });
        assert_eq!(reactions.len(), 1);
        assert_eq!(
            (
                reactions[0].emoji.as_ref(),
                reactions[0].count,
                reactions[0].mine
            ),
            ("👍", 1, true)
        );
        assert_eq!(
            *events.borrow(),
            [RightPaneEvent::ToggleReaction {
                post: "r1".into(),
                emoji: "👍".into()
            }]
        );
    }

    /// #163: offline, a reaction or an edit to a sent reply is refused
    /// before the thread changes, and older replies wait for the
    /// connection instead of a spinner that never ends.
    #[gpui_kit::test]
    fn offline_the_thread_refuses_server_actions_and_waits(cx: &mut gpui_kit::TestAppContext) {
        let (view, events, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_offline(true, cx);
                pane.set_thread(thread(0..3, true, false), cx);
            })
        });
        draw(&mut cx);
        cx.update(|window, cx| {
            view.update(cx, |pane, cx| {
                pane.toggle_reaction("r1".into(), "👍".into(), cx);
                pane.toggle_follow(cx);
                pane.ask_discard("r2".into(), window, cx);
                assert_eq!(pane.discarding, None);
            })
        });
        assert_eq!(
            *events.borrow(),
            [
                RightPaneEvent::Offline("add reaction"),
                RightPaneEvent::Offline("follow thread"),
                RightPaneEvent::Offline("delete"),
            ],
            "no page of older replies was asked for"
        );
        assert!(view.read_with(&cx, |pane, _| !pane.loading_older));

        // Back online, the older page is asked for.
        events.borrow_mut().clear();
        cx.update(|_, cx| view.update(cx, |pane, cx| pane.set_offline(false, cx)));
        draw(&mut cx);
        assert_eq!(
            *events.borrow(),
            [RightPaneEvent::LoadOlderReplies("root".into())]
        );
    }

    /// #122, with S1's measurement: a 500-reply thread opens on its newest
    /// 50, and the 450 older ones go in above without moving the reply the
    /// reader is looking at.
    #[gpui_kit::test]
    fn an_older_page_goes_in_without_moving_the_reader(cx: &mut gpui_kit::TestAppContext) {
        let (view, events, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(thread(450..500, true, false), cx)
            })
        });
        draw(&mut cx);
        // Opened at the newest reply, far from the oldest loaded one.
        assert!(events.borrow().is_empty(), "{:?}", events.borrow());

        let list = view.read_with(&cx, |pane, _| pane.list.clone());
        cx.update(|_, cx| list.update(cx, |list, cx| list.scroll_to_item(THREAD_HEAD + 20, cx)));
        draw(&mut cx);
        let before = list.read_with(&cx, |list, _| list.logical_scroll_top());
        assert_eq!(before.item_ix, THREAD_HEAD + 20);

        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(thread(0..500, false, false), cx)
            })
        });
        draw(&mut cx);
        let after = list.read_with(&cx, |list, _| list.logical_scroll_top());
        assert_eq!(after.item_ix, before.item_ix + 450);
        assert_eq!(after.offset_in_item, before.offset_in_item);
        let shown = view.read_with(&cx, |pane, _| match &pane.content {
            Some(RightPaneContent::Thread(thread)) => {
                thread.replies[after.item_ix - THREAD_HEAD].id.clone()
            }
            _ => SharedString::default(),
        });
        assert_eq!(shown.as_ref(), "r470", "the same reply is at the top");
        assert_eq!(list.read_with(&cx, |list, _| list.item_count()), 503);
    }

    /// Reaching the oldest loaded reply asks once for the page before it;
    /// a failed page offers Retry instead of asking again.
    /// #141: a notification's click opens the thread before sync has
    /// sent it; once it arrives the pane scrolls to the reply and tints it.
    #[gpui_kit::test]
    fn a_jump_waits_for_its_thread_and_tints_the_reply(cx: &mut gpui_kit::TestAppContext) {
        let (view, _, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_content(None, cx);
                pane.jump_to("root".into(), "r10".into(), cx);
            })
        });
        draw(&mut cx);
        assert_eq!(
            view.read_with(&cx, |pane, _| pane.permalink().cloned()),
            None
        );

        // Another thread does not take the jump.
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(
                    ThreadModel {
                        root: Post {
                            root_id: SharedString::default(),
                            ..post("other")
                        },
                        ..thread(0..50, false, false)
                    },
                    cx,
                )
            })
        });
        assert_eq!(
            view.read_with(&cx, |pane, _| pane.permalink().cloned()),
            None
        );

        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_content(None, cx);
                pane.jump_to("root".into(), "r10".into(), cx);
                pane.set_thread(thread(0..200, false, false), cx);
            })
        });
        draw(&mut cx);
        assert_eq!(
            view.read_with(&cx, |pane, _| pane.permalink().cloned()),
            Some("r10".into())
        );
        let list = view.read_with(&cx, |pane, _| pane.list.clone());
        let top = list.read_with(&cx, |list, _| list.logical_scroll_top());
        assert_eq!(top.item_ix, THREAD_HEAD + 10);
    }

    #[gpui_kit::test]
    fn the_oldest_reply_asks_for_the_page_before_it(cx: &mut gpui_kit::TestAppContext) {
        let (view, events, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(thread(498..500, true, false), cx)
            })
        });
        draw(&mut cx);
        draw(&mut cx);
        let asked = |events: &[RightPaneEvent]| {
            events
                .iter()
                .filter(|event| matches!(event, RightPaneEvent::LoadOlderReplies(root) if root == "root"))
                .count()
        };
        assert_eq!(asked(&events.borrow()), 1);
        assert!(view.read_with(&cx, |pane, _| pane.loading_older));
        assert!(cx.debug_bounds("right-pane.older").is_some());

        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(thread(498..500, true, true), cx)
            })
        });
        draw(&mut cx);
        assert_eq!(asked(&events.borrow()), 1, "a failed page waits for Retry");
        let retry = cx
            .debug_bounds("right-pane.older.retry")
            .expect("Retry shows");
        cx.simulate_click(retry.center(), Default::default());
        draw(&mut cx);
        assert_eq!(asked(&events.borrow()), 2);

        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                pane.set_thread(thread(0..500, false, false), cx)
            })
        });
        draw(&mut cx);
        assert_eq!(
            asked(&events.borrow()),
            2,
            "at the root: nothing more to ask"
        );
        assert!(cx.debug_bounds("right-pane.older").is_none());
    }

    /// #107: single keys act on the selected thread row as in the channel.
    #[gpui_kit::test]
    fn single_keys_act_on_the_selected_reply(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let thread = ThreadModel {
            channel_id: "c-town".into(),
            channel_name: "town".into(),
            direct: false,
            closed: None,
            root: post("root"),
            replies: vec![Post {
                mine: true,
                status: PostStatus::Sent,
                ..post("r1")
            }],
            following: true,
            reply_count: 1,
            older: false,
            failed_older: false,
            no_reactions: false,
        };
        let window = cx.add_window(|window, cx| RightPaneView::new("me", window, cx));
        let view = window.root(cx).unwrap();
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &RightPaneEvent, _| {
                if matches!(
                    event,
                    RightPaneEvent::SetPinned { .. }
                        | RightPaneEvent::SetSaved { .. }
                        | RightPaneEvent::MarkUnread(_)
                ) {
                    events.borrow_mut().push(event.clone());
                }
            })
            .detach();
        });
        let mut cx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        let key = |k: &'static str| gpui_kit::Keystroke::parse(k).unwrap();
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.set_content(Some(RightPaneContent::Thread(Box::new(thread))), cx);
                let reply = Some(THREAD_HEAD);
                assert!(view.selection_key(&key("p"), reply, window, cx));
                assert!(view.selection_key(&key("s"), reply, window, cx));
                assert!(view.selection_key(&key("u"), Some(0), window, cx));
                // Someone else's root is not the user's to edit; a modifier
                // leaves the key to the app.
                assert!(!view.selection_key(&key("e"), Some(0), window, cx));
                assert!(!view.selection_key(&key("ctrl-p"), reply, window, cx));
                assert!(view.selection_key(&key("e"), reply, window, cx));
                assert!(view.editing.is_some());
                assert_eq!(view.selection, None);
            })
        });
        let events = events.borrow();
        assert!(
            matches!(&events[0], RightPaneEvent::SetPinned { post, pinned: true } if post == "r1")
        );
        assert!(
            matches!(&events[1], RightPaneEvent::SetSaved { post, saved: true } if post == "r1")
        );
        assert!(matches!(&events[2], RightPaneEvent::MarkUnread(post) if post == "root"));
        assert_eq!(events.len(), 3);
    }

    /// #117, #118: the user's sent reply is edited in place, marked
    /// edited, and emptying it asks to delete it for everyone.
    #[gpui_kit::test]
    fn a_sent_reply_is_edited_or_deleted(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let mine = Post {
            mine: true,
            status: PostStatus::Sent,
            body: "Shipping today.".into(),
            ..post("r1")
        };
        let thread = ThreadModel {
            channel_id: "c-town".into(),
            channel_name: "town".into(),
            direct: false,
            closed: None,
            root: Post {
                mine: true,
                ..post("root")
            },
            replies: vec![mine],
            following: true,
            reply_count: 1,
            older: false,
            failed_older: false,
            no_reactions: false,
        };
        let window = cx.add_window(|window, cx| RightPaneView::new("me", window, cx));
        let view = window.root(cx).unwrap();
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &RightPaneEvent, _| {
                if matches!(
                    event,
                    RightPaneEvent::SaveEdit { .. }
                        | RightPaneEvent::Delete(_)
                        | RightPaneEvent::Discard(_)
                ) {
                    events.borrow_mut().push(event.clone());
                }
            })
            .detach();
        });
        let mut cx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.set_content(Some(RightPaneContent::Thread(Box::new(thread))), cx);
                // The root is the channel's to edit; the reply is the pane's.
                view.start_edit("root".into(), window, cx);
                assert!(view.editing.is_none());
                view.start_edit("r1".into(), window, cx);
                assert!(view.editing.is_some());
                view.save_edit("Shipping tomorrow.".into(), window, cx);
                let reply = view.reply_post(&"r1".into()).unwrap();
                assert_eq!(reply.body.as_ref(), "Shipping tomorrow.");
                assert!(reply.edited);

                view.start_edit("r1".into(), window, cx);
                view.save_edit("  ".into(), window, cx);
                assert!(view.editing.is_none());
                assert_eq!(view.discarding.as_deref(), Some("r1"));
                let id = view.discarding.take().unwrap();
                view.discard(id, cx);
                assert!(view.reply_post(&"r1".into()).is_none());
            })
        });
        let events = events.borrow();
        assert!(matches!(&events[0], RightPaneEvent::SaveEdit { post, .. } if post == "r1"));
        assert!(matches!(&events[1], RightPaneEvent::Delete(post) if post == "r1"));
        assert_eq!(events.len(), 2);
    }

    /// The edit box adds files to a sent reply: their uploads report to the
    /// pane by id, and the save sends them with the reply's own files.
    #[gpui_kit::test]
    fn an_edit_adds_files_to_a_reply(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let mine = Post {
            mine: true,
            status: PostStatus::Sent,
            body: "Slides attached.".into(),
            files: vec![crate::attachments::PostFile {
                id: "f1".into(),
                name: "slides.pdf".into(),
                size: 10,
                preview: None,
                width: 0,
                height: 0,
                missing: false,
            }],
            ..post("r1")
        };
        let thread = ThreadModel {
            channel_id: "c-town".into(),
            channel_name: "town".into(),
            direct: false,
            closed: None,
            root: post("root"),
            replies: vec![mine],
            following: true,
            reply_count: 1,
            older: false,
            failed_older: false,
            no_reactions: false,
        };
        let window = cx.add_window(|window, cx| RightPaneView::new("me", window, cx));
        let view = window.root(cx).unwrap();
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &RightPaneEvent, _| {
                if let RightPaneEvent::SaveEdit { .. } = event {
                    events.borrow_mut().push(event.clone());
                }
            })
            .detach();
        });
        let mut cx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.set_content(Some(RightPaneContent::Thread(Box::new(thread))), cx);
                view.start_edit("r1".into(), window, cx);
                view.add_edit_sources(
                    vec![UploadSource::Path(std::path::PathBuf::from(
                        "/tmp/notes.txt",
                    ))],
                    cx,
                );
                let id = "thread-upload-edit-1";
                assert!(id.starts_with(UPLOAD_PREFIX));
                view.set_upload_status(id, AttachmentStatus::Ready, window, cx);
                view.save_edit("Slides attached.".into(), window, cx);
                assert!(view.editing.is_none());
                assert_eq!(view.reply_post(&"r1".into()).unwrap().files.len(), 2);
            })
        });
        assert_eq!(
            *events.borrow(),
            [RightPaneEvent::SaveEdit {
                post: "r1".into(),
                text: "Slides attached.".into(),
                file_ids: Some(vec!["f1".to_owned()]),
                uploads: vec!["thread-upload-edit-1".into()],
            }]
        );
    }

    /// #195: a reply queued while offline is edited in place or discarded
    /// from the thread, as in the channel, and sync hears of both.
    #[gpui_kit::test]
    fn a_queued_reply_can_be_edited_or_discarded(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let waiting = |id: &str, body: &str| Post {
            mine: true,
            status: PostStatus::Pending,
            body: body.to_owned().into(),
            // Grouped under the reply before it, which is also the user's.
            continues: true,
            ..post(id)
        };
        let thread = ThreadModel {
            channel_id: "c-town".into(),
            channel_name: "town".into(),
            direct: false,
            closed: None,
            root: post("root"),
            replies: vec![
                waiting("me:1", "First."),
                waiting("me:2", "Pushing the fix now."),
            ],
            following: true,
            reply_count: 2,
            older: false,
            failed_older: false,
            no_reactions: false,
        };
        let window = cx.add_window(|window, cx| RightPaneView::new("me", window, cx));
        let view = window.root(cx).unwrap();
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &RightPaneEvent, _| {
                if matches!(
                    event,
                    RightPaneEvent::SaveEdit { .. } | RightPaneEvent::Discard(_)
                ) {
                    events.borrow_mut().push(event.clone());
                }
            })
            .detach();
        });
        let mut cx = gpui_kit::VisualTestContext::from_window(window.into(), cx);
        let body = |view: &RightPaneView, id: &str| {
            view.reply_post(&id.into())
                .map(|post| (post.body.to_string(), post.edited))
        };
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.set_content(Some(RightPaneContent::Thread(Box::new(thread))), cx);
                // Online, it is on its way: no menu items, no editor.
                view.set_away(false, cx);
                let reply = view.reply_post(&"me:2".into()).unwrap().clone();
                assert!(!queued(&reply, view.away));
                assert!(waiting_items("t", &reply, view.away, |_, _| {}, |_, _| {}).is_empty());
                view.start_edit("me:2".into(), window, cx);
                assert!(view.editing.is_none());

                // Offline, it waits: the menu offers Edit and Discard…,
                // and the row keeps its header for the clock.
                view.set_away(true, cx);
                assert!(queued(&reply, view.away));
                assert_eq!(
                    waiting_items("t", &reply, view.away, |_, _| {}, |_, _| {}).len(),
                    3
                );
                view.start_edit("me:2".into(), window, cx);
                assert!(view.editing.is_some());
                view.save_edit("Pushing the fix tonight.".into(), window, cx);
                assert!(view.editing.is_none());
                assert_eq!(
                    body(view, "me:2"),
                    Some(("Pushing the fix tonight.".to_owned(), false))
                );

                // Discard asks first, then the row goes and sync drops it.
                view.ask_discard("me:1".into(), window, cx);
                assert_eq!(view.discarding.as_deref(), Some("me:1"));
                let id = view.discarding.take().unwrap();
                view.discard(id, cx);
                assert_eq!(body(view, "me:1"), None);
            })
        });
        // The thread draws with the queued reply in it.
        cx.run_until_parked();
        assert_eq!(
            *events.borrow(),
            [
                RightPaneEvent::SaveEdit {
                    post: "me:2".into(),
                    text: "Pushing the fix tonight.".into(),
                    file_ids: None,
                    uploads: vec![],
                },
                RightPaneEvent::Discard("me:1".into()),
            ]
        );
    }

    /// #114: each thread keeps its own reply draft; switching threads saves
    /// the one left and restores the one opened, and replying clears it.
    #[gpui_kit::test]
    fn a_threads_reply_draft_survives_switching_threads(cx: &mut gpui_kit::TestAppContext) {
        use crate::composer_draft::SAVE_PAUSE;
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let posts = crate::preview::channel("general").unwrap().posts;
        let thread = |index: usize| {
            RightPaneContent::Thread(Box::new(
                crate::preview::thread("general", &posts[index].id).unwrap(),
            ))
        };
        let (first, second) = (thread(0), thread(1));
        let (pane, cx) = cx.add_window_view(|window, cx| RightPaneView::new("me", window, cx));
        let saves = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let saves = saves.clone();
            cx.subscribe(&pane, move |_, event: &RightPaneEvent, _| {
                if let RightPaneEvent::SaveDraft(save) = event {
                    saves
                        .borrow_mut()
                        .push((save.key.root_id.to_string(), save.text.to_string()));
                }
            })
            .detach();
        });
        let show = |content: &RightPaneContent, cx: &mut gpui_kit::VisualTestContext| {
            let content = content.clone();
            cx.update(|_, cx| pane.update(cx, |pane, cx| pane.set_content(Some(content), cx)));
            cx.run_until_parked();
        };
        let focus = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| {
                let composer = pane.read(cx).composer.clone();
                composer.update(cx, |composer, cx| composer.focus(window, cx));
            });
        };
        let text = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|_, cx| pane.read(cx).composer.read(cx).value(cx).to_string())
        };
        let root = |content: &RightPaneContent| match content {
            RightPaneContent::Thread(thread) => thread.root.id.to_string(),
            _ => unreachable!(),
        };

        show(&first, cx);
        focus(cx);
        cx.simulate_input("on it");
        cx.executor().advance_clock(SAVE_PAUSE);
        cx.run_until_parked();
        assert_eq!(
            saves.borrow_mut().drain(..).collect::<Vec<_>>(),
            [(root(&first), "on it".to_owned())]
        );

        show(&second, cx);
        assert_eq!(text(cx), "");
        show(&first, cx);
        assert_eq!(text(cx), "on it");
        assert!(saves.borrow().is_empty(), "restoring saves nothing");

        cx.update(|window, cx| {
            pane.update(cx, |pane, cx| {
                let text = pane.composer.read(cx).value(cx);
                pane.reply(text, window, cx);
            })
        });
        cx.run_until_parked();
        assert_eq!(text(cx), "");
        assert_eq!(
            saves.borrow_mut().drain(..).collect::<Vec<_>>(),
            [(root(&first), String::new())]
        );
    }

    /// #188: the reply composer asks about its link once typing pauses,
    /// and a reply whose preview was removed goes without one.
    #[gpui_kit::test]
    fn a_reply_drafts_link_is_previewed_once_and_can_be_removed(cx: &mut gpui_kit::TestAppContext) {
        use crate::draft_link::PAUSE;
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::settings::SettingsStore::init(None, cx);
        });
        let posts = crate::preview::channel("general").unwrap().posts;
        let thread = RightPaneContent::Thread(Box::new(
            crate::preview::thread("general", &posts[0].id).unwrap(),
        ));
        let (pane, cx) = cx.add_window_view(|window, cx| RightPaneView::new("me", window, cx));
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|window, cx| {
            let events = events.clone();
            cx.subscribe(&pane, move |_, event: &RightPaneEvent, _| match event {
                RightPaneEvent::PreviewLink(_) | RightPaneEvent::Reply { .. } => {
                    events.borrow_mut().push(event.clone());
                }
                _ => {}
            })
            .detach();
            pane.update(cx, |pane, cx| pane.set_content(Some(thread), cx));
            let composer = pane.read(cx).composer.clone();
            composer.update(cx, |composer, cx| composer.focus(window, cx));
        });
        cx.run_until_parked();
        let url = "https://github.com/karyalabs/matty";

        cx.simulate_input("see https://github.com/karyalabs/matty");
        cx.executor().advance_clock(PAUSE / 2);
        cx.run_until_parked();
        assert!(events.borrow().is_empty(), "nothing before the pause");
        cx.executor().advance_clock(PAUSE);
        cx.run_until_parked();
        cx.simulate_input(" too");
        cx.executor().advance_clock(PAUSE * 2);
        cx.run_until_parked();
        assert_eq!(
            events.borrow_mut().drain(..).collect::<Vec<_>>(),
            [RightPaneEvent::PreviewLink(url.into())],
            "one ask for the link"
        );

        let card = crate::embeds::LinkCard {
            url: url.into(),
            site_name: "GitHub".into(),
            title: "karyalabs/matty".into(),
            description: SharedString::default(),
            image: None,
        };
        let shown = cx.update(|_, cx| {
            pane.update(cx, |pane, cx| {
                pane.set_link_preview(url, Some(card), cx);
                pane.link
                    .preview("thread.link-preview", cx, |_, _, _| {})
                    .is_some()
            })
        });
        assert!(shown, "the card shows above the reply composer");

        cx.update(|window, cx| {
            pane.update(cx, |pane, cx| {
                pane.link.remove();
                let text = pane.composer.read(cx).value(cx);
                pane.reply(text, window, cx);
            })
        });
        cx.run_until_parked();
        assert!(matches!(
            events.borrow().as_slice(),
            [RightPaneEvent::Reply { unfurl: false, .. }]
        ));
    }

    /// A reply whose attachment has an Approve button and a region menu.
    fn interactive_reply() -> Post {
        let api: matty_api::models::Post = serde_json::from_value(serde_json::json!({
            "id": "r1",
            "props": {"attachments": [{
                "text": "Deploy?",
                "actions": [
                    {"id": "go", "type": "button", "name": "Approve", "cookie": "k1"},
                    {"id": "where", "type": "select", "name": "Region",
                     "options": [{"text": "EU", "value": "eu"}]}
                ]
            }]}
        }))
        .unwrap();
        Post {
            embeds: crate::embeds::from_post(&api),
            ..post("r1")
        }
    }

    /// #211: a thread reply draws its attachment's buttons, and a press
    /// asks the window to run the action, as in the channel; offline it is
    /// refused first.
    #[gpui_kit::test]
    fn a_button_in_the_thread_runs_its_action(cx: &mut gpui_kit::TestAppContext) {
        let (view, events, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                let mut thread = thread(0..0, false, false);
                thread.replies = vec![interactive_reply()];
                pane.set_thread(thread, cx);
            })
        });
        draw(&mut cx);
        draw(&mut cx);
        let press = |cx: &mut gpui_kit::VisualTestContext| {
            let bounds = cx
                .debug_bounds("post-action-go")
                .expect("the thread draws the button");
            cx.simulate_click(bounds.center(), Default::default());
        };
        press(&mut cx);
        assert_eq!(
            *events.borrow(),
            [RightPaneEvent::PostAction(
                crate::interactive::ActionChoice {
                    post_id: "r1".into(),
                    action_id: "go".into(),
                    selected: None,
                    cookie: "k1".into(),
                }
            )]
        );
        events.borrow_mut().clear();
        cx.update(|_, cx| view.update(cx, |pane, cx| pane.set_offline(true, cx)));
        draw(&mut cx);
        press(&mut cx);
        assert_eq!(*events.borrow(), [RightPaneEvent::Offline("run action")]);
    }

    /// #211: dismissing an ephemeral reply drops it here and tells the
    /// window.
    #[gpui_kit::test]
    fn an_ephemeral_reply_can_be_dismissed(cx: &mut gpui_kit::TestAppContext) {
        let (view, events, mut cx) = pane(cx);
        cx.update(|_, cx| {
            view.update(cx, |pane, cx| {
                let mut thread = thread(0..1, false, false);
                thread.replies.push(Post {
                    status: PostStatus::Ephemeral,
                    ..post("e1")
                });
                pane.set_thread(thread, cx);
                pane.dismiss("e1".into(), cx);
            })
        });
        draw(&mut cx);
        let replies = view.read_with(&cx, |pane, _| match pane.content() {
            Some(RightPaneContent::Thread(thread)) => thread.replies.len(),
            _ => 0,
        });
        assert_eq!(replies, 1);
        assert_eq!(
            *events.borrow(),
            [RightPaneEvent::DismissEphemeral("e1".into())]
        );
    }

    #[test]
    fn mentions_split_by_why_they_mention_the_user() {
        let with = |body: &str| {
            let mut post = post("p1");
            post.body = body.to_owned().into();
            post.own_mentions = crate::links::OwnMentions {
                username: "ada".into(),
                channel_wide: true,
                groups: vec!["developers".to_owned()].into(),
                ..Default::default()
            };
            MentionType::of(&post)
        };
        assert_eq!(with("@ada and @channel, look"), MentionType::Direct);
        assert_eq!(with("@channel the demo moved"), MentionType::Group);
        assert_eq!(with("thanks @developers"), MentionType::Group);
        assert_eq!(with("the deploy is done, `@ada`"), MentionType::Keyword);
    }

    #[test]
    fn mention_dates_start_at_local_midnight() {
        let now: jiff::Zoned = "2026-12-03T15:30:00+01:00[Europe/Berlin]".parse().unwrap();
        let midnight: jiff::Zoned = "2026-12-03T00:00:00+01:00[Europe/Berlin]".parse().unwrap();
        let week: jiff::Zoned = "2026-11-27T00:00:00+01:00[Europe/Berlin]".parse().unwrap();
        assert_eq!(MentionDate::Any.since(&now), None);
        assert_eq!(
            MentionDate::Today.since(&now),
            Some(midnight.timestamp().as_millisecond())
        );
        assert_eq!(
            MentionDate::LastWeek.since(&now),
            Some(week.timestamp().as_millisecond())
        );
    }
}
