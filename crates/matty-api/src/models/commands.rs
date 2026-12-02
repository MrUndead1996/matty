//! Slash commands (#210): the commands a team offers, the server's
//! suggestions for what the user is typing, and what running one answers.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::null_as_default;

/// A slash command: one of the server's own, a plugin's, or an
/// integration's, as `teams/{team_id}/commands/autocomplete` and
/// `commands?team_id=` list them.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct SlashCommand {
    /// Empty for the server's own commands.
    pub id: String,
    /// Empty for the server's own commands.
    pub team_id: String,
    /// What follows the `/`, such as `shrug`.
    pub trigger: String,
    /// Whether autocomplete offers it.
    pub auto_complete: bool,
    /// What it does, for the autocomplete row.
    pub auto_complete_desc: String,
    /// Its arguments, such as `[message]`.
    pub auto_complete_hint: String,
    /// The integration's name for it.
    pub display_name: String,
    /// The integration's description.
    pub description: String,
    /// Set when a plugin registered it.
    pub plugin_id: String,
    /// Set when it was deleted.
    pub delete_at: i64,
}

/// A custom slash command as its owner sees it (#1071): what it calls,
/// and the token the server sends with each call.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct CustomCommand {
    /// Server id.
    pub id: String,
    /// Team the item belongs to.
    pub team_id: String,
    /// What follows the slash.
    pub trigger: String,
    /// Where the server sends the command.
    #[serde(deserialize_with = "null_as_default")]
    pub url: String,
    /// `P` (POST) or `G` (GET).
    #[serde(deserialize_with = "null_as_default")]
    pub method: String,
    /// Name shown in lists.
    #[serde(deserialize_with = "null_as_default")]
    pub display_name: String,
    /// What it is for.
    #[serde(deserialize_with = "null_as_default")]
    pub description: String,
    /// Listed in the slash menu.
    pub auto_complete: bool,
    /// Slash menu description.
    #[serde(deserialize_with = "null_as_default")]
    pub auto_complete_desc: String,
    /// Slash menu argument hint.
    #[serde(deserialize_with = "null_as_default")]
    pub auto_complete_hint: String,
    /// Sent with each call so the integration knows it is the server.
    #[serde(deserialize_with = "null_as_default")]
    pub token: String,
    /// Who made it.
    #[serde(deserialize_with = "null_as_default")]
    pub creator_id: String,
    /// Created, in epoch milliseconds.
    pub create_at: i64,
    /// Deleted, in epoch milliseconds, or 0.
    pub delete_at: i64,
}

/// An incoming webhook (#1071): posts sent to its URL land in its channel.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct IncomingWebhook {
    /// Server id.
    pub id: String,
    /// Channel the posts land in.
    pub channel_id: String,
    /// Team the item belongs to.
    pub team_id: String,
    /// Name shown in lists.
    #[serde(deserialize_with = "null_as_default")]
    pub display_name: String,
    /// What it is for.
    #[serde(deserialize_with = "null_as_default")]
    pub description: String,
    /// Who made it.
    #[serde(deserialize_with = "null_as_default")]
    pub user_id: String,
    /// Created, in epoch milliseconds.
    pub create_at: i64,
    /// Deleted, in epoch milliseconds, or 0.
    pub delete_at: i64,
}

/// An outgoing webhook (#1073): posts in its channel, or anywhere in its
/// team, that start with a trigger word are sent to its URLs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct OutgoingWebhook {
    /// Server id.
    pub id: String,
    /// Sent with each call so the integration knows it is the server.
    #[serde(deserialize_with = "null_as_default")]
    pub token: String,
    /// Who made it.
    #[serde(deserialize_with = "null_as_default")]
    pub creator_id: String,
    /// Only posts in this channel trigger it; empty for any channel.
    #[serde(deserialize_with = "null_as_default")]
    pub channel_id: String,
    /// Team the item belongs to.
    pub team_id: String,
    /// Words a post starts with to trigger it.
    #[serde(deserialize_with = "null_as_default")]
    pub trigger_words: Vec<String>,
    /// 0: the first word is a trigger word; 1: it starts with one.
    pub trigger_when: i32,
    /// Where posts are sent.
    #[serde(deserialize_with = "null_as_default")]
    pub callback_urls: Vec<String>,
    /// Name shown in lists.
    #[serde(deserialize_with = "null_as_default")]
    pub display_name: String,
    /// What it is for.
    #[serde(deserialize_with = "null_as_default")]
    pub description: String,
    /// `application/x-www-form-urlencoded` or `application/json`.
    #[serde(deserialize_with = "null_as_default")]
    pub content_type: String,
    /// Created, in epoch milliseconds.
    pub create_at: i64,
    /// Deleted, in epoch milliseconds, or 0.
    pub delete_at: i64,
}

/// A bot account (#1075): a user that integrations sign in as.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Bot {
    /// The bot's user id.
    pub user_id: String,
    /// Its `@name`.
    pub username: String,
    /// Name shown in lists.
    #[serde(deserialize_with = "null_as_default")]
    pub display_name: String,
    /// What it is for.
    #[serde(deserialize_with = "null_as_default")]
    pub description: String,
    /// Who made it.
    #[serde(deserialize_with = "null_as_default")]
    pub owner_id: String,
    /// Created, in epoch milliseconds.
    pub create_at: i64,
    /// Disabled, in epoch milliseconds, or 0.
    pub delete_at: i64,
}

/// An OAuth 2.0 application that signs people in with their Mattermost
/// account (`oauth/apps`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct OAuthApp {
    /// Also its client ID.
    pub id: String,
    /// Who made it.
    #[serde(deserialize_with = "null_as_default")]
    pub creator_id: String,
    /// Created, in epoch milliseconds.
    pub create_at: i64,
    /// Its secret; empty where the server keeps it back.
    #[serde(deserialize_with = "null_as_default")]
    pub client_secret: String,
    /// Name shown in lists and on the sign-in prompt.
    #[serde(deserialize_with = "null_as_default")]
    pub name: String,
    /// What it is for.
    #[serde(deserialize_with = "null_as_default")]
    pub description: String,
    /// Its picture's address.
    #[serde(deserialize_with = "null_as_default")]
    pub icon_url: String,
    /// Where the server may send people back to after they sign in.
    #[serde(deserialize_with = "null_as_default")]
    pub callback_urls: Vec<String>,
    /// Its home page.
    #[serde(deserialize_with = "null_as_default")]
    pub homepage: String,
    /// Trusted apps sign people in without asking them first.
    pub is_trusted: bool,
}

/// An outgoing OAuth connection (`oauth/outgoing_connections`): the
/// credentials outgoing webhooks and slash commands use to get a token
/// before they call a URL among its audiences.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct OutgoingOAuthConnection {
    /// Empty for a new one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Who made it.
    #[serde(
        deserialize_with = "null_as_default",
        skip_serializing_if = "String::is_empty"
    )]
    pub creator_id: String,
    /// Created, in epoch milliseconds.
    #[serde(skip_serializing_if = "is_zero")]
    pub create_at: i64,
    /// Last changed, in epoch milliseconds.
    #[serde(skip_serializing_if = "is_zero")]
    pub update_at: i64,
    /// Name shown in lists.
    #[serde(deserialize_with = "null_as_default")]
    pub name: String,
    /// The client ID the token service knows it by.
    #[serde(deserialize_with = "null_as_default")]
    pub client_id: String,
    /// Its secret. The server never sends it back, so an empty one on an
    /// edit keeps the saved secret.
    #[serde(
        deserialize_with = "null_as_default",
        skip_serializing_if = "String::is_empty"
    )]
    pub client_secret: String,
    /// The token service's address.
    #[serde(deserialize_with = "null_as_default")]
    pub oauth_token_url: String,
    /// `client_credentials` or `password`.
    #[serde(deserialize_with = "null_as_default")]
    pub grant_type: String,
    /// The username for the `password` grant.
    #[serde(
        deserialize_with = "null_as_default",
        skip_serializing_if = "String::is_empty"
    )]
    pub credentials_username: String,
    /// The password for the `password` grant; never sent back.
    #[serde(
        deserialize_with = "null_as_default",
        skip_serializing_if = "String::is_empty"
    )]
    pub credentials_password: String,
    /// The URLs whose calls use this connection's token.
    #[serde(deserialize_with = "null_as_default")]
    pub audiences: Vec<String>,
}

/// One row of `teams/{team_id}/commands/autocomplete_suggestions`: a
/// command, a subcommand or an argument value. The server spells these
/// fields with capitals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct CommandSuggestion {
    /// The whole command so far with this suggestion, without the `/`,
    /// such as `jira create`.
    #[serde(rename = "Complete")]
    pub complete: String,
    /// The part this suggestion adds, such as `create`.
    #[serde(rename = "Suggestion")]
    pub suggestion: String,
    /// What comes after it, such as `[issue type]`.
    #[serde(rename = "Hint")]
    pub hint: String,
    /// What it does.
    #[serde(rename = "Description")]
    pub description: String,
    /// An icon as a URL or a data URL; Matty does not draw it.
    #[serde(rename = "IconData")]
    pub icon_data: String,
}

/// The body of `commands/execute`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct ExecuteCommand {
    /// The whole line, starting with `/`, such as `/me waves`.
    pub command: String,
    /// The channel it runs in.
    pub channel_id: String,
    /// The channel's team; empty for a direct or group message.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub team_id: String,
    /// The thread when typed in a reply; empty in the channel.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub root_id: String,
}

/// What `commands/execute` answers.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct CommandResponse {
    /// `ephemeral` (only the user sees the text; the server also sends it
    /// as an `ephemeral_message` event) or `in_channel` (the server posted
    /// it). Empty means `ephemeral`.
    pub response_type: String,
    /// The answer's text.
    pub text: String,
    /// The channel the answer went to, when not the one typed in.
    pub channel_id: String,
    /// A place to go: a URL, or a path on this server such as
    /// `/team/channels/town-square`.
    pub goto_location: String,
    /// Set when the integration opens an interactive dialog; the server
    /// then sends `open_dialog`.
    pub trigger_id: String,
    /// Text only the user sees that the server does not send as an event,
    /// as Apps framework commands answer.
    pub ephemeral_text: String,
    /// Further answers; Matty reads none of them.
    #[serde(deserialize_with = "null_as_default")]
    pub extra_responses: Vec<Value>,
}

impl CommandResponse {
    /// Whether only the user sees the answer.
    pub fn is_ephemeral(&self) -> bool {
        self.response_type.is_empty() || self.response_type == "ephemeral"
    }
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_reads_nulls_and_sends_no_blank_secret() {
        let connection: OutgoingOAuthConnection = serde_json::from_value(serde_json::json!({
            "id": "c1",
            "name": "Build service",
            "client_id": "ci",
            "client_secret": null,
            "credentials_username": null,
            "oauth_token_url": "https://auth.example.com/token",
            "grant_type": "client_credentials",
            "audiences": null,
        }))
        .unwrap();
        assert!(connection.audiences.is_empty());
        let sent = serde_json::to_value(OutgoingOAuthConnection {
            id: String::new(),
            create_at: 0,
            ..connection
        })
        .unwrap();
        for absent in ["id", "client_secret", "credentials_password", "create_at"] {
            assert!(sent.get(absent).is_none(), "{absent} sent");
        }
        assert_eq!(sent["client_id"], "ci");
    }
}
