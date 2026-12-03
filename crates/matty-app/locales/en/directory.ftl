## Browse channels, New message, Create channel and Add members (directory.rs)

directory-cancel = Cancel
directory-search-channels = Search channels
directory-search-people = Search people
directory-nobody-matches = Nobody matches “{ $query }”

browse-title = Browse channels
browse-description = { $count ->
        [one] { $count } public channel in { $team }
       *[other] { $count } public channels in { $team }
    }
browse-description-archived = { $count ->
        [one] { $count } archived channel in { $team }
       *[other] { $count } archived channels in { $team }
    }
browse-description-private = { $count ->
        [one] { $count } private channel you're in on { $team }
       *[other] { $count } private channels you're in on { $team }
    }
browse-members = { $count ->
        [one] { $count } member
       *[other] { $count } members
    }
browse-view = View
browse-join = Join
browse-open-channel = Open { $channel }
browse-join-channel = Join { $channel }
browse-no-match = No channels match “{ $query }”

new-message-title = New message
new-message-description = Pick someone to message, or tick up to 7 people for a group message.
new-message-person = Message { $name }
new-message-add-to-group = Add { $name } to the group
new-message-group-hint = Tick people to start a group message.
new-message-group-room = { $count } more can join.
new-message-group-full = The group is full.
new-message-go = { $count ->
        [0] Go
        [one] Message 1 person
       *[other] Message { $count } people
    }

create-channel-title = Create channel
create-channel-description = Channels are where the team talks about one thing.
create-channel-name = Name
create-channel-name-hint = The channel's URL follows the name.
create-channel-url-needed = Give it a URL of letters or numbers.
create-channel-url = URL: { $url }
create-channel-url-edit = Edit
create-channel-purpose = Purpose
create-channel-purpose-placeholder = What is this channel for?
create-channel-purpose-hint = Optional. Shown in Browse channels and the empty state.
create-channel-visibility = Visibility
create-channel-public = Public: anyone in the team can find and join it
create-channel-private = Private: only people you add can see it
create-channel-create = Create

add-members-title = Add members
add-members-already-in = Already in channel
# Read for the greyed-out box of someone already in the channel.
add-members-already-in-label = { $name } is already in the channel
add-members-description = They join #{ $channel } and see its history.
add-members-loading = Loading…
add-members-everyone-here = Everyone on the team is already here
add-members-description-synced = #{ $channel } follows its linked groups, so only their members can join.
add-members-everyone-in-groups = Everyone in the linked groups is already here
add-members-invite-to-team = Invite them to the team
invite-title = Invite people to { $team }
invite-description = They join { $team } and can find its public channels.
invite-everyone-here = Everyone on the server is already on this team
invite-description-synced = { $team } follows its linked groups, so only their members can join.
invite-everyone-in-groups = Everyone in the linked groups is already on this team
invite-emails-label = Invite by email
invite-emails-placeholder = ada@example.com, sam@example.com
invite-emails-hint = Separate addresses with commas. Each gets an email with a link to join.
invite-copy-link = Copy invite link
invite-link-copied = Invite link copied
invite-as = Invite as
invite-as-member = Member
invite-as-guest = Guest
invite-guest-description = Guests see only the channels you pick, and can't browse the rest of the team.
invite-guest-search-channels = Search channels
invite-guest-no-channels = You're in no channels to add guests to
invite-guest-no-channel-matches = No channels match “{ $query }”
invite-guest-emails-label = Guest emails
invite-guest-emails-hint = Separate addresses with commas. Each gets an email with a link to join the channels ticked above.
invite-guest-message-set = Set a custom message
invite-guest-message-label = Custom message
invite-guest-message-placeholder = Words for the guests, sent with their invite
invite-guest-send = { $count ->
        [0] Invite as guests
        [one] Invite { $count } guest
       *[other] Invite { $count } guests
    }
invite-send = { $count ->
        [0] Invite
        [one] Invite { $count }
       *[other] Invite { $count }
    }
add-members-add = { $count ->
        [0] Add
        [one] Add { $count } person
       *[other] Add { $count } people
    }
browse-filter = Show
browse-filter-public = Public
browse-filter-private = Private
browse-filter-archived = Archived
browse-hide-joined = Hide joined channels
browse-joined = Joined
browse-all-joined = You're in every channel here.
browse-none = No channels here.

## After Invite people (#1347): what went out, and what didn't and why.
invite-sent = { $count ->
        [one] Invite sent
       *[other] { $count } invites sent
    }
invite-not-sent = { $count ->
        [one] Invite not sent
       *[other] { $count } invites not sent
    }
invite-partly-sent = { $sent } sent, { $count } not sent
# Someone the server turned down whose name Matty doesn't know.
invite-someone = Someone
