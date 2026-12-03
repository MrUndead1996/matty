//! What the quick switcher lists and in what order (#90, #206): the shown
//! team's channels and people, the user's other teams' channels and the
//! teams themselves, and, after "Search all servers", the other saved
//! servers' channels.
//!
//! Ranked as Mattermost's switcher ranks: with no query, unread channels,
//! then the ones opened lately, then the rest by sidebar; with a query,
//! better matches first and, among equal matches, unread then recent, the
//! shown team's before other teams'.

use gpui_icons::LucideIcon;
use gpui_kit::SharedString;

use crate::sidebar::{ChannelKind, ChannelRow, SidebarModel};
use crate::t;
use crate::ui::command::CommandItem;

/// The value of a team's row; its id follows.
pub(super) const TEAM_PREFIX: &str = "~team:";
/// The value of another server's channel: the server's place in
/// [`Elsewhere::servers`], a colon, then the channel id.
pub(super) const SERVER_PREFIX: &str = "~server:";
/// The value of the "Search all servers" row.
pub(super) const ALL_SERVERS: &str = "~all-servers";
/// The value of the row saying no other server's channel matches.
pub(super) const NO_SERVER_MATCH: &str = "~no-server-match";

/// At most this many channels opened lately lead the list.
const RECENT: usize = 8;

/// One of the user's other teams on the shown server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TeamChannels {
    pub id: SharedString,
    pub name: SharedString,
    /// Its channels, in sidebar order; direct messages belong to every
    /// team and come with the shown one.
    pub rows: Vec<ChannelRow>,
}

/// Another saved server and the channels its cache holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerChannels {
    /// The server's key on the rail.
    pub key: SharedString,
    pub name: SharedString,
    /// Each channel with the name of its team, in team then sidebar order.
    pub channels: Vec<(SharedString, ChannelRow)>,
}

/// What the switcher lists beyond the shown team's sidebar, gathered by
/// the window as the switcher opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Elsewhere {
    /// The user's other teams on this server, in rail order.
    pub teams: Vec<TeamChannels>,
    /// Channels opened lately, the latest first.
    pub recent: Vec<SharedString>,
    /// The other saved servers, in rail order.
    pub servers: Vec<ServerChannels>,
}

/// A channel the switcher may list, with where it comes from.
struct Place {
    row: ChannelRow,
    value: SharedString,
    /// The sidebar category, or the team or server it is in.
    home: SharedString,
    /// The team's name for rows of other teams; with the server's for rows
    /// of other servers.
    note: Option<SharedString>,
    /// 0 for the shown team, then each other team, then other servers.
    team_order: usize,
    /// Whether its composer holds an unsent draft, so its row shows a
    /// pencil as the sidebar's does.
    drafted: bool,
    /// The name, the handle and the note, lowercase, for matching.
    keys: Keys,
}

struct Keys {
    name: String,
    handle: Option<String>,
    note: Option<String>,
}

impl Place {
    fn new(
        row: &ChannelRow,
        value: SharedString,
        home: SharedString,
        note: Option<SharedString>,
        team_order: usize,
    ) -> Self {
        let keys = Keys {
            name: row.name.to_lowercase(),
            handle: row.handle.as_ref().map(|handle| handle.to_lowercase()),
            note: note.as_ref().map(|note| note.to_lowercase()),
        };
        Self {
            row: row.clone(),
            value,
            home,
            note,
            team_order,
            drafted: false,
            keys,
        }
    }

    fn unread(&self) -> bool {
        self.row.mentions > 0 || (self.row.unread && !self.row.muted)
    }
}

/// Everything the switcher may list, gathered and lowercased once per
/// sidebar or other-team change, so a keystroke only matches and ranks
/// (#793).
pub(super) struct Places {
    places: Vec<Place>,
    /// The other teams' ids and names, for their own rows.
    teams: Vec<(SharedString, SharedString)>,
    /// Whether there are other servers to search.
    servers: bool,
    all_servers: bool,
}

impl Places {
    pub(super) fn new(model: &SidebarModel, elsewhere: &Elsewhere, all_servers: bool) -> Self {
        let mut places = Vec::new();
        for category in &model.categories {
            for row in &category.rows {
                let mut place = Place::new(row, row.id.clone(), category.name.clone(), None, 0);
                // The channel on screen is where the draft is being written.
                place.drafted =
                    model.drafted.contains(&row.id) && model.selected.as_ref() != Some(&row.id);
                places.push(place);
            }
        }
        for (index, team) in elsewhere.teams.iter().enumerate() {
            for row in team.rows.iter().filter(|row| is_channel(row)) {
                places.push(Place::new(
                    row,
                    row.id.clone(),
                    team.name.clone(),
                    Some(team.name.clone()),
                    index + 1,
                ));
            }
        }
        if all_servers {
            let after = elsewhere.teams.len() + 1;
            for (index, server) in elsewhere.servers.iter().enumerate() {
                for (team, row) in &server.channels {
                    places.push(Place::new(
                        row,
                        format!("{SERVER_PREFIX}{index}:{}", row.id).into(),
                        server.name.clone(),
                        Some(team.clone()),
                        after + index,
                    ));
                }
            }
        }
        Self {
            places,
            teams: elsewhere
                .teams
                .iter()
                .map(|team| (team.id.clone(), team.name.clone()))
                .collect(),
            servers: !elsewhere.servers.is_empty(),
            all_servers,
        }
    }

    /// The rows for `query`, ranked, with the mention count of each by
    /// value. A row from another team or server names it as its
    /// description. `recent` is the channels opened lately, the latest
    /// first; `selected` the one on screen.
    pub(super) fn items(
        &self,
        selected: Option<&SharedString>,
        recent: &[SharedString],
        query: &str,
    ) -> (Vec<CommandItem>, Vec<(SharedString, usize)>) {
        let typed = query.trim();
        let query = typed.to_lowercase();
        let all_servers = self.all_servers;
        let places = &self.places;
        let recent: Vec<&SharedString> = recent
            .iter()
            .filter(|id| selected != Some(*id))
            .take(RECENT)
            .collect();
        // Only this server's channels count as opened lately.
        let opened = |place: &Place| -> Option<usize> {
            if place.value.starts_with(SERVER_PREFIX) {
                return None;
            }
            recent.iter().position(|id| **id == place.row.id)
        };

        // Letters found scattered only fill in when nothing holds the
        // query as typed: Mattermost shows no such rows, and next to real
        // matches they are noise ("des" finding claude.liskov).
        let literal_match = !query.is_empty() && places.iter().any(|place| literal(&query, place));
        let mut ranked: Vec<(Rank, usize)> = Vec::new();
        for (index, place) in places.iter().enumerate() {
            let Some(matched) = match_rank(&query, place) else {
                continue;
            };
            if literal_match && !literal(&query, place) {
                continue;
            }
            let elsewhere_server = place.value.starts_with(SERVER_PREFIX);
            let opened = opened(place);
            // Rows of other servers keep to their own groups below this
            // server's, whatever they match.
            let first = if elsewhere_server {
                Bucket::Server
            } else if place.unread() {
                Bucket::Unread
            } else if opened.is_some() {
                Bucket::Recent
            } else {
                Bucket::Rest
            };
            ranked.push((
                Rank {
                    server: elsewhere_server,
                    matched: if query.is_empty() { 0 } else { matched },
                    first,
                    team_order: place.team_order,
                    opened: opened.unwrap_or(usize::MAX),
                    index,
                },
                index,
            ));
        }
        ranked.sort_by_key(|(rank, _)| rank.key(query.is_empty()));

        let mut items = Vec::new();
        let mut trailing = Vec::new();
        for (rank, index) in ranked {
            let place = &places[index];
            let group: SharedString = match rank.first {
                Bucket::Server => place.home.clone(),
                _ if !query.is_empty() => t!("switcher-group-matches"),
                Bucket::Unread => t!("switcher-group-unread"),
                Bucket::Recent => t!("switcher-group-recent"),
                Bucket::Rest => place.home.clone(),
            };
            items.push(item(place, group));
            if place.row.mentions > 0 {
                trailing.push((place.value.clone(), place.row.mentions));
            }
        }
        if all_servers && self.servers && !items.iter().any(is_server) {
            items.push(
                CommandItem::new(NO_SERVER_MATCH, t!("switcher-no-server-match"))
                    .group(t!("switcher-group-servers"))
                    .icon(LucideIcon::Server)
                    .disabled(true),
            );
        }
        for (id, name) in &self.teams {
            let item = CommandItem::new(format!("{TEAM_PREFIX}{id}"), name.clone())
                .group(t!("switcher-group-teams"))
                .icon(LucideIcon::Building2)
                .keywords([t!("switcher-keyword-team")]);
            let found = query.is_empty()
                || std::iter::once(&item.label)
                    .chain(item.keywords.iter())
                    .filter_map(|text| matches(&query, &text.to_lowercase()))
                    .min()
                    .is_some();
            if found {
                items.push(item);
            }
        }
        if !all_servers && !query.is_empty() && self.servers {
            items.push(
                CommandItem::new(
                    ALL_SERVERS,
                    t!("switcher-search-servers", query = typed.to_string()),
                )
                .group(t!("switcher-group-servers"))
                .icon(LucideIcon::Server),
            );
        }
        (items, trailing)
    }
}

/// The rows for `query`, gathering the places first: [`Places`] for one
/// query only.
#[cfg(test)]
pub(super) fn items(
    model: &SidebarModel,
    elsewhere: &Elsewhere,
    query: &str,
    all_servers: bool,
) -> (Vec<CommandItem>, Vec<(SharedString, usize)>) {
    Places::new(model, elsewhere, all_servers).items(
        model.selected.as_ref(),
        &elsewhere.recent,
        query,
    )
}

fn is_server(item: &CommandItem) -> bool {
    item.value.starts_with(SERVER_PREFIX)
}

/// Channels, not conversations: these are what other teams and servers
/// add, as direct messages already come with the shown team.
pub(super) fn is_channel(row: &ChannelRow) -> bool {
    matches!(row.kind, ChannelKind::Public | ChannelKind::Private)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Bucket {
    Unread,
    Recent,
    Rest,
    Server,
}

struct Rank {
    server: bool,
    matched: u8,
    first: Bucket,
    team_order: usize,
    opened: usize,
    index: usize,
}

impl Rank {
    fn key(&self, empty: bool) -> (bool, u8, Bucket, usize, usize, usize) {
        if empty {
            // Unread, then lately opened in the order opened, then the
            // sidebar's order team by team.
            let opened = if self.first == Bucket::Recent {
                self.opened
            } else {
                0
            };
            let team = if self.first == Bucket::Recent {
                0
            } else {
                self.team_order
            };
            (self.server, 0, self.first, opened, team, self.index)
        } else {
            (
                self.server,
                self.matched,
                self.first,
                self.team_order,
                self.opened,
                self.index,
            )
        }
    }
}

fn match_rank(query: &str, place: &Place) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let keys = &place.keys;
    // A team's name finds its rows only by a word or a run of letters, as
    // its letters scattered would find most rows,
    let team = keys
        .note
        .as_deref()
        .and_then(|note| matches(query, note))
        .filter(|rank| *rank < 3)
        // and ranks below a row whose own name matches as well.
        .map(|rank| rank.max(1) + 1);
    // A group message's name lists everyone in it, so a person's name
    // finds their direct message before the groups they are in.
    let group = u8::from(matches!(place.row.kind, ChannelKind::Group { .. }));
    std::iter::once(keys.name.as_str())
        .chain(keys.handle.as_deref())
        .filter_map(|text| matches(query, text))
        .map(|rank| if rank == 0 { rank } else { rank + group })
        .chain(team)
        .min()
}

/// Whether `query` is in the row's name, handle or team as typed, not
/// only as letters in order.
fn literal(query: &str, place: &Place) -> bool {
    let keys = &place.keys;
    std::iter::once(keys.name.as_str())
        .chain(keys.handle.as_deref())
        .chain(keys.note.as_deref())
        .any(|text| matches(query, text).is_some_and(|rank| rank < 3))
}

/// How well `query` finds `text`, both lowercase: 0 when it is the whole
/// text, so a typed username opens that person's direct message before a
/// group message that starts with it; 1 when the text or a word in it
/// starts with it, 2 when it holds it, 3 when it holds its letters in
/// order, as the palette's own filter allows; `None` when it does not.
fn matches(query: &str, text: &str) -> Option<u8> {
    let word_start = text
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(query));
    if text == query {
        Some(0)
    } else if text.starts_with(query) || word_start {
        Some(1)
    } else if text.contains(query) {
        Some(2)
    } else {
        let mut chars = text.chars();
        query
            .chars()
            .all(|wanted| chars.any(|c| c == wanted))
            .then_some(3)
    }
}

fn item(place: &Place, group: SharedString) -> CommandItem {
    let row = &place.row;
    let icon = match row.kind {
        // An unsent draft takes the icon's place, as in the official
        // switcher ("Has draft").
        _ if place.drafted => LucideIcon::Pencil,
        ChannelKind::Public => LucideIcon::Hash,
        ChannelKind::Private => LucideIcon::Lock,
        ChannelKind::Direct { .. } => LucideIcon::User,
        ChannelKind::Group { .. } => LucideIcon::Users,
    };
    let mut item = CommandItem::new(place.value.clone(), row.name.clone())
        .group(group)
        .icon(icon);
    // The team (and server) of a row from elsewhere: shown muted, and read
    // as the row's description, so two "general"s sound different
    // (gpuicn#133).
    if let Some(note) = &place.note {
        item = item.description(note.clone());
    } else if let ChannelKind::Direct { .. } = row.kind {
        // As the official switcher does, a person shown by full name or
        // nickname also shows their username, and a deactivated person
        // says so.
        let handle = row
            .handle
            .as_ref()
            .filter(|handle| **handle != row.name)
            .map(|handle| format!("@{handle}"));
        let deactivated = row
            .deactivated
            .then(|| t!("switcher-deactivated").to_string());
        let description: Vec<String> = handle.into_iter().chain(deactivated).collect();
        if !description.is_empty() {
            item = item.description(SharedString::from(description.join(" · "))); // i18n-ignore
        }
    }
    // `keywords` replaces, so the words go in one call: "unread"; for a
    // direct message, the person's username, which finds the row whatever
    // the name format shows (#156); and the team a row of another is in.
    let keywords: Vec<SharedString> = row
        .unread
        .then(|| t!("switcher-keyword-unread"))
        .into_iter()
        .chain(row.handle.clone())
        .chain(place.note.clone())
        .collect();
    if !keywords.is_empty() {
        item = item.keywords(keywords);
    }
    item
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::{Category, Presence};

    fn public(id: &str) -> ChannelRow {
        ChannelRow::new(id, id, ChannelKind::Public)
    }

    fn shown() -> SidebarModel {
        SidebarModel {
            selected: Some("general".into()),
            categories: vec![
                Category::new(
                    "channels",
                    "Channels",
                    vec![
                        public("general"),
                        public("random"),
                        public("town-square").unread(),
                        public("quiet").unread().muted(),
                    ],
                ),
                Category::new(
                    "direct",
                    "Direct messages",
                    vec![
                        ChannelRow::new(
                            "dm",
                            "Ada Lovelace",
                            ChannelKind::Direct {
                                presence: Presence::Online,
                            },
                        )
                        .handle("ada"),
                    ],
                ),
            ],
            ..SidebarModel::default()
        }
    }

    fn elsewhere() -> Elsewhere {
        Elsewhere {
            teams: vec![TeamChannels {
                id: "t2".into(),
                name: "Design Guild".into(),
                rows: vec![
                    public("critique").unread().mentions(2),
                    public("general-design"),
                    public("motion"),
                    // A direct message is the shown team's already.
                    ChannelRow::new(
                        "dm",
                        "Ada Lovelace",
                        ChannelKind::Direct {
                            presence: Presence::Online,
                        },
                    ),
                ],
            }],
            recent: vec!["motion".into(), "general".into(), "random".into()],
            servers: vec![ServerChannels {
                key: "acme".into(),
                name: "Acme Corp".into(),
                channels: vec![
                    ("Engineering".into(), public("deploys")),
                    ("Engineering".into(), public("general-acme")),
                ],
            }],
        }
    }

    fn rows(items: &[CommandItem]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|item| {
                (
                    item.group.clone().unwrap_or_default().to_string(),
                    item.value.to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn with_no_query_unread_then_recent_then_each_team_and_the_teams() {
        let (items, trailing) = super::items(&shown(), &elsewhere(), "", false);
        let expected: Vec<(String, String)> = [
            ("Unread", "town-square"),
            ("Unread", "critique"),
            // The open channel is not "recent"; Design Guild's motion is.
            ("Recent", "motion"),
            ("Recent", "random"),
            ("Channels", "general"),
            ("Channels", "quiet"),
            ("Direct messages", "dm"),
            ("Design Guild", "general-design"),
            ("Teams", "~team:t2"),
        ]
        .into_iter()
        .map(|(group, value)| (group.into(), value.into()))
        .collect();
        assert_eq!(rows(&items), expected);
        // Counts come along; other teams' rows name their team.
        assert_eq!(trailing, vec![("critique".into(), 2)]);
        let described: Vec<(&str, Option<&str>)> = items
            .iter()
            .filter(|item| item.description.is_some())
            .map(|item| (item.value.as_ref(), item.description.as_deref()))
            .collect();
        assert_eq!(
            described,
            [
                ("critique", Some("Design Guild")),
                ("motion", Some("Design Guild")),
                // A person shown by name also shows their username.
                ("dm", Some("@ada")),
                ("general-design", Some("Design Guild")),
            ]
        );
    }

    #[test]
    fn a_query_ranks_better_matches_then_the_shown_team_first() {
        let (items, _) = super::items(&shown(), &elsewhere(), "gen", false);
        assert_eq!(
            rows(&items),
            vec![
                ("Channels and people".into(), "general".into()),
                ("Channels and people".into(), "general-design".into()),
                ("Other servers".into(), "~all-servers".into()),
            ]
        );
        assert_eq!(
            items.last().unwrap().label.as_ref(),
            "Search all servers for \u{201c}gen\u{201d}"
        );
        // A team's name finds the team and its channels.
        let (items, _) = super::items(&shown(), &elsewhere(), "design guild", false);
        let values: Vec<_> = items.iter().map(|item| item.value.to_string()).collect();
        assert_eq!(
            values,
            [
                "critique",
                "motion",
                "general-design",
                "~team:t2",
                "~all-servers"
            ]
        );
        // The username finds the direct message.
        let (items, _) = super::items(&shown(), &elsewhere(), "ada", false);
        assert_eq!(items[0].value.as_ref(), "dm");
        // A whole name beats a longer one that starts with it, such as a
        // group message's list of usernames.
        assert!(matches("ada", "ada") < matches("ada", "ada, alan, barbara"));
        let place = |row: &ChannelRow| Place::new(row, row.id.clone(), "".into(), None, 0);
        let direct = ChannelRow::new(
            "dm",
            "ada.lovelace",
            ChannelKind::Direct {
                presence: Presence::Online,
            },
        );
        let group = ChannelRow::new(
            "gm",
            "ada.lovelace, alan.allen",
            ChannelKind::Group { members: 2 },
        );
        assert!(match_rank("ada", &place(&direct)) < match_rank("ada", &place(&group)));
        // Letters in order find a row only when nothing holds them as
        // typed: "gnrl" finds general, while "al", which general holds,
        // leaves out Ada Lovelace's scattered a…l.
        let found = |query| {
            let (items, _) = super::items(&shown(), &elsewhere(), query, false);
            items
                .iter()
                .map(|item| item.value.to_string())
                .collect::<Vec<_>>()
        };
        assert!(found("gnrl").contains(&"general".to_string()));
        assert!(found("al").contains(&"general".to_string()));
        assert!(!found("al").contains(&"dm".to_string()));
    }

    #[test]
    fn searching_all_servers_adds_their_matching_channels() {
        let (items, _) = super::items(&shown(), &elsewhere(), "gen", true);
        assert_eq!(
            rows(&items),
            vec![
                ("Channels and people".into(), "general".into()),
                ("Channels and people".into(), "general-design".into()),
                ("Acme Corp".into(), "~server:0:general-acme".into()),
            ]
        );
        assert!(
            items
                .iter()
                .any(|item| item.value.as_ref() == "~server:0:general-acme"
                    && item.description.as_deref() == Some("Engineering"))
        );
        // Nothing matching says so.
        let (items, _) = super::items(&shown(), &elsewhere(), "random", true);
        assert_eq!(
            rows(&items),
            vec![
                ("Channels and people".into(), "random".into()),
                ("Other servers".into(), NO_SERVER_MATCH.into()),
            ]
        );
        assert!(items[1].disabled);
    }

    #[test]
    fn with_no_other_teams_or_servers_the_list_is_the_sidebar() {
        let (items, trailing) = super::items(&shown(), &Elsewhere::default(), "", false);
        let values: Vec<_> = items.iter().map(|item| item.value.to_string()).collect();
        assert_eq!(values, ["town-square", "general", "random", "quiet", "dm"]);
        assert!(trailing.is_empty());
    }

    #[test]
    fn a_drafted_channel_shows_a_pencil_unless_it_is_on_screen() {
        let mut model = shown();
        model.drafted = ["random", "general", "dm"]
            .into_iter()
            .map(SharedString::from)
            .collect();
        let (items, _) = super::items(&model, &Elsewhere::default(), "", false);
        let icon = |value: &str| {
            items
                .iter()
                .find(|item| item.value.as_ref() == value)
                .and_then(|item| item.icon)
        };
        assert_eq!(icon("random"), Some(LucideIcon::Pencil));
        assert_eq!(icon("dm"), Some(LucideIcon::Pencil));
        assert_eq!(icon("general"), Some(LucideIcon::Hash));
        assert_eq!(icon("town-square"), Some(LucideIcon::Hash));
    }
}
