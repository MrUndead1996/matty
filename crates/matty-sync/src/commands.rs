//! Server calls the views' commands make. Each runs on its own task and
//! answers with a [`Loaded`] that the engine writes like any other result.

use matty_api::models::{Draft, Reaction};
use std::collections::HashMap;

use matty_api::{ApiError, ChannelPatch, Client, NewChannel, PostPatch, SearchQuery};
use tokio::sync::mpsc::UnboundedSender;

use crate::load::Loaded;

/// Page size for the browse and people lists.
const PAGE: u32 = 200;
/// Browse lists at most this many pages of channels, people this many of
/// users; search covers the rest.
const BROWSE_PAGES: u32 = 5;
const PEOPLE_PAGES: u32 = 5;
/// How many of a channel's files Channel files lists, newest first.
const CHANNEL_FILES: u32 = 100;
/// Saved posts and recent mentions show this many, newest first.
const LISTING_PAGE: u32 = 60;
/// The unread digest's channels at most, and each one's first unread
/// posts at most (#223).
pub(crate) const DIGEST_CHANNELS: usize = 30;
pub(crate) const DIGEST_POSTS: u32 = 5;

/// A password change; its `Debug` leaves the passwords out.
pub(crate) struct PasswordChange {
    pub current: String,
    pub new: String,
}

impl std::fmt::Debug for PasswordChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PasswordChange")
    }
}

/// A server write a command asked for.
#[derive(Debug)]
pub(crate) enum Write {
    Edit {
        post_id: String,
        message: String,
        file_ids: Option<Vec<String>>,
    },
    Delete {
        post_id: String,
    },
    RemoveLinkPreview {
        post_id: String,
    },
    View {
        channel_id: String,
        prev_channel_id: String,
    },
    Unread {
        post_id: String,
        collapsed_threads: bool,
    },
    /// Marks a channel unread from its newest message, which the server
    /// names.
    UnreadChannel {
        channel_id: String,
        collapsed_threads: bool,
    },
    /// Adds or removes the user's reaction; the store already shows the
    /// change, so a failure undoes it.
    React {
        reaction: Reaction,
        add: bool,
    },
    SaveDraft(Box<Draft>),
    DeleteDraft {
        channel_id: String,
        root_id: String,
    },
    Status {
        status: String,
        dnd_end_time: Option<i64>,
    },
    NotifyProps(std::collections::HashMap<String, String>),
    /// A custom status, or `None` to clear it.
    CustomStatus(Option<matty_api::models::CustomStatus>),
    Profile(matty_api::ProfilePatch),
    UserProp {
        key: String,
        value: String,
    },
    /// A new profile picture, or `None` to remove it.
    Picture(Option<(Vec<u8>, String)>),
    /// A new custom emoji: its name, image bytes and file name (#209).
    AddEmoji {
        name: String,
        image: (Vec<u8>, String),
    },
    /// Removes a custom emoji.
    DeleteEmoji {
        emoji_id: String,
    },
    /// A direct message with one user, or a group message with several.
    OpenDirect {
        user_ids: Vec<String>,
    },
    BrowseTeams,
    JoinTeam {
        team_id: String,
    },
    JoinTeamByInvite {
        invite_id: String,
    },
    CreateTeam {
        display_name: String,
        name: String,
    },
    LeaveTeam {
        team_id: String,
    },
    Join {
        channel_id: String,
    },
    Leave {
        channel_id: String,
    },
    Archive {
        channel_id: String,
    },
    Unarchive {
        channel_id: String,
    },
    RemoveMember {
        channel_id: String,
        user_id: String,
    },
    Privacy {
        channel_id: String,
        private: bool,
    },
    ConvertGroup {
        channel_id: String,
        team_id: String,
        name: String,
        display_name: String,
    },
    ChannelAdmin {
        channel_id: String,
        user_id: String,
        admin: bool,
    },
    /// Reads, not writes, but likewise asked for by a view and answered
    /// once.
    Browse {
        team_id: String,
    },
    People {
        team_id: String,
        /// Everyone on the server, not just the team: the server lets
        /// anyone message anyone (`RestrictDirectMessage` = `any`).
        everyone: bool,
    },
    ChannelMembers {
        channel_id: String,
    },
    ChannelFiles {
        team_id: String,
        channel_id: String,
    },
    NonMembers {
        team_id: String,
        channel_id: String,
        group_constrained: bool,
    },
    CommonTeams {
        channel_id: String,
    },
    ProfileAttributes {
        user_id: String,
    },
    ContentFlagging {
        team_id: String,
    },
    RevealPost {
        post_id: String,
    },
    BurnPost {
        post_id: String,
    },
    ForgetPost {
        post_id: String,
    },
    FlagPost {
        post_id: String,
        reason: String,
        comment: String,
    },
    Roles {
        names: Vec<String>,
    },
    TeamRoles,
    Search {
        team_id: String,
        query: Box<SearchQuery>,
        /// Every team the user is on, not just `team_id`.
        all_teams: bool,
        /// The channels the cache has: results from any other (an
        /// archived one, say) fetch theirs to be named.
        cached: std::sync::Arc<std::collections::HashSet<String>>,
    },
    Listing(crate::Listing),
    Reminder {
        post_id: String,
        target_time: i64,
    },
    TestNotification,
    /// A slash command's suggestions (#210).
    SuggestCommands {
        team_id: String,
        channel_id: String,
        root_id: String,
        user_input: String,
    },
    /// Runs a slash command (#210).
    ExecuteCommand(matty_api::models::ExecuteCommand),
    /// An interactive dialog's values or cancellation (#211); the user id
    /// is filled in as it goes.
    SubmitDialog(Box<matty_api::models::SubmitDialogRequest>),
    /// An interactive message's button press or menu choice (#211).
    PostAction {
        post_id: String,
        action_id: String,
        selected_option: Option<String>,
        cookie: String,
    },
    Pin {
        post_id: String,
        pinned: bool,
    },
    DeletePreferences(Vec<matty_api::models::Preference>),
    Create(Box<NewChannel>),
    Patch {
        channel_id: String,
        patch: ChannelPatch,
    },
    Notify {
        channel_id: String,
        props: HashMap<String, String>,
    },
    AddMembers {
        channel_id: String,
        user_ids: Vec<String>,
    },
    TeamNonMembers {
        team_id: String,
        group_constrained: bool,
    },
    TeamSettings {
        team_id: String,
    },
    TeamAdmins {
        team_id: String,
    },
    TeamPeople {
        team_id: String,
    },
    TeamAdmin {
        team_id: String,
        user_id: String,
        admin: bool,
    },
    RemoveFromTeam {
        team_id: String,
        user_id: String,
    },
    PatchTeam {
        team_id: String,
        patch: matty_api::TeamPatch,
    },
    RegenerateInvite {
        team_id: String,
    },
    MoveThread {
        post_id: String,
        channel_id: String,
    },
    TeamIcon {
        team_id: String,
        icon: Option<(Vec<u8>, String)>,
    },
    Sessions,
    CheckTerms {
        re_acceptance_days: u64,
    },
    AnswerTerms {
        terms_id: String,
        accepted: bool,
    },
    RevokeSession {
        session_id: String,
    },
    AuthorizedApps,
    DeauthorizeApp {
        client_id: String,
    },
    Password(PasswordChange),
    Deactivate,
    MfaSecret,
    Mfa {
        activate: bool,
        code: String,
    },
    AccessTokens,
    GroupMembers {
        group_id: String,
    },
    ChangeGroup(crate::GroupChange),
    Integrations {
        team_id: String,
    },
    FileLink {
        file_id: String,
    },
    ChangeIntegration(crate::IntegrationChange),
    CreateAccessToken {
        description: String,
    },
    SetAccessTokenActive {
        token_id: String,
        active: bool,
    },
    RevokeAccessToken {
        token_id: String,
    },
    AddTeamMembers {
        team_id: String,
        user_ids: Vec<String>,
    },
    InviteByEmail {
        team_id: String,
        emails: Vec<String>,
        guest_channels: Vec<String>,
        message: String,
    },
    /// Saves preferences already applied to the store.
    Preferences(Vec<matty_api::models::Preference>),
    /// Marks a thread read; the store already shows it read.
    ReadThread {
        team_id: String,
        thread_id: String,
        at: i64,
    },
    /// Marks every followed thread in a team read.
    ReadAllThreads {
        team_id: String,
    },
    /// A new custom sidebar category (#208).
    CreateCategory {
        team_id: String,
        category: Box<matty_api::models::SidebarCategory>,
    },
    /// Saves a renamed category, or one a channel moved into.
    UpdateCategory {
        team_id: String,
        category: Box<matty_api::models::SidebarCategory>,
    },
    /// A team's categories in a new order.
    CategoryOrder {
        team_id: String,
        order: Vec<String>,
    },
    DeleteCategory {
        team_id: String,
        category_id: String,
    },
    /// Follows or unfollows a thread; the store already shows it.
    Follow {
        team_id: String,
        thread_id: String,
        follow: bool,
    },
    /// Finds what a link names, which the cache did not know.
    Resolve(crate::LinkQuery),
    /// Acknowledges a post, or takes it back (#220); the store already
    /// shows it, so a failure undoes it.
    Acknowledge {
        post_id: String,
        acknowledged: bool,
    },
    /// Creates a scheduled message, or changes one that has an id.
    Schedule(Box<matty_api::models::ScheduledPost>),
    /// Deletes a scheduled message: cancelled, or sent now.
    DeleteScheduled {
        id: String,
    },
    /// Finds who matches a typed `@name`.
    Suggest {
        term: String,
        team_id: Option<String>,
        channel_id: Option<String>,
    },
}

impl Write {
    /// What the user asked, for [`CommandError::Server`](crate::CommandError::Server).
    pub(crate) fn action(&self) -> &'static str {
        match self {
            Self::Edit { .. } => "edit",
            Self::Delete { .. } => "delete",
            Self::RemoveLinkPreview { .. } => "remove link preview",
            Self::View { .. } => "view",
            Self::Unread { .. } | Self::UnreadChannel { .. } => "mark unread",
            Self::React { add: true, .. } => "add reaction",
            Self::React { add: false, .. } => "remove reaction",
            Self::SaveDraft(_) => "save draft",
            Self::DeleteDraft { .. } => "delete draft",
            Self::Status { .. } => "set status",
            Self::NotifyProps(_) => "save notification preferences",
            Self::CustomStatus(Some(_)) => "set your status",
            Self::CustomStatus(None) => "clear your status",
            Self::Profile(_) => "save your profile",
            Self::UserProp { .. } => "save a setting",
            Self::Picture(Some(_)) => "change your picture",
            Self::Picture(None) => "remove your picture",
            Self::AddEmoji { .. } => "add emoji",
            Self::DeleteEmoji { .. } => "delete emoji",
            Self::OpenDirect { .. } => "open direct message",
            Self::BrowseTeams => "browse teams",
            Self::JoinTeam { .. } | Self::JoinTeamByInvite { .. } => "join team",
            Self::CreateTeam { .. } => "create team",
            Self::LeaveTeam { .. } => "leave team",
            Self::Join { .. } => "join channel",
            Self::Leave { .. } => "leave channel",
            Self::Archive { .. } => "archive channel",
            Self::Unarchive { .. } => "unarchive channel",
            Self::RemoveMember { .. } => "remove member",
            Self::Privacy { .. } => "change channel privacy",
            Self::ConvertGroup { .. } => "convert the group message",
            Self::Browse { .. } => "browse channels",
            Self::People { .. } => "find people",
            Self::ChannelMembers { .. } => "load channel members",
            Self::ChannelFiles { .. } => "load channel files",
            Self::NonMembers { .. } => "find people to add",
            Self::CommonTeams { .. } => "find teams for the group message",
            Self::ProfileAttributes { .. } => "load profile attributes",
            Self::ContentFlagging { .. } => "check message reporting",
            Self::RevealPost { .. } => "reveal the message",
            Self::BurnPost { .. } => "delete the message",
            Self::ForgetPost { .. } => "remove the burned message",
            Self::FlagPost { .. } => "report the message",
            Self::Roles { .. } => "load roles",
            Self::TeamRoles => "load team roles",
            Self::ChannelAdmin { admin: true, .. } => "make channel admin",
            Self::ChannelAdmin { admin: false, .. } => "remove channel admin",
            Self::Search { .. } => "search",
            Self::Listing(crate::Listing::Saved) => "load saved messages",
            Self::Listing(crate::Listing::EditHistory { .. }) => "load edit history",
            Self::Listing(crate::Listing::Pinned { .. }) => "load pinned messages",
            Self::Listing(crate::Listing::Mentions { .. }) => "load recent mentions",
            Self::Listing(crate::Listing::Unreads { .. }) => "load unread messages",
            Self::Pin { pinned: true, .. } => "pin message",
            Self::Pin { pinned: false, .. } => "unpin message",
            Self::DeletePreferences(_) => "delete preferences",
            Self::Reminder { .. } => "set reminder",
            Self::TestNotification => "send a test notification",
            Self::PostAction { .. } => "run action",
            Self::SubmitDialog(_) => "submit dialog",
            Self::SuggestCommands { .. } => "suggest commands",
            Self::ExecuteCommand(_) => "run command",
            Self::Create(_) => "create channel",
            Self::Patch { .. } => "change channel",
            Self::Notify { .. } => "change notifications",
            Self::AddMembers { .. } => "add members",
            Self::TeamNonMembers { .. } => "find people to invite",
            Self::TeamSettings { .. } => "load team settings",
            Self::TeamAdmins { .. } => "load team admins",
            Self::TeamPeople { .. } => "load team members",
            Self::TeamAdmin { admin: true, .. } => "make team admin",
            Self::TeamAdmin { admin: false, .. } => "remove team admin",
            Self::RemoveFromTeam { .. } => "remove from team",
            Self::PatchTeam { .. } => "change team settings",
            Self::RegenerateInvite { .. } => "regenerate the invite link",
            Self::MoveThread { .. } => "move the thread",
            Self::TeamIcon { icon: Some(_), .. } => "change the team icon",
            Self::TeamIcon { icon: None, .. } => "remove the team icon",
            Self::Sessions => "list your sessions",
            Self::CheckTerms { .. } => "load the terms of service",
            Self::AnswerTerms { .. } => "answer the terms of service",
            Self::RevokeSession { .. } => "sign out a session",
            Self::AuthorizedApps => "list your authorized apps",
            Self::DeauthorizeApp { .. } => "deauthorize an app",
            Self::Password(_) => "change your password",
            Self::Deactivate => "deactivate your account",
            Self::MfaSecret => "set up multi-factor authentication",
            Self::Mfa { activate: true, .. } => "turn on multi-factor authentication",
            Self::Mfa {
                activate: false, ..
            } => "turn off multi-factor authentication",
            Self::AccessTokens => "list your access tokens",
            Self::GroupMembers { .. } => "list a group's members",
            Self::ChangeGroup(crate::GroupChange::Create { .. }) => "create a group",
            Self::ChangeGroup(_) => "change a group",
            Self::Integrations { .. } => "list integrations",
            Self::FileLink { .. } => "get a public link",
            Self::ChangeIntegration(crate::IntegrationChange::CreateWebhook { .. }) => {
                "create a webhook"
            }
            Self::ChangeIntegration(crate::IntegrationChange::DeleteWebhook { .. }) => {
                "delete a webhook"
            }
            Self::ChangeIntegration(crate::IntegrationChange::CreateCommand(_)) => {
                "create a slash command"
            }
            Self::ChangeIntegration(crate::IntegrationChange::DeleteCommand { .. }) => {
                "delete a slash command"
            }
            Self::ChangeIntegration(crate::IntegrationChange::UpdateWebhook(_)) => {
                "change a webhook"
            }
            Self::ChangeIntegration(crate::IntegrationChange::UpdateCommand(_)) => {
                "change a slash command"
            }
            Self::ChangeIntegration(crate::IntegrationChange::CreateOutgoing(_)) => {
                "create an outgoing webhook"
            }
            Self::ChangeIntegration(crate::IntegrationChange::UpdateOutgoing(_)) => {
                "change an outgoing webhook"
            }
            Self::ChangeIntegration(crate::IntegrationChange::DeleteOutgoing { .. }) => {
                "delete an outgoing webhook"
            }
            Self::ChangeIntegration(crate::IntegrationChange::CreateBot { .. }) => "create a bot",
            Self::ChangeIntegration(
                crate::IntegrationChange::UpdateBot { .. }
                | crate::IntegrationChange::SetBotActive { .. },
            ) => "change a bot",
            Self::ChangeIntegration(crate::IntegrationChange::BotToken { .. }) => {
                "create a bot token"
            }
            Self::ChangeIntegration(crate::IntegrationChange::CreateApp { .. }) => {
                "create an OAuth app"
            }
            Self::ChangeIntegration(crate::IntegrationChange::UpdateApp { .. }) => {
                "change an OAuth app"
            }
            Self::ChangeIntegration(crate::IntegrationChange::DeleteApp { .. }) => {
                "delete an OAuth app"
            }
            Self::ChangeIntegration(crate::IntegrationChange::RegenerateAppSecret { .. }) => {
                "regenerate an OAuth secret"
            }
            Self::ChangeIntegration(crate::IntegrationChange::CreateConnection { .. }) => {
                "create an OAuth connection"
            }
            Self::ChangeIntegration(crate::IntegrationChange::UpdateConnection { .. }) => {
                "change an OAuth connection"
            }
            Self::ChangeIntegration(crate::IntegrationChange::DeleteConnection { .. }) => {
                "delete an OAuth connection"
            }
            Self::ChangeIntegration(crate::IntegrationChange::ValidateConnection { .. }) => {
                "validate an OAuth connection"
            }
            Self::CreateAccessToken { .. } => "create an access token",
            Self::SetAccessTokenActive { active: true, .. } => "turn on an access token",
            Self::SetAccessTokenActive { active: false, .. } => "turn off an access token",
            Self::RevokeAccessToken { .. } => "delete an access token",
            Self::AddTeamMembers { .. } => "add people to the team",
            Self::InviteByEmail { .. } => "send email invites",
            Self::Preferences(_) => "save preferences",
            Self::ReadThread { .. } => "mark thread read",
            Self::ReadAllThreads { .. } => "mark threads read",
            Self::CreateCategory { .. } => "create category",
            Self::UpdateCategory { .. } => "change category",
            Self::CategoryOrder { .. } => "reorder categories",
            Self::DeleteCategory { .. } => "delete category",
            Self::Follow { follow: true, .. } => "follow thread",
            Self::Follow { follow: false, .. } => "unfollow thread",
            Self::Resolve(_) => "open link",
            Self::Suggest { .. } => "suggest people",
            Self::Acknowledge { acknowledged, .. } => crate::priority::ack_action(*acknowledged),
            Self::Schedule(post) if post.id.is_empty() => "schedule message",
            Self::Schedule(_) => "change scheduled message",
            Self::DeleteScheduled { .. } => "delete scheduled message",
        }
    }

    /// The post, channel or user it was about.
    fn target(&self, user_id: &str) -> String {
        match self {
            Self::Edit { post_id, .. }
            | Self::Pin { post_id, .. }
            | Self::MoveThread { post_id, .. }
            | Self::Reminder { post_id, .. }
            | Self::PostAction { post_id, .. }
            | Self::Delete { post_id }
            | Self::RemoveLinkPreview { post_id }
            | Self::Unread { post_id, .. } => post_id.clone(),
            Self::React { reaction, .. } => reaction.post_id.clone(),
            Self::View { channel_id, .. }
            | Self::UnreadChannel { channel_id, .. }
            | Self::DeleteDraft { channel_id, .. } => channel_id.clone(),
            Self::SaveDraft(draft) => draft.channel_id.clone(),
            Self::Status { .. }
            | Self::NotifyProps(_)
            | Self::CustomStatus(_)
            | Self::Profile(_)
            | Self::UserProp { .. }
            | Self::Picture(_)
            | Self::Sessions
            | Self::AuthorizedApps
            | Self::CheckTerms { .. }
            | Self::AnswerTerms { .. }
            | Self::Password(_)
            | Self::Deactivate
            | Self::MfaSecret
            | Self::Mfa { .. }
            | Self::AccessTokens
            | Self::CreateAccessToken { .. } => user_id.to_owned(),
            Self::GroupMembers { group_id } => group_id.clone(),
            Self::ProfileAttributes { user_id } => user_id.clone(),
            Self::ContentFlagging { team_id } => team_id.clone(),
            Self::RevealPost { post_id }
            | Self::BurnPost { post_id }
            | Self::ForgetPost { post_id } => post_id.clone(),
            Self::FlagPost { post_id, .. } => post_id.clone(),
            Self::ChangeGroup(change) => change.group_id().unwrap_or_default().to_owned(),
            Self::Integrations { team_id } => team_id.clone(),
            Self::FileLink { file_id } => file_id.clone(),
            Self::ChangeIntegration(change) => change.team_id().to_owned(),
            Self::SetAccessTokenActive { token_id, .. } | Self::RevokeAccessToken { token_id } => {
                token_id.clone()
            }
            Self::RevokeSession { session_id } => session_id.clone(),
            Self::DeauthorizeApp { client_id } => client_id.clone(),
            Self::AddEmoji { name, .. } => name.clone(),
            Self::DeleteEmoji { emoji_id } => emoji_id.clone(),
            Self::OpenDirect { user_ids } => user_ids.join(","),
            Self::Roles { names } => names.join(","),
            Self::CreateTeam { name, .. } => name.clone(),
            Self::TeamRoles | Self::BrowseTeams | Self::JoinTeamByInvite { .. } => {
                user_id.to_owned()
            }
            Self::JoinTeam { team_id }
            | Self::LeaveTeam { team_id }
            | Self::TeamNonMembers { team_id, .. }
            | Self::TeamSettings { team_id }
            | Self::TeamAdmins { team_id }
            | Self::TeamPeople { team_id }
            | Self::TeamAdmin { team_id, .. }
            | Self::RemoveFromTeam { team_id, .. }
            | Self::PatchTeam { team_id, .. }
            | Self::RegenerateInvite { team_id }
            | Self::TeamIcon { team_id, .. }
            | Self::AddTeamMembers { team_id, .. }
            | Self::InviteByEmail { team_id, .. } => team_id.clone(),
            Self::Join { channel_id }
            | Self::Leave { channel_id }
            | Self::Archive { channel_id }
            | Self::Unarchive { channel_id }
            | Self::RemoveMember { channel_id, .. }
            | Self::ChannelAdmin { channel_id, .. }
            | Self::ChannelMembers { channel_id }
            | Self::ChannelFiles { channel_id, .. }
            | Self::NonMembers { channel_id, .. }
            | Self::CommonTeams { channel_id }
            | Self::Privacy { channel_id, .. }
            | Self::ConvertGroup { channel_id, .. }
            | Self::Patch { channel_id, .. }
            | Self::Notify { channel_id, .. }
            | Self::AddMembers { channel_id, .. } => channel_id.clone(),
            Self::Listing(crate::Listing::Saved | crate::Listing::Unreads { .. })
            | Self::TestNotification => user_id.to_owned(),
            Self::Listing(crate::Listing::Pinned { channel_id }) => channel_id.clone(),
            Self::Listing(crate::Listing::EditHistory { post_id }) => post_id.clone(),
            Self::Listing(crate::Listing::Mentions { team_id, .. })
            | Self::Browse { team_id }
            | Self::People { team_id, .. }
            | Self::Search { team_id, .. }
            | Self::ReadAllThreads { team_id } => team_id.clone(),
            Self::CreateCategory { category, .. } | Self::UpdateCategory { category, .. } => {
                category.display_name.clone()
            }
            Self::DeleteCategory { category_id, .. } => category_id.clone(),
            Self::CategoryOrder { team_id, .. } => team_id.clone(),
            Self::ReadThread { thread_id, .. } | Self::Follow { thread_id, .. } => {
                thread_id.clone()
            }
            Self::Create(channel) => channel.name.clone(),
            Self::Suggest { term, .. } => term.clone(),
            Self::Acknowledge { post_id, .. } => post_id.clone(),
            Self::Schedule(post) => post.channel_id.clone(),
            Self::DeleteScheduled { id } => id.clone(),
            Self::SubmitDialog(submit) => submit.callback_id.clone(),
            Self::SuggestCommands { channel_id, .. } => channel_id.clone(),
            Self::ExecuteCommand(command) => command.channel_id.clone(),
            Self::Resolve(query) => match query {
                crate::LinkQuery::Post { post_id } => post_id.clone(),
                crate::LinkQuery::Channel { name, .. } => name.clone(),
                crate::LinkQuery::User { username } => username.clone(),
            },
            Self::Preferences(preferences) | Self::DeletePreferences(preferences) => preferences
                .iter()
                .map(|preference| preference.name.as_str())
                .collect::<Vec<_>>()
                .join(","),
        }
    }
}

/// The server call that keeps a draft in sync: none unless the server allows
/// synced drafts, and a delete for an empty one.
pub(crate) fn draft_write(synced: bool, draft: Draft) -> Option<Write> {
    if !synced {
        return None;
    }
    Some(if draft.message.is_empty() && draft.file_ids.is_empty() {
        Write::DeleteDraft {
            channel_id: draft.channel_id,
            root_id: draft.root_id,
        }
    } else {
        Write::SaveDraft(Box::new(draft))
    })
}

/// Makes the call and sends its result back.
/// Whether the user must accept `terms` first, as the official client
/// decides: they never accepted these terms (an admin's edit makes new
/// ones), or their acceptance is older than `re_acceptance_days`.
pub(crate) fn terms_needed(
    terms: &matty_api::models::TermsOfService,
    accepted: Option<&matty_api::models::UserTermsOfService>,
    re_acceptance_days: u64,
    now: i64,
) -> bool {
    if terms.id.is_empty() {
        return false;
    }
    let Some(accepted) = accepted.filter(|accepted| accepted.terms_of_service_id == terms.id)
    else {
        return true;
    };
    let period = i64::try_from(re_acceptance_days)
        .unwrap_or(i64::MAX / 86_400_000)
        .saturating_mul(86_400_000);
    period > 0 && now - accepted.create_at > period
}

pub(crate) async fn run(
    client: Client,
    user_id: String,
    write: Write,
    results: UnboundedSender<Loaded>,
) {
    // A dialog showing an App's form goes back to the App (#226).
    let write = match write {
        Write::SubmitDialog(submit) if crate::apps::is_app_dialog(&submit.url) => {
            return crate::apps::submit(client, *submit, results).await;
        }
        other => other,
    };
    let action = write.action();
    let target = write.target(&user_id);
    let outcome: Result<Option<Loaded>, ApiError> = async {
        Ok(match write {
            Write::Edit {
                post_id,
                message,
                file_ids,
            } => {
                let patch = PostPatch {
                    message: Some(message),
                    file_ids,
                    ..PostPatch::default()
                };
                Some(Loaded::Edited(Box::new(
                    client.patch_post(&post_id, &patch).await?,
                )))
            }
            Write::ReadThread {
                team_id,
                thread_id,
                at,
            } => {
                let thread = client
                    .mark_thread_read(&user_id, &team_id, &thread_id, at)
                    .await?;
                Some(Loaded::Threads {
                    team_id,
                    threads: vec![thread],
                    total: None,
                })
            }
            Write::ReadAllThreads { team_id } => {
                client.mark_all_threads_read(&user_id, &team_id).await?;
                None
            }
            Write::Resolve(query) => {
                let answer = match resolve(&client, &query).await {
                    Ok(answer) => Some(answer),
                    // Gone, or not the user's to see: the app says so.
                    Err(ApiError::Server {
                        status: 403 | 404, ..
                    }) => None,
                    Err(error) => return Err(error),
                };
                Some(Loaded::Resolved { query, answer })
            }
            Write::Suggest {
                term,
                team_id,
                channel_id,
            } => {
                // Suggestions are a nicety: a failure leaves the local ones
                // rather than an error the user did not cause.
                let users = match client
                    .autocomplete_users(&term, team_id.as_deref(), channel_id.as_deref())
                    .await
                {
                    Ok(found) => found
                        .users
                        .into_iter()
                        .chain(found.out_of_channel)
                        .collect(),
                    Err(error) => {
                        tracing::warn!(%error, "could not suggest people");
                        Vec::new()
                    }
                };
                Some(Loaded::Suggested { term, users })
            }
            Write::Follow {
                team_id,
                thread_id,
                follow,
            } => {
                if follow {
                    client.follow_thread(&user_id, &team_id, &thread_id).await?;
                } else {
                    client
                        .unfollow_thread(&user_id, &team_id, &thread_id)
                        .await?;
                }
                None
            }
            Write::Acknowledge {
                post_id,
                acknowledged,
            } => {
                let result = if acknowledged {
                    client.acknowledge_post(&user_id, &post_id).await
                } else {
                    client
                        .unacknowledge_post(&user_id, &post_id)
                        .await
                        .map(|()| matty_api::models::PostAcknowledgement {
                            user_id: user_id.clone(),
                            post_id: post_id.clone(),
                            acknowledged_at: 0,
                        })
                };
                Some(match result {
                    Ok(ack) => Loaded::Acknowledged { ack, acknowledged },
                    Err(error) => Loaded::AckFailed {
                        ack: matty_api::models::PostAcknowledgement {
                            user_id: user_id.clone(),
                            post_id,
                            acknowledged_at: 0,
                        },
                        acknowledged,
                        error: told(&error),
                    },
                })
            }
            Write::Schedule(mut post) => {
                post.user_id.clone_from(&user_id);
                let saved = if post.id.is_empty() {
                    client.schedule_post(&post).await?
                } else {
                    client.update_scheduled_post(&post).await?
                };
                Some(Loaded::Scheduled(crate::priority::ScheduledChange::Upsert(
                    Box::new(saved),
                )))
            }
            Write::DeleteScheduled { id } => {
                client.delete_scheduled_post(&id).await?;
                Some(Loaded::Scheduled(crate::priority::ScheduledChange::Remove(
                    id,
                )))
            }
            Write::Delete { post_id } => {
                client.delete_post(&post_id).await?;
                Some(Loaded::Deleted { post_id })
            }
            Write::RemoveLinkPreview { post_id } => {
                // The patch replaces every prop, so it starts from the
                // server's, as the webapp's does.
                let mut props = client.get_post(&post_id).await?.props;
                props.insert(
                    "remove_link_preview".to_owned(),
                    serde_json::Value::String("true".to_owned()),
                );
                let patch = PostPatch {
                    props: Some(props.into_iter().collect()),
                    ..PostPatch::default()
                };
                Some(Loaded::Edited(Box::new(
                    client.patch_post(&post_id, &patch).await?,
                )))
            }
            Write::View {
                channel_id,
                prev_channel_id,
            } => {
                client.view_channel(&channel_id, &prev_channel_id).await?;
                None
            }
            Write::Unread {
                post_id,
                collapsed_threads,
            } => {
                let unread = client
                    .set_post_unread(&user_id, &post_id, collapsed_threads)
                    .await?;
                Some(Loaded::Unread(Box::new(unread)))
            }
            Write::UnreadChannel {
                channel_id,
                collapsed_threads,
            } => {
                // System messages such as joins do not count as unread, so
                // the newest message someone wrote is the one to mark.
                let mut query = matty_api::PostsQuery::latest(30);
                query.collapsed_threads = collapsed_threads;
                let page = client.channel_posts(&channel_id, &query).await?;
                let Some(post_id) = page.order.iter().find(|id| {
                    page.posts
                        .get(*id)
                        .is_some_and(|post| !post.kind.starts_with("system_"))
                }) else {
                    return Ok(None);
                };
                let unread = client
                    .set_post_unread(&user_id, post_id, collapsed_threads)
                    .await?;
                Some(Loaded::Unread(Box::new(unread)))
            }
            Write::React { reaction, add } => {
                let result = if add {
                    client
                        .add_reaction(&reaction.user_id, &reaction.post_id, &reaction.emoji_name)
                        .await
                        .map(|_| ())
                } else {
                    client
                        .remove_reaction(&reaction.user_id, &reaction.post_id, &reaction.emoji_name)
                        .await
                };
                if let Err(error) = result {
                    Some(Loaded::ReactFailed {
                        reaction: Box::new(reaction),
                        added: add,
                        error: told(&error),
                    })
                } else {
                    None
                }
            }
            Write::SaveDraft(draft) => {
                client.save_draft(&draft).await?;
                None
            }
            Write::DeleteDraft {
                channel_id,
                root_id,
            } => {
                client.delete_draft(&user_id, &channel_id, &root_id).await?;
                None
            }
            Write::Status {
                status,
                dnd_end_time,
            } => {
                let status = client.set_status(&user_id, &status, dnd_end_time).await?;
                Some(Loaded::Statuses(vec![status]))
            }
            Write::NotifyProps(notify_props) => {
                let user = client.patch_notify_props(&user_id, &notify_props).await?;
                Some(Loaded::Users(vec![user]))
            }
            Write::CustomStatus(status) => {
                match status {
                    Some(status) => client.set_custom_status(&user_id, &status).await?,
                    None => client.clear_custom_status(&user_id).await?,
                }
                // The user's props now hold it, and the recent statuses.
                Some(Loaded::Users(vec![client.me().await?]))
            }
            Write::UserProp { key, value } => {
                // The server replaces `props` whole, so start from its copy
                // rather than one that may be stale.
                let mut props = client.me().await?.props;
                props.insert(key, value);
                let patch = matty_api::ProfilePatch {
                    props: Some(Box::new(props)),
                    ..matty_api::ProfilePatch::default()
                };
                Some(Loaded::Users(vec![
                    client.patch_profile(&user_id, &patch).await?,
                ]))
            }
            Write::Profile(patch) => {
                let user = client.patch_profile(&user_id, &patch).await?;
                Some(Loaded::Users(vec![user]))
            }
            Write::Picture(picture) => {
                match picture {
                    Some((bytes, file_name)) => {
                        client.set_profile_image(&user_id, bytes, file_name).await?
                    }
                    None => client.reset_profile_image(&user_id).await?,
                }
                // The new `last_picture_update` refetches the picture.
                Some(Loaded::Users(vec![client.me().await?]))
            }
            Write::AddEmoji {
                name,
                image: (bytes, file_name),
            } => {
                let emoji = client
                    .create_emoji(&user_id, &name, bytes, file_name)
                    .await?;
                Some(Loaded::Emoji(vec![emoji]))
            }
            Write::DeleteEmoji { emoji_id } => {
                client.delete_emoji(&emoji_id).await?;
                // Stored as deleted, so it leaves the list.
                Some(Loaded::Emoji(vec![matty_api::models::Emoji {
                    id: emoji_id,
                    delete_at: 1,
                    ..Default::default()
                }]))
            }
            Write::OpenDirect { user_ids } => {
                let channel = match user_ids.as_slice() {
                    [other] => client.direct_channel(&user_id, other).await?,
                    others => {
                        let mut everyone = vec![user_id.clone()];
                        everyone.extend(others.iter().filter(|id| **id != user_id).cloned());
                        client.group_channel(&everyone).await?
                    }
                };
                // A conversation the user closed shows again.
                if let Some((category, name)) = matty_store::sidebar::show_preference(
                    &channel.kind,
                    &channel.id,
                    &channel.name,
                    &user_id,
                ) {
                    client
                        .save_preferences(
                            &user_id,
                            &[matty_api::models::Preference {
                                user_id: user_id.clone(),
                                category: category.to_owned(),
                                name,
                                value: "true".to_owned(),
                            }],
                        )
                        .await?;
                }
                let member = client.my_channel_member(&channel.id).await?;
                Some(Loaded::Ready {
                    channel: Box::new(channel),
                    member: Box::new(member),
                })
            }
            Write::BrowseTeams => {
                let mut teams = Vec::new();
                for page in 0..BROWSE_PAGES {
                    let batch = client.teams(page, PAGE).await?;
                    let last = batch.len() < PAGE as usize;
                    teams.extend(batch);
                    if last {
                        break;
                    }
                }
                Some(Loaded::JoinableTeams(teams))
            }
            Write::JoinTeam { team_id } => {
                client.add_team_member(&team_id, &user_id).await?;
                joined_team(&client, &user_id, team_id, &results).await?
            }
            Write::JoinTeamByInvite { invite_id } => {
                let member = client.join_team_by_invite(&invite_id).await?;
                joined_team(&client, &user_id, member.team_id, &results).await?
            }
            Write::CreateTeam { display_name, name } => {
                let team = client.create_team(&display_name, &name).await?;
                joined_team(&client, &user_id, team.id, &results).await?
            }
            Write::LeaveTeam { team_id } => {
                client.remove_team_member(&team_id, &user_id).await?;
                Some(Loaded::LeftTeam { team_id })
            }
            Write::Join { channel_id } => {
                let member = client.add_channel_member(&channel_id, &user_id).await?;
                let channel = client.channel(&channel_id).await?;
                Some(Loaded::Ready {
                    channel: Box::new(channel),
                    member: Box::new(member),
                })
            }
            Write::Leave { channel_id } => {
                client.remove_channel_member(&channel_id, &user_id).await?;
                Some(Loaded::Left { channel_id })
            }
            Write::RemoveMember {
                channel_id,
                user_id,
            } => {
                client.remove_channel_member(&channel_id, &user_id).await?;
                Some(Loaded::Stats(client.channel_stats(&channel_id).await?))
            }
            Write::Archive { channel_id } => {
                client.archive_channel(&channel_id).await?;
                Some(Loaded::Left { channel_id })
            }
            Write::Unarchive { channel_id } => {
                let channel = client.restore_channel(&channel_id).await?;
                let member = client.my_channel_member(&channel_id).await.ok();
                Some(Loaded::Channel {
                    channel: Box::new(channel),
                    member: member.map(Box::new),
                })
            }
            Write::Privacy {
                channel_id,
                private,
            } => {
                let channel = client.set_channel_privacy(&channel_id, private).await?;
                Some(Loaded::Channel {
                    channel: Box::new(channel),
                    member: None,
                })
            }
            Write::ConvertGroup {
                channel_id,
                team_id,
                name,
                display_name,
            } => {
                let channel = client
                    .convert_group_to_channel(&channel_id, &team_id, &name, &display_name)
                    .await?;
                let member = client.my_channel_member(&channel_id).await?;
                // Ready opens it, in its new team.
                Some(Loaded::Ready {
                    channel: Box::new(channel),
                    member: Box::new(member),
                })
            }
            Write::Browse { team_id } => {
                let mut channels = Vec::new();
                for page in 0..BROWSE_PAGES {
                    let batch = client.public_channels(&team_id, page, PAGE).await?;
                    let last = batch.len() < PAGE as usize;
                    channels.extend(batch);
                    if last {
                        break;
                    }
                }
                // Archived channels follow, marked by `delete_at`. A server
                // that hides them from users refuses the call, which leaves
                // the rest of the list.
                for page in 0..BROWSE_PAGES {
                    let batch = match client.archived_channels(&team_id, page, PAGE).await {
                        Ok(batch) => batch,
                        Err(error) => {
                            tracing::info!("no archived channels to browse: {error}");
                            break;
                        }
                    };
                    let last = batch.len() < PAGE as usize;
                    channels.extend(batch);
                    if last {
                        break;
                    }
                }
                // The private channels the user is in, for the Private
                // filter (#1010); public ones are listed above already.
                channels.extend(
                    client
                        .my_channels(&team_id)
                        .await?
                        .into_iter()
                        .filter(|channel| channel.kind == "P" && channel.delete_at == 0),
                );
                // The server refuses the whole count when one channel in it
                // is archived and the user isn't in it, and a list without
                // counts beats no list.
                let ids: Vec<String> = channels
                    .iter()
                    .filter(|channel| channel.delete_at == 0)
                    .map(|channel| channel.id.clone())
                    .collect();
                let members = if ids.is_empty() {
                    std::collections::HashMap::new()
                } else {
                    client
                        .channel_member_counts(&ids)
                        .await
                        .unwrap_or_else(|error| {
                            tracing::warn!(%error, "could not count channel members to browse");
                            std::collections::HashMap::new()
                        })
                };
                Some(Loaded::Directory {
                    team_id,
                    channels,
                    members,
                })
            }
            Write::People { team_id, everyone } => {
                let mut users = Vec::new();
                for page in 0..PEOPLE_PAGES {
                    let batch = if everyone {
                        client.active_users(page, PAGE).await?
                    } else {
                        client.team_users(&team_id, page, PAGE).await?
                    };
                    let last = batch.len() < PAGE as usize;
                    users.extend(batch);
                    if last {
                        break;
                    }
                }
                Some(Loaded::People { team_id, users })
            }
            Write::ChannelFiles {
                team_id,
                channel_id,
            } => {
                // The webapp's Channel files asks the same way: a file
                // search for everything in the channel.
                let mut query = SearchQuery::new(format!("channel:{channel_id}"));
                query.per_page = CHANNEL_FILES;
                query.include_deleted_channels = true;
                let mut files: Vec<_> = client
                    .search_files(&team_id, &query)
                    .await?
                    .ordered()
                    .filter(|file| file.delete_at == 0)
                    .cloned()
                    .collect();
                files.sort_by_key(|file| std::cmp::Reverse(file.create_at));
                Some(Loaded::ChannelFiles { channel_id, files })
            }
            Write::Roles { names } => Some(Loaded::Roles(client.roles(&names).await?)),
            Write::TeamRoles => Some(Loaded::TeamMembers(client.my_team_members().await?)),
            Write::NonMembers {
                team_id,
                channel_id,
                group_constrained,
            } => {
                let mut users = Vec::new();
                for page in 0..PEOPLE_PAGES {
                    let batch = client
                        .users_not_in_channel(&team_id, &channel_id, group_constrained, page, PAGE)
                        .await?;
                    let last = batch.len() < PAGE as usize;
                    users.extend(batch);
                    if last {
                        break;
                    }
                }
                Some(Loaded::NonMembers { channel_id, users })
            }
            Write::ProfileAttributes { user_id } => {
                // A server without them (before 10.5, or unlicensed)
                // refuses; the profile then shows none, quietly.
                let attributes = match client.profile_fields().await {
                    Ok(fields) if !fields.is_empty() => client
                        .profile_values(&user_id)
                        .await
                        .map(|values| matty_api::models::profile_attributes(&fields, &values))
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                Some(Loaded::Changes(vec![crate::ChangeSet::ProfileAttributes {
                    user_id,
                    attributes: attributes.into(),
                }]))
            }
            Write::ContentFlagging { team_id } => {
                // Unlicensed, or the admin left the team out: no reporting.
                let config = match client.content_flagging_on(&team_id).await {
                    Ok(true) => client.flag_config().await.ok().map(std::sync::Arc::new),
                    _ => None,
                };
                Some(Loaded::Changes(vec![crate::ChangeSet::ContentFlagging {
                    team_id,
                    config,
                }]))
            }
            Write::RevealPost { post_id } => Some(Loaded::Edited(Box::new(
                client.reveal_post(&post_id).await?,
            ))),
            Write::BurnPost { post_id } => {
                client.burn_post(&post_id).await?;
                Some(Loaded::Deleted { post_id })
            }
            // Its time ran out: the server leaves it out from now on, so
            // the copy here goes too.
            Write::ForgetPost { post_id } => Some(Loaded::Deleted { post_id }),
            Write::FlagPost {
                post_id,
                reason,
                comment,
            } => {
                client.flag_post(&post_id, &reason, &comment).await?;
                None
            }
            Write::CommonTeams { channel_id } => {
                let team_ids = client
                    .common_teams(&channel_id)
                    .await?
                    .into_iter()
                    .map(|team| team.id)
                    .collect();
                Some(Loaded::CommonTeams {
                    channel_id,
                    team_ids,
                })
            }
            Write::ChannelMembers { channel_id } => {
                Some(channel_members(&client, channel_id).await?)
            }
            Write::ChannelAdmin {
                channel_id,
                user_id,
                admin,
            } => {
                client
                    .set_channel_admin(&channel_id, &user_id, admin)
                    .await?;
                Some(channel_members(&client, channel_id).await?)
            }
            Write::Search {
                team_id,
                query,
                all_teams,
                cached,
            } => {
                let results = if all_teams {
                    client.search_posts_everywhere(&query).await?
                } else {
                    client.search_posts(&team_id, &query).await?
                };
                let posts: Vec<_> = results.list.ordered().cloned().collect();
                // The first page also finds files (#207); a server that
                // cannot search them still answers with its posts.
                let files = if query.page == 0 {
                    let found = if all_teams {
                        client.search_files_everywhere(&query).await
                    } else {
                        client.search_files(&team_id, &query).await
                    };
                    match found {
                        Ok(found) => found
                            .ordered()
                            .filter(|file| file.delete_at == 0)
                            .cloned()
                            .collect(),
                        Err(error) => {
                            tracing::warn!(%error, "file search failed");
                            Vec::new()
                        }
                    }
                } else {
                    Vec::new()
                };
                let mut channels: Vec<matty_api::models::Channel> = Vec::new();
                for post in &posts {
                    if cached.contains(&post.channel_id)
                        || channels.iter().any(|channel| channel.id == post.channel_id)
                    {
                        continue;
                    }
                    match client.channel(&post.channel_id).await {
                        Ok(channel) => channels.push(channel),
                        Err(error) => tracing::warn!(%error, "result's channel failed"),
                    }
                }
                Some(Loaded::Search {
                    channels,
                    more: posts.len() >= query.per_page as usize,
                    posts,
                    terms: query.terms,
                    page: query.page,
                    files,
                })
            }
            Write::CreateCategory { team_id, category } => {
                client.create_category(&team_id, &category).await?;
                categories(&client, team_id).await?
            }
            Write::UpdateCategory { team_id, category } => {
                client
                    .update_categories(&team_id, std::slice::from_ref(&*category))
                    .await?;
                categories(&client, team_id).await?
            }
            Write::CategoryOrder { team_id, order } => {
                client.set_category_order(&team_id, &order).await?;
                categories(&client, team_id).await?
            }
            Write::DeleteCategory {
                team_id,
                category_id,
            } => {
                client.delete_category(&team_id, &category_id).await?;
                categories(&client, team_id).await?
            }
            Write::Patch { channel_id, patch } => {
                let channel = client.patch_channel(&channel_id, &patch).await?;
                Some(Loaded::Channel {
                    channel: Box::new(channel),
                    member: None,
                })
            }
            Write::Notify { channel_id, props } => {
                client
                    .update_channel_notify_props(&channel_id, &user_id, &props)
                    .await?;
                let member = client.my_channel_member(&channel_id).await?;
                let channel = client.channel(&channel_id).await?;
                Some(Loaded::Channel {
                    channel: Box::new(channel),
                    member: Some(Box::new(member)),
                })
            }
            Write::Preferences(preferences) => {
                client.save_preferences(&user_id, &preferences).await?;
                None
            }
            Write::DeletePreferences(preferences) => {
                client.delete_preferences(&user_id, &preferences).await?;
                None
            }
            Write::TestNotification => {
                client.send_test_notification().await?;
                None
            }
            Write::Reminder {
                post_id,
                target_time,
            } => {
                client
                    .set_post_reminder(&user_id, &post_id, target_time)
                    .await?;
                None
            }
            Write::PostAction {
                post_id,
                action_id,
                selected_option,
                cookie,
            } => {
                client
                    .do_post_action(&post_id, &action_id, selected_option.as_deref(), &cookie)
                    .await?;
                Some(Loaded::PostActionDone { post_id, action_id })
            }
            Write::SuggestCommands {
                team_id,
                channel_id,
                root_id,
                user_input,
            } => {
                let suggestions =
                    suggest_commands(&client, &team_id, &channel_id, &root_id, &user_input).await;
                Some(Loaded::CommandSuggestions {
                    channel_id,
                    root_id,
                    user_input,
                    suggestions,
                })
            }
            Write::ExecuteCommand(command) => {
                let outcome = match client.execute_command(&command).await {
                    Ok(mut response) => {
                        response.goto_location =
                            on_server(client.base_url().as_str(), &response.goto_location);
                        Ok(response)
                    }
                    // Unknown, refused or broken: the server's words show
                    // where it was typed. Offline is the usual toast.
                    Err(ApiError::Server { message, .. }) => Err(message),
                    Err(error) => return Err(error),
                };
                Some(Loaded::CommandRan { command, outcome })
            }
            Write::SubmitDialog(mut submit) => {
                submit.user_id.clone_from(&user_id);
                let answer = client.submit_dialog(&submit).await?;
                Some(Loaded::DialogSubmitted {
                    callback_id: submit.callback_id,
                    cancelled: submit.cancelled,
                    answer,
                })
            }
            Write::Pin { post_id, pinned } => {
                if pinned {
                    client.pin_post(&post_id).await?;
                } else {
                    client.unpin_post(&post_id).await?;
                }
                None
            }
            Write::Listing(listing) => {
                let list = match &listing {
                    crate::Listing::Saved => client.saved_posts(&user_id, 0, LISTING_PAGE).await,
                    crate::Listing::Pinned { channel_id } => client.pinned_posts(channel_id).await,
                    crate::Listing::EditHistory { post_id } => {
                        let versions = match client.edit_history(post_id).await {
                            Ok(versions) => versions,
                            Err(error) if told(&error).is_none() => {
                                return Ok(Some(Loaded::ListingOffline(listing)));
                            }
                            Err(error) => return Err(error),
                        };
                        let current = client.get_post(post_id).await?;
                        // The server lists the versions newest first.
                        let posts = std::iter::once(current).chain(versions).collect();
                        return Ok(Some(Loaded::Listing { listing, posts }));
                    }
                    crate::Listing::Mentions { team_id, terms } => {
                        let mut query = SearchQuery::new(terms.clone());
                        query.is_or_search = true;
                        query.per_page = LISTING_PAGE;
                        client
                            .search_posts(team_id, &query)
                            .await
                            .map(|found| found.list)
                    }
                    crate::Listing::Unreads {
                        channel_ids,
                        collapsed_threads,
                    } => {
                        // Channel by channel, in the digest's order: each
                        // one's first few unread posts, oldest first.
                        let mut posts = Vec::new();
                        for channel_id in channel_ids.iter().take(DIGEST_CHANNELS) {
                            let list = match client
                                .posts_around_unread(
                                    &user_id,
                                    channel_id,
                                    0,
                                    DIGEST_POSTS,
                                    *collapsed_threads,
                                )
                                .await
                            {
                                Ok(list) => list,
                                Err(error) if told(&error).is_none() => {
                                    return Ok(Some(Loaded::ListingOffline(listing)));
                                }
                                Err(error) => return Err(error),
                            };
                            let mut found: Vec<_> = list.ordered().cloned().collect();
                            found.sort_by_key(|post| post.create_at);
                            posts.extend(found.into_iter().take(DIGEST_POSTS as usize));
                        }
                        return Ok(Some(Loaded::Listing { listing, posts }));
                    }
                };
                let list = match list {
                    Ok(list) => list,
                    // Unreachable: the cache answers what it can.
                    Err(error) if told(&error).is_none() => {
                        return Ok(Some(Loaded::ListingOffline(listing)));
                    }
                    Err(error) => return Err(error),
                };
                let mut posts: Vec<_> = list.ordered().cloned().collect();
                posts.sort_by_key(|post| std::cmp::Reverse(post.create_at));
                Some(Loaded::Listing { listing, posts })
            }
            Write::TeamNonMembers {
                team_id,
                group_constrained,
            } => {
                let mut users = Vec::new();
                for page in 0..PEOPLE_PAGES {
                    let batch = client
                        .users_not_in_team(&team_id, group_constrained, page, PAGE)
                        .await?;
                    let last = batch.len() < PAGE as usize;
                    users.extend(batch);
                    if last {
                        break;
                    }
                }
                // The server leaves the invite id out for people who may
                // not invite.
                let invite_id = client.team(&team_id).await?.invite_id;
                Some(Loaded::TeamNonMembers {
                    team_id,
                    invite_id,
                    users,
                })
            }
            Write::TeamAdmins { team_id } => {
                let mut admins = Vec::new();
                for page in 0..PEOPLE_PAGES {
                    let batch = client.team_admin_users(&team_id, page, PAGE).await?;
                    let last = batch.len() < PAGE as usize;
                    admins.extend(batch.into_iter().map(|user| user.id));
                    if last {
                        break;
                    }
                }
                Some(Loaded::TeamAdmins { team_id, admins })
            }
            Write::TeamPeople { team_id } => Some(team_people(&client, team_id).await?),
            Write::TeamAdmin {
                team_id,
                user_id,
                admin,
            } => {
                client.set_team_admin(&team_id, &user_id, admin).await?;
                Some(team_people(&client, team_id).await?)
            }
            Write::RemoveFromTeam { team_id, user_id } => {
                client.remove_team_member(&team_id, &user_id).await?;
                Some(team_people(&client, team_id).await?)
            }
            Write::TeamSettings { team_id } => {
                Some(Loaded::TeamSettings(Box::new(client.team(&team_id).await?)))
            }
            Write::PatchTeam { team_id, patch } => Some(Loaded::TeamSettings(Box::new(
                client.patch_team(&team_id, &patch).await?,
            ))),
            Write::TeamIcon { team_id, icon } => {
                match icon {
                    Some((bytes, file_name)) => {
                        client.set_team_icon(&team_id, bytes, file_name).await?
                    }
                    None => client.remove_team_icon(&team_id).await?,
                }
                // The new `last_team_icon_update` refetches the icon.
                Some(Loaded::TeamSettings(Box::new(client.team(&team_id).await?)))
            }
            Write::MoveThread {
                post_id,
                channel_id,
            } => {
                client.move_thread(&post_id, &channel_id).await?;
                None
            }
            Write::RegenerateInvite { team_id } => Some(Loaded::TeamSettings(Box::new(
                client.regenerate_invite_id(&team_id).await?,
            ))),
            Write::Sessions => Some(Loaded::Sessions(sessions(&client, &user_id).await?)),
            Write::CheckTerms { re_acceptance_days } => {
                let terms = client.terms_of_service().await?;
                let accepted = client.user_terms_of_service(&user_id).await?;
                let now = web_time::SystemTime::now()
                    .duration_since(web_time::UNIX_EPOCH)
                    .map_or(0, |since| {
                        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
                    });
                Some(Loaded::Terms(
                    terms_needed(&terms, accepted.as_ref(), re_acceptance_days, now)
                        .then_some(terms),
                ))
            }
            Write::AnswerTerms { terms_id, accepted } => {
                client
                    .answer_terms_of_service(&user_id, &terms_id, accepted)
                    .await?;
                Some(Loaded::Terms(None))
            }
            Write::RevokeSession { session_id } => {
                client.revoke_session(&user_id, &session_id).await?;
                Some(Loaded::Sessions(sessions(&client, &user_id).await?))
            }
            Write::AuthorizedApps => Some(Loaded::AuthorizedApps(
                client.authorized_oauth_apps(&user_id).await?,
            )),
            Write::DeauthorizeApp { client_id } => {
                client.deauthorize_oauth_app(&client_id).await?;
                Some(Loaded::AuthorizedApps(
                    client.authorized_oauth_apps(&user_id).await?,
                ))
            }
            Write::Password(change) => {
                client
                    .change_password(&user_id, &change.current, &change.new)
                    .await?;
                Some(Loaded::PasswordChanged)
            }
            Write::Deactivate => {
                client.set_user_active(&user_id, false).await?;
                Some(Loaded::Deactivated)
            }
            Write::MfaSecret => Some(Loaded::MfaSecret(
                client.generate_mfa_secret(&user_id).await?,
            )),
            Write::Mfa { activate, code } => {
                client.set_mfa(&user_id, activate, &code).await?;
                Some(Loaded::Mfa(client.me().await?))
            }
            Write::AccessTokens => Some(Loaded::AccessTokens {
                created: None,
                tokens: client.access_tokens(&user_id).await?,
            }),
            Write::ChangeGroup(change) => {
                use crate::GroupChange;
                let archived = matches!(change, GroupChange::Archive { .. });
                let group_id = match change {
                    GroupChange::Create {
                        name,
                        display_name,
                        user_ids,
                    } => {
                        client
                            .create_group(&name, &display_name, &user_ids)
                            .await?
                            .id
                    }
                    GroupChange::Rename {
                        group_id,
                        name,
                        display_name,
                    } => {
                        client.patch_group(&group_id, &name, &display_name).await?;
                        group_id
                    }
                    GroupChange::AddMembers { group_id, user_ids } => {
                        client.add_group_members(&group_id, &user_ids).await?;
                        group_id
                    }
                    GroupChange::RemoveMembers { group_id, user_ids } => {
                        client.remove_group_members(&group_id, &user_ids).await?;
                        group_id
                    }
                    GroupChange::Archive { group_id } => {
                        client.archive_group(&group_id).await?;
                        group_id
                    }
                    GroupChange::Restore { group_id } => {
                        client.restore_group(&group_id).await?;
                        group_id
                    }
                };
                // The server also says so over the WebSocket, but the
                // dialog that asked should not wait for it.
                let (groups, mine) =
                    tokio::try_join!(client.mentionable_groups(), client.user_groups(&user_id))?;
                let _ = results.send(Loaded::Groups {
                    groups,
                    mine: mine.into_iter().map(|group| group.id).collect(),
                });
                // An archived group has no people left to show.
                if archived {
                    None
                } else {
                    let page = client.group_members(&group_id).await?;
                    Some(Loaded::GroupMembers {
                        group_id,
                        members: page.members,
                        total: page.total_member_count,
                    })
                }
            }
            Write::Integrations { team_id } => Some(integrations(&client, team_id, None).await?),
            Write::FileLink { file_id } => {
                let link = client.file_link(&file_id).await?;
                Some(Loaded::FileLink { file_id, link })
            }
            Write::ChangeIntegration(change) => {
                use crate::IntegrationChange;
                let team_id = change.team_id().to_owned();
                let created = match change {
                    IntegrationChange::CreateWebhook {
                        channel_id,
                        display_name,
                        description,
                        ..
                    } => Some(
                        client
                            .create_incoming_webhook(&channel_id, &display_name, &description)
                            .await?
                            .id,
                    ),
                    IntegrationChange::DeleteWebhook { hook_id, .. } => {
                        client.delete_incoming_webhook(&hook_id).await?;
                        None
                    }
                    IntegrationChange::CreateCommand(command) => {
                        Some(client.create_command(&command).await?.id)
                    }
                    IntegrationChange::DeleteCommand { command_id, .. } => {
                        client.delete_command(&command_id).await?;
                        None
                    }
                    IntegrationChange::UpdateWebhook(hook) => {
                        client.update_incoming_webhook(&hook).await?;
                        None
                    }
                    IntegrationChange::UpdateCommand(command) => {
                        client.update_command(&command).await?;
                        None
                    }
                    IntegrationChange::CreateOutgoing(hook) => {
                        Some(client.create_outgoing_webhook(&hook).await?.id)
                    }
                    IntegrationChange::UpdateOutgoing(hook) => {
                        client.update_outgoing_webhook(&hook).await?;
                        None
                    }
                    IntegrationChange::DeleteOutgoing { hook_id, .. } => {
                        client.delete_outgoing_webhook(&hook_id).await?;
                        None
                    }
                    IntegrationChange::CreateBot {
                        username,
                        display_name,
                        description,
                        ..
                    } => Some(
                        client
                            .create_bot(&username, &display_name, &description)
                            .await?
                            .user_id,
                    ),
                    IntegrationChange::UpdateBot { bot, .. } => {
                        client.patch_bot(&bot).await?;
                        None
                    }
                    IntegrationChange::SetBotActive {
                        user_id, active, ..
                    } => {
                        client.set_bot_active(&user_id, active).await?;
                        None
                    }
                    IntegrationChange::BotToken {
                        user_id,
                        description,
                        ..
                    } => {
                        let token = client.create_access_token(&user_id, &description).await?;
                        let mut loaded = integrations(&client, team_id, None).await?;
                        if let Loaded::Integrations { secret, .. } = &mut loaded {
                            *secret = Some(token.token);
                        }
                        return Ok(Some(loaded));
                    }
                    IntegrationChange::CreateApp { app, .. } => {
                        let made = client.create_oauth_app(&app).await?;
                        let mut loaded = integrations(&client, team_id, Some(made.id)).await?;
                        if let Loaded::Integrations { secret, .. } = &mut loaded {
                            *secret = Some(made.client_secret);
                        }
                        return Ok(Some(loaded));
                    }
                    IntegrationChange::UpdateApp { app, .. } => {
                        client.update_oauth_app(&app).await?;
                        None
                    }
                    IntegrationChange::DeleteApp { app_id, .. } => {
                        client.delete_oauth_app(&app_id).await?;
                        None
                    }
                    IntegrationChange::RegenerateAppSecret { app_id, .. } => {
                        let app = client.regenerate_oauth_secret(&app_id).await?;
                        let mut loaded = integrations(&client, team_id, None).await?;
                        if let Loaded::Integrations { secret, .. } = &mut loaded {
                            *secret = Some(app.client_secret);
                        }
                        return Ok(Some(loaded));
                    }
                    IntegrationChange::CreateConnection {
                        team_id,
                        connection,
                    } => {
                        client
                            .create_outgoing_oauth_connection(&team_id, &connection)
                            .await?;
                        // Nothing to show once, so the list comes back.
                        None
                    }
                    IntegrationChange::UpdateConnection {
                        team_id,
                        connection,
                    } => {
                        client
                            .update_outgoing_oauth_connection(&team_id, &connection)
                            .await?;
                        None
                    }
                    IntegrationChange::ValidateConnection {
                        team_id,
                        connection,
                    } => {
                        client
                            .validate_outgoing_oauth_connection(&team_id, &connection)
                            .await?;
                        let mut loaded = integrations(&client, team_id, None).await?;
                        if let Loaded::Integrations { validated, .. } = &mut loaded {
                            *validated = true;
                        }
                        return Ok(Some(loaded));
                    }
                    IntegrationChange::DeleteConnection { connection_id, .. } => {
                        client
                            .delete_outgoing_oauth_connection(&connection_id)
                            .await?;
                        None
                    }
                };
                Some(integrations(&client, team_id, created).await?)
            }
            Write::GroupMembers { group_id } => {
                let page = client.group_members(&group_id).await?;
                Some(Loaded::GroupMembers {
                    group_id,
                    members: page.members,
                    total: page.total_member_count,
                })
            }
            Write::CreateAccessToken { description } => {
                let created = client.create_access_token(&user_id, &description).await?;
                Some(Loaded::AccessTokens {
                    created: Some(created),
                    tokens: client.access_tokens(&user_id).await?,
                })
            }
            Write::SetAccessTokenActive { token_id, active } => {
                client.set_access_token_active(&token_id, active).await?;
                Some(Loaded::AccessTokens {
                    created: None,
                    tokens: client.access_tokens(&user_id).await?,
                })
            }
            Write::RevokeAccessToken { token_id } => {
                client.revoke_access_token(&token_id).await?;
                Some(Loaded::AccessTokens {
                    created: None,
                    tokens: client.access_tokens(&user_id).await?,
                })
            }
            Write::AddTeamMembers { team_id, user_ids } => {
                let outcomes = client.add_team_members(&team_id, &user_ids).await?;
                Some(Loaded::Invites { team_id, outcomes })
            }
            Write::InviteByEmail {
                team_id,
                emails,
                guest_channels,
                message,
            } => {
                let outcomes = if guest_channels.is_empty() {
                    client.invite_by_email(&team_id, &emails).await?
                } else {
                    client
                        .invite_guests_by_email(&team_id, &emails, &guest_channels, &message)
                        .await?
                };
                Some(Loaded::Invites { team_id, outcomes })
            }
            Write::AddMembers {
                channel_id,
                user_ids,
            } => {
                for id in &user_ids {
                    client.add_channel_member(&channel_id, id).await?;
                }
                Some(Loaded::Stats(client.channel_stats(&channel_id).await?))
            }
            Write::Create(new) => {
                let channel = client.create_channel(&new).await?;
                let member = client.my_channel_member(&channel.id).await?;
                Some(Loaded::Ready {
                    channel: Box::new(channel),
                    member: Box::new(member),
                })
            }
        })
    }
    .await;
    let message = match outcome {
        Ok(Some(message)) => message,
        Ok(None) => return,
        Err(error) => Loaded::WriteFailed {
            action,
            target,
            error: told(&error),
        },
    };
    let _ = results.send(message);
}

/// Loads a team the user just joined as the initial load would, then says
/// it is joined. The `added_to_team` event may load it too; the store takes
/// the same rows twice.
/// A team's people and which of them are its admins, for Team members
/// (#988).
async fn team_people(client: &Client, team_id: String) -> Result<Loaded, ApiError> {
    let mut users = Vec::new();
    let mut admins = Vec::new();
    for page in 0..PEOPLE_PAGES {
        let batch = client.team_users(&team_id, page, PAGE).await?;
        let last = batch.len() < PAGE as usize;
        users.extend(batch);
        if last {
            break;
        }
    }
    for page in 0..PEOPLE_PAGES {
        let batch = client.team_members(&team_id, page, PAGE).await?;
        let last = batch.len() < PAGE as usize;
        admins.extend(
            batch
                .into_iter()
                .filter(|member| {
                    member.delete_at == 0
                        && (member.scheme_admin
                            || member.roles.split_whitespace().any(|r| r == "team_admin"))
                })
                .map(|member| member.user_id),
        );
        if last {
            break;
        }
    }
    Ok(Loaded::TeamPeople {
        team_id,
        users,
        admins,
    })
}

async fn joined_team(
    client: &Client,
    user_id: &str,
    team_id: String,
    results: &UnboundedSender<Loaded>,
) -> Result<Option<Loaded>, ApiError> {
    let teams = client.my_teams().await?;
    let Some(team) = teams.into_iter().find(|team| team.id == team_id) else {
        return Ok(None);
    };
    // The engine is gone once the receiver is: nothing waits for these.
    results.send(Loaded::TeamInfo(Box::new(team))).ok();
    results
        .send(crate::load::team(client, user_id, &team_id).await?)
        .ok();
    Ok(Some(Loaded::JoinedTeam { team_id }))
}

/// What the server said, or `None` when it could not be reached: the
/// network is down or the request timed out, and the app says the user is
/// offline rather than quoting a transport error (#163).
fn told(error: &ApiError) -> Option<String> {
    match error {
        ApiError::Network(_) | ApiError::Timeout => None,
        error => Some(error.to_string()),
    }
}

/// What may come next in a slash command: the server's suggestions, or on
/// a server without them, the team's commands that start with what was
/// typed. Suggestions are a nicety, so a failure is none.
async fn suggest_commands(
    client: &Client,
    team_id: &str,
    channel_id: &str,
    root_id: &str,
    user_input: &str,
) -> Vec<matty_api::models::CommandSuggestion> {
    match client
        .command_suggestions(team_id, user_input, channel_id, root_id)
        .await
    {
        Ok(found) => return found,
        Err(error) => tracing::debug!(%error, "no command suggestions; listing commands"),
    }
    // Only a command name has suggestions this way.
    let Some(typed) = user_input
        .strip_prefix('/')
        .filter(|typed| !typed.contains(char::is_whitespace))
    else {
        return Vec::new();
    };
    match client.autocomplete_commands(team_id).await {
        Ok(commands) => command_names(&commands, typed),
        Err(error) => {
            tracing::warn!(%error, "could not list commands");
            Vec::new()
        }
    }
}

/// The commands whose trigger starts with `typed`, as suggestions.
pub(crate) fn command_names(
    commands: &[matty_api::models::SlashCommand],
    typed: &str,
) -> Vec<matty_api::models::CommandSuggestion> {
    let typed = typed.to_lowercase();
    let mut found: Vec<_> = commands
        .iter()
        .filter(|command| command.auto_complete && command.delete_at == 0)
        .filter(|command| command.trigger.to_lowercase().starts_with(&typed))
        .map(|command| matty_api::models::CommandSuggestion {
            complete: command.trigger.clone(),
            suggestion: command.trigger.clone(),
            hint: command.auto_complete_hint.clone(),
            description: if command.auto_complete_desc.is_empty() {
                command.description.clone()
            } else {
                command.auto_complete_desc.clone()
            },
            icon_data: String::new(),
        })
        .collect();
    found.sort_by(|a, b| a.complete.cmp(&b.complete));
    found.dedup_by(|a, b| a.complete == b.complete);
    found
}

/// `location` as a URL: a path such as `/team/channels/name` is on the
/// server at `base`; anything else stays as it is.
pub(crate) fn on_server(base: &str, location: &str) -> String {
    if !location.starts_with('/') || location.starts_with("//") {
        return location.to_owned();
    }
    let root = base.trim_end_matches('/');
    format!("{root}{location}")
}

/// A channel's people and which of them are its admins (#208), up to
/// [`PEOPLE_PAGES`] pages of each.
async fn channel_members(client: &Client, channel_id: String) -> Result<Loaded, ApiError> {
    let mut users = Vec::new();
    for page in 0..PEOPLE_PAGES {
        let batch = client.channel_users(&channel_id, page, PAGE).await?;
        let last = batch.len() < PAGE as usize;
        users.extend(batch);
        if last {
            break;
        }
    }
    let mut admins = Vec::new();
    for page in 0..PEOPLE_PAGES {
        let batch = client.channel_members(&channel_id, page, PAGE).await?;
        let last = batch.len() < PAGE as usize;
        admins.extend(
            batch
                .into_iter()
                .filter(is_channel_admin)
                .map(|member| member.user_id),
        );
        if last {
            break;
        }
    }
    Ok(Loaded::ChannelMembers {
        channel_id,
        users,
        admins,
    })
}

/// Whether a membership makes its member a channel admin.
fn is_channel_admin(member: &matty_api::models::ChannelMember) -> bool {
    member.scheme_admin
        || member
            .roles
            .split_whitespace()
            .any(|role| role == "channel_admin")
}

/// A team's categories after a change to them, so the sidebar shows the
/// server's result without waiting for the socket.
async fn categories(client: &Client, team_id: String) -> Result<Option<Loaded>, ApiError> {
    let categories = client.sidebar_categories(&team_id).await?;
    Ok(Some(Loaded::Categories {
        team_id,
        categories,
    }))
}

/// Asks the server what a link names.
async fn resolve(client: &Client, query: &crate::LinkQuery) -> Result<crate::LinkAnswer, ApiError> {
    use crate::{LinkAnswer, LinkQuery};
    use std::sync::Arc;
    Ok(match query {
        LinkQuery::Post { post_id } => {
            let post = client.get_post(post_id).await?;
            LinkAnswer::Channel(Arc::new(client.channel(&post.channel_id).await?))
        }
        LinkQuery::Channel { team_id, name } => {
            LinkAnswer::Channel(Arc::new(client.channel_by_name(team_id, name).await?))
        }
        LinkQuery::User { username } => {
            let users = client
                .users_by_usernames(std::slice::from_ref(username))
                .await?;
            let user = users.into_iter().next().ok_or(ApiError::Server {
                status: 404,
                id: "store.sql_user.missing".into(),
                message: "no such user".into(),
                request_id: None,
            })?;
            LinkAnswer::User(Arc::new(user))
        }
    })
}

/// The user's sessions, most recently active first.
async fn sessions(
    client: &matty_api::Client,
    user_id: &str,
) -> Result<Vec<matty_api::models::Session>, matty_api::ApiError> {
    let mut sessions = client.sessions(user_id).await?;
    sessions.sort_by_key(|session| std::cmp::Reverse(session.last_activity_at));
    Ok(sessions)
}

/// A team's integrations. A kind the server has off, or the user may not
/// manage, comes back empty; only when every kind fails is it an error.
async fn integrations(
    client: &Client,
    team_id: String,
    created: Option<String>,
) -> Result<Loaded, ApiError> {
    let (hooks, commands, outgoing, bots, apps, connections) = tokio::join!(
        client.incoming_webhooks(&team_id),
        client.custom_commands(&team_id),
        client.outgoing_webhooks(&team_id),
        client.bots(),
        client.oauth_apps(),
        client.outgoing_oauth_connections(&team_id)
    );
    let hooks = match (hooks, &commands, &outgoing, &bots, &apps, &connections) {
        (Err(error), Err(_), Err(_), Err(_), Err(_), Err(_)) => return Err(error),
        (hooks, ..) => hooks.unwrap_or_default(),
    };
    Ok(Loaded::Integrations {
        team_id,
        hooks,
        commands: commands.unwrap_or_default(),
        outgoing: outgoing.unwrap_or_default(),
        bots: bots.unwrap_or_default(),
        apps: apps.unwrap_or_default(),
        connections: connections.unwrap_or_default(),
        created,
        secret: None,
        validated: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_are_needed_until_accepted_and_again_once_too_old() {
        use matty_api::models::{TermsOfService, UserTermsOfService};
        let day = 86_400_000;
        let terms = TermsOfService {
            id: "t2".into(),
            text: "Be kind.".into(),
        };
        let accepted = |id: &str, at: i64| UserTermsOfService {
            terms_of_service_id: id.into(),
            create_at: at,
        };
        assert!(terms_needed(&terms, None, 0, 10 * day));
        // An admin edited the terms since.
        assert!(terms_needed(
            &terms,
            Some(&accepted("t1", 9 * day)),
            0,
            10 * day
        ));
        assert!(!terms_needed(
            &terms,
            Some(&accepted("t2", day)),
            0,
            400 * day
        ));
        assert!(!terms_needed(
            &terms,
            Some(&accepted("t2", day)),
            30,
            20 * day
        ));
        assert!(terms_needed(
            &terms,
            Some(&accepted("t2", day)),
            30,
            40 * day
        ));
        // No terms written yet.
        assert!(!terms_needed(&TermsOfService::default(), None, 0, day));
    }

    fn draft(message: &str) -> Draft {
        Draft {
            channel_id: "c1".into(),
            root_id: "r1".into(),
            message: message.into(),
            ..Draft::default()
        }
    }

    #[test]
    fn command_paths_are_on_the_server() {
        let base = "https://chat.example.com/mm/";
        assert_eq!(
            on_server(base, "/team/channels/town-square"),
            "https://chat.example.com/mm/team/channels/town-square"
        );
        assert_eq!(
            on_server(base, "https://example.org/x"),
            "https://example.org/x"
        );
        assert_eq!(on_server(base, ""), "");
    }

    #[test]
    fn listed_commands_suggest_names() {
        let command = |trigger: &str, auto_complete: bool| matty_api::models::SlashCommand {
            trigger: trigger.into(),
            auto_complete,
            auto_complete_desc: format!("{trigger} it"),
            ..Default::default()
        };
        let commands = [
            command("shrug", true),
            command("shortcuts", true),
            command("secret", false),
            command("me", true),
        ];
        let names: Vec<String> = command_names(&commands, "Sh")
            .into_iter()
            .map(|found| found.complete)
            .collect();
        assert_eq!(names, ["shortcuts", "shrug"]);
    }

    #[test]
    fn drafts_stay_local_unless_the_server_syncs_them() {
        assert!(draft_write(false, draft("hi")).is_none());
        assert!(draft_write(false, draft("")).is_none());
        assert!(matches!(
            draft_write(true, draft("hi")),
            Some(Write::SaveDraft(saved)) if saved.message == "hi"
        ));
        assert!(matches!(
            draft_write(true, draft("")),
            Some(Write::DeleteDraft { channel_id, root_id }) if channel_id == "c1" && root_id == "r1"
        ));
        let with_file = Draft {
            file_ids: vec!["f1".into()],
            ..draft("")
        };
        assert!(matches!(
            draft_write(true, with_file),
            Some(Write::SaveDraft(_))
        ));
    }
}
