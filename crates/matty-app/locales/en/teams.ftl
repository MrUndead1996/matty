## The server switcher and team tabs in the sidebar header (teams.rs)

# A team's accessible name and what is unread in it.
teams-team-unread = { $team }, unread messages
teams-team-mentions = { $team }, { $count ->
        [one] { $count } mention
       *[other] { $count } mentions
    }
# The header button: its tooltip, and its name with what waits on other servers.
teams-switch = Switch server
teams-elsewhere-unread = { $server }, unread messages on other servers
teams-elsewhere-mentions = { $server }, { $count ->
        [one] { $count } mention on other servers
       *[other] { $count } mentions on other servers
    }
# The team tabs, the More tab for teams that do not fit, and its menu.
teams-tabs = Teams
teams-more-tab = More
teams-more-label = More teams
teams-join-short = Join another team
# The server menu.
teams-join = Join another team…
teams-join-on = Join a team on { $server }…
teams-add-server = Add a server…
teams-manage = Manage servers…

## Joining and leaving teams (#745)

# The Join a team dialog: the server's open teams, then an invite link.
teams-join-title = Join or create a team
teams-join-description = Teams on { $server } that anyone can join.
teams-join-search = Search teams
teams-join-loading = Loading teams…
teams-join-unavailable = Couldn't load the teams. You can still join with an invite link.
teams-join-none = No other teams on { $server } are open to join. Ask a team admin for an invite link.
teams-join-no-match = No teams match “{ $query }”
teams-join-button = Join
teams-join-team = Join { $team }
teams-invite-label = Have an invite link?
teams-invite-placeholder = Paste an invite link
teams-invite-join = Join
teams-invite-invalid = That isn't an invite link. Invite links end in ?id= and a code.
teams-invite-other-server = That link is for { $host }. Switch to that server, or add it, to join.
# A team's menu: right-click on a tab, or ⋯ in Settings.
teams-options = { $team } options
teams-leave = Leave team…
teams-leave-title = Leave { $team }?
teams-leave-detail = You'll leave all of its channels. To come back, join it again or ask for an invite.
teams-leave-confirm = Leave team
# What the server refused.
teams-join-failed = Couldn't join the team: { $error }
teams-leave-failed = Couldn't leave the team: { $error }

## Invite people (#962)

teams-invite = Invite people…
teams-invite-to = Invite people to { $team }…

## Create a team (#971)

teams-create-label = Start a new team
teams-create-placeholder = Team name
teams-create-button = Create
teams-create-url = Its address: { $url }
teams-create-short = Use at least two letters.
teams-create-failed = Couldn't create the team: { $error }

## Team settings (#987)

teams-settings = Team settings…
team-settings-title = Team settings
team-settings-detail = Everyone on the team sees these.
team-settings-name = Team name
team-settings-name-placeholder = Team name
team-settings-description = Description
team-settings-description-placeholder = What the team is for
team-settings-open = Anyone on the server can join
team-settings-open-detail = The team shows in Join a team for everyone with an account. Off, people need an invite.
team-settings-open-synced = Linked groups add and remove this team's members.
team-settings-icon-upload = Upload icon…
team-settings-icon-remove = Remove
team-settings-icon-prompt = Choose icon
team-settings-icon-hint = A square JPEG, PNG, GIF or BMP image. It changes as soon as you pick it.
team-settings-icon-type = Choose a JPEG, PNG, GIF or BMP image.
team-settings-domains = Allowed email domains
team-settings-domains-placeholder = Any email address
team-settings-domains-detail = Only people with an email address at one of these can join. Separate them with commas, such as example.com, corp.example.com.
team-settings-invite = Invite link
team-settings-loading = Loading…
team-settings-regenerate = Regenerate
team-settings-regenerate-detail = Regenerating stops the old link from working.
team-settings-failed = Couldn't change the team's settings: { $error }
team-settings-regenerate-failed = Couldn't regenerate the invite link: { $error }

## Team members (#988)

teams-view-members = View members
teams-manage-members = Manage members
team-members-title = Members of { $team }
team-members-manage-title = Manage members of { $team }
team-members-count = { $count ->
        [one] { $count } member
       *[other] { $count } members
    }
team-members-make-admin = Make admin
team-members-remove-admin = Remove admin
team-members-remove = Remove { $name } from the team
team-members-close = Close
team-members-failed = Couldn't change the team's members: { $error }
user-group-description = @{ $name } · { $count ->
    [one] 1 member
   *[other] { $count } members
}
user-groups-title = User groups
user-groups-description = Mention everyone in a group at once with its @name.
user-groups-all = All groups
user-groups-mine = My groups
user-groups-search = Search groups
user-groups-members = { $count ->
    [one] 1 member
   *[other] { $count } members
}
user-groups-none = This server has no groups yet.
user-groups-none-mine = You're not in any groups.
user-groups-none-match = No groups match “{ $query }”.
user-groups-create = Create group
user-groups-join = Join
user-groups-leave = Leave
user-groups-join-named = Join { $name }
user-groups-leave-named = Leave { $name }
user-groups-archived = Archived
user-groups-none-archived = No archived groups.
user-groups-restore = Restore
user-groups-restore-named = Restore { $name }
group-editor-create-title = Create a group
group-editor-edit-title = Edit { $name }
group-editor-description = A group lets people mention everyone in it at once.
group-editor-name = Name
group-editor-name-placeholder = Design team
group-editor-handle = Mention
group-editor-handle-placeholder = design-team
group-editor-handle-hint = People mention the group with @{ $handle }.
group-editor-name-empty = Give the group a name.
group-editor-handle-empty = Give the group a mention, like design-team.
group-editor-too-long = Use { $max } characters or fewer.
group-editor-handle-characters = Use lowercase letters, numbers, dots, dashes and underscores.
group-editor-handle-taken = @{ $handle } is already taken.
group-editor-people = { $count ->
    [0] People
    [one] People · 1 picked
   *[other] People · { $count } picked
}
group-editor-nobody = Pick at least one person.
group-editor-archive = Archive group
group-editor-archive-confirm = Confirm archive
group-editor-cancel = Cancel
group-editor-save = Save
group-editor-create = Create group
team-members-edit-group = Edit group
group-create-failed = Couldn't create the group: { $error }
group-change-failed = Couldn't change the group: { $error }
group-editor-archive-hint = Archiving the group stops its @mention from reaching anyone.
add-members-group = Add everyone in { $name }
add-members-group-pick = { $count ->
    [one] Add its 1 member
   *[other] Add its { $count } members
}
add-members-group-finding = Finding its people…

## Integrations (#1071)
teams-integrations = Integrations…
teams-console = System Console
integrations-title = Integrations
integrations-description-text = Incoming webhooks post to a channel from other apps. Outgoing webhooks and slash commands send posts to another app. Bot accounts are users that integrations sign in as. OAuth 2.0 apps sign people in with their Mattermost account, and OAuth connections get webhooks and commands a token for the services they call.
integrations-hooks = Incoming webhooks
integrations-commands = Slash commands
integrations-loading = Loading…
integrations-no-hooks = No incoming webhooks yet.
integrations-no-commands = No custom slash commands yet.
integrations-untitled = Untitled webhook
integrations-channel-unknown = a channel you're not in
integrations-hook-detail = Posts to { $channel }
integrations-hook-detail-described = Posts to { $channel } · { $description }
integrations-delete = Delete
integrations-delete-confirm = Confirm delete
integrations-keep = Keep
integrations-add-hook = Add incoming webhook
integrations-add-hook-text = Anything that sends a post to its URL shows up in the channel.
integrations-add-command = Add slash command
integrations-add-command-text = Typing the command sends it, and what follows it, to your app's URL.
integrations-name = Name
integrations-name-placeholder = Build alerts
integrations-description = Description
integrations-description-placeholder = What it is for
integrations-channel = Channel
integrations-channel-placeholder = Pick a channel
integrations-channel-missing = Pick the channel its posts land in
integrations-trigger = Command
integrations-trigger-placeholder = deploy
integrations-trigger-hint = Typed after a slash, as in /deploy.
integrations-trigger-empty = Type the word that follows the slash
integrations-trigger-slash = Leave out the slash
integrations-trigger-space = Use one word, without spaces
integrations-url = Request URL
integrations-url-placeholder = https://example.com/command
integrations-url-hint = Where the server sends the command.
integrations-url-invalid = Type a URL that starts with http:// or https://
integrations-method = Request method
integrations-autocomplete = List it in the slash command menu
integrations-hint = Argument hint
integrations-hint-placeholder = [service] [version]
integrations-save = Save
integrations-done = Done
integrations-copy = Copy
integrations-copied = Copied
integrations-hook-created = The webhook's URL:
integrations-hook-created-text = Anyone with this URL can post to the channel, so share it only with the app that posts.
integrations-command-created = The command's token:
integrations-command-created-text = The server sends this token with each command, so your app can check it came from Mattermost.
integrations-failed = Couldn't load integrations: { $error }
integrations-outgoing = Outgoing webhooks
integrations-no-outgoing = No outgoing webhooks yet.
integrations-outgoing-detail = In { $channel }, for { $words }
integrations-outgoing-detail-all = Every post in { $channel }
integrations-outgoing-detail-any = Any channel, for { $words }
integrations-add-outgoing = Add outgoing webhook
integrations-add-outgoing-text = Posts that match are sent to your app's URLs, and its answer is posted back.
integrations-outgoing-created-text = The server sends this token with each post, so your app can check it came from Mattermost.
integrations-edit = Edit
integrations-edit-hook = Edit incoming webhook
integrations-edit-outgoing = Edit outgoing webhook
integrations-edit-command = Edit slash command
integrations-any-channel = Any public channel
integrations-words = Trigger words
integrations-words-placeholder = build, deploy
integrations-words-hint = Separate words with commas. Leave empty to send every post in the channel.
integrations-words-needed = Add a trigger word, or pick a channel
integrations-when = Trigger when
integrations-when-first = The first word matches exactly
integrations-when-starts = The first word starts with one
integrations-callbacks = Callback URLs
integrations-callbacks-placeholder = https://example.com/outgoing
integrations-callbacks-hint = Separate URLs with spaces.
integrations-callbacks-empty = Add at least one URL
integrations-content-type = Content type
integrations-outgoing-created = The webhook's token:
integrations-bots = Bot accounts
integrations-no-bots = No bot accounts yet.
integrations-bot-detail = Bot account
integrations-bot-disabled = Disabled
integrations-add-bot = Add bot account
integrations-edit-bot = Edit bot account
integrations-add-bot-text = A bot is an account integrations sign in as. Posts it makes show a BOT tag.
integrations-bot-created = @{ $username } is ready. Create a token so an integration can sign in as it.
integrations-username = Username
integrations-username-placeholder = build-bot
integrations-username-hint = Its @name: 3 to 22 lowercase letters, numbers, dots, dashes or underscores.
integrations-username-invalid = Use 3 to 22 lowercase letters, numbers, dots, dashes or underscores, starting with a letter
integrations-add-token = Create token
integrations-token-text = Anyone with this token can sign in as the bot, so give it only to the integration.
integrations-token-created = The bot's token:
integrations-token-description = Made in Matty for @{ $username }
integrations-disable = Disable
integrations-disable-confirm = Confirm disable
integrations-enable = Enable

## OAuth 2.0 applications

integrations-apps = OAuth apps
integrations-no-apps = No OAuth 2.0 apps yet.
integrations-app-detail = Client ID: { $id }
integrations-app-trusted = { $name } (trusted)
integrations-add-app = Add OAuth 2.0 app
integrations-edit-app = Edit OAuth 2.0 app
integrations-add-app-text = Lets another app sign people in with their Mattermost account.
integrations-app-name = Display name
integrations-app-name-missing = Give the app a name
integrations-homepage = Homepage
integrations-homepage-placeholder = https://example.com
integrations-icon = Icon URL
integrations-icon-placeholder = https://example.com/icon.png
integrations-icon-hint = Optional.
integrations-app-callbacks = Callback URLs
integrations-app-callbacks-hint = Where people return after signing in. Separate URLs with spaces.
integrations-trusted = Trusted
integrations-trusted-hint = Skip asking people to allow the app when they sign in.
integrations-app-made = Client ID: { $id }. The client secret:
integrations-app-made-text = Keep the secret private. Your app needs both the client ID and the secret.
integrations-new-secret = New secret
integrations-new-secret-text = The old secret stops working. Update your app with the new one.
integrations-secret-created = The app's new client secret:

## Outgoing OAuth connections (#1317)

integrations-connections = OAuth connections
integrations-no-connections = No outgoing OAuth connections yet.
integrations-connection-detail = { $url } for { $audiences }
integrations-add-connection = Add OAuth connection
integrations-edit-connection = Edit OAuth connection
integrations-add-connection-text = Outgoing webhooks and slash commands that call one of its audience URLs get a token from this service first.
integrations-connection-name-missing = Give the connection a name
integrations-client-id = Client ID
integrations-client-id-missing = Add the client ID
integrations-client-secret = Client secret
integrations-client-secret-missing = Add the client secret
integrations-keep-secret = Leave empty to keep the saved one.
integrations-token-url = Token URL
integrations-token-url-placeholder = https://example.com/oauth/token
integrations-grant = Grant type
integrations-grant-client = Client credentials
integrations-grant-password = Password
integrations-grant-user = Username
integrations-grant-user-missing = Add the username
integrations-grant-password-label = Password
integrations-grant-password-missing = Add the password
integrations-audiences = Audience URLs
integrations-audiences-placeholder = https://example.com/api
integrations-validate = Validate connection
integrations-validating = Asking the token service…
integrations-validated = The token service gave a token.
integrations-validate-failed = The token service didn't give a token. Check the details.
integrations-audiences-hint = Calls to these URLs use the connection's token. Separate URLs with spaces.
