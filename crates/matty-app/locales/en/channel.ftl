## The channel view (channel.rs): header, transcript, message menus,
## composer and dialogs.

## Reactions

chan-reaction-you = You
chan-reaction-others = { $count ->
        [one] { $count } other
       *[other] { $count } others
    }
chan-reaction-nobody = Nobody
chan-list-and = { $rest } and { $last }
chan-list-separator = {", "}
chan-reacted-with = { $who } reacted with { $emoji }
chan-react-with = React with { $emoji }
chan-reaction-click-add = (click to add)
chan-reaction-click-remove = (click to remove)

## A post's header

chan-only-you = Only visible to you
chan-pinned = Pinned
chan-saved = Saved
chan-edited = Edited
chan-pending-offline = Will send when back online
chan-sending = Sending…
chan-not-sent = Not sent
chan-sent-at = { $date } at { $time }
chan-unsupported = This message type isn't supported yet.
chan-open-in-browser = Open in browser

## Editing and deleting

chan-edit = Edit
chan-discard-menu = Discard…
chan-edit-hint = Enter to save · Escape to cancel
chan-edit-mention-note = Edits don't send notifications, so an @mention here won't notify anyone.
chan-cancel = Cancel
chan-save-edit = Save
chan-delete-description = { $replies ->
        [0] It is removed for everyone in { $place }. This cannot be undone.
        [one] It is removed for everyone in { $place }, along with its reply. This cannot be undone.
       *[other] It is removed for everyone in { $place }, along with its { $replies } replies. This cannot be undone.
    }
chan-discard-label = Discard message
chan-discard-title = Discard this message?
chan-discard-description = It has not been sent, so nobody else has seen it. This cannot be undone.
chan-discard = Discard
chan-delete-label = Delete message
chan-delete-title = Delete this message?
chan-delete = Delete
chan-delete-shared-title = Shared channel
chan-delete-shared-message = This message came from a shared channel in another workspace. Deleting it here won't remove it from the channel in the other workspace.
chan-delete-shared-reply = This reply came from a shared channel in another workspace. Deleting it here won't remove it from the channel in the other workspace.
chan-this-conversation = this conversation
chan-the-channel = the channel
chan-this-channel = this channel

## Reminders

chan-remind-30-minutes = In 30 minutes
chan-remind-1-hour = In 1 hour
chan-remind-2-hours = In 2 hours
chan-remind-tomorrow = Tomorrow at 9:00
chan-remind-custom = Custom…

## A message's menus and hover toolbar

chan-copy-text = Copy text
chan-copy-markdown = Copy as Markdown
chan-dismiss = Dismiss message
chan-forward = Forward…
chan-quote = Quote
chan-move-thread = Move thread…
chan-flag = Quarantine for Review
chan-follow-thread = Follow thread
chan-unfollow-thread = Unfollow thread
# On an unanswered message, as the webapp names it.
chan-follow-message = Follow message
chan-unfollow-message = Unfollow message
chan-mark-unread = Mark as unread
chan-remind = Remind me
chan-save = Save
chan-unsave = Unsave
chan-pin = Pin to channel
chan-unpin = Unpin from channel
chan-copy-link = Copy link
chan-copy-image = Copy image
chan-copy-public-link = Copy public link
chan-public-link-failed = Couldn't get a public link: { $error }
chan-open-link = Open link
chan-copy-link-address = Copy link address
chan-delete-menu = Delete…
chan-reply-in-thread = Reply in thread
chan-thread-window = Open thread in new window
chan-add-reaction-menu = Add reaction…
chan-add-reaction = Add reaction
chan-more-actions = More actions
chan-message-actions = Message actions

## Threads under a post

chan-replies = { $count ->
        [one] { $count } reply
       *[other] { $count } replies
    }
chan-open-thread = Open thread, { $replies }
chan-last-reply = Last reply { $when }
chan-following = Following
chan-follow = Follow
chan-replying-label = Open thread: commented on { $name }'s message: { $excerpt }
chan-replying-before = Commented on
chan-replying-whose = { $name }'s
chan-replying-after = message:

## The transcript

chan-loading-newer = Loading newer messages
chan-loading-newer-text = Loading newer messages…
chan-newer-failed = Couldn't load newer messages.
chan-loading-older = Loading older messages
chan-loading-older-text = Loading older messages…
chan-older-failed = Couldn't load older messages.
chan-retry = Retry
chan-start-of = This is the start of { $name }.
chan-start-of-public = This is the start of { $name }. Any team member can join and read this channel.
chan-start-of-private = This is the start of { $name }. Only invited members can see this private channel.
chan-start-of-off-topic = This is the start of { $name }, a channel for non-work-related conversations.
chan-start-of-default = Welcome to { $name }. Post messages here that you want everyone to see. Everyone becomes a member of this channel when they join the team.
author-tag-bot = BOT
author-tag-guest = GUEST
author-tag-auto-reply = AUTOMATIC REPLY
# Beside a person from another server (Shared Channels), in its tooltip.
author-tag-remote = From trusted organizations
chan-intro-set-header = Set a header
chan-created-public-by = Public channel created by { $name } on { $date }.
chan-created-private-by = Private channel created by { $name } on { $date }.
chan-created-public = Public channel created on { $date }.
chan-created-private = Private channel created on { $date }.
chan-intro-notifications = Notification preferences
chan-new-messages = New messages
chan-download = Download
# In a file's menu on a message with several files: downloads them all.
chan-download-all = Download all { $count } files

## The header

chan-menu = Channel menu
chan-menu-notifications = Notification preferences…
chan-menu-mute-channel = Mute channel
chan-menu-unmute-channel = Unmute channel
chan-menu-mute-conversation = Mute conversation
chan-menu-unmute-conversation = Unmute conversation
chan-menu-header = Edit header…
chan-menu-purpose = Edit purpose…
chan-menu-rename = Rename channel…
chan-menu-banner = Channel banner…
chan-menu-add-members = Add members…
chan-menu-manage-members = Manage members
chan-update-status = Update your status
chan-menu-leave = Leave channel…
chan-menu-convert = Convert to private channel…
chan-menu-archive = Archive channel…
chan-menu-convert-group = Convert to private channel…
chan-menu-convert-public = Convert to public channel…
chan-menu-close-direct = Close direct message
chan-menu-close-group = Close group message
chan-add-members = Add members
chan-notifications = Notification preferences
chan-add-favorite = Add to favorites
chan-remove-favorite = Remove from favorites
chan-apps = Apps
chan-members-tip = Members
chan-members-count = { $count } members
chan-pinned-tip = Pinned messages
chan-files-tip = Channel files
chan-pinned-count = { $count } pinned messages
chan-info = Channel info
chan-header = Channel header
# In the header bar when a channel has none, as in Mattermost.
chan-add-header = Add a channel header
chan-has-guests = Channel has guests
chan-group-has-guests = This group message has guests
chan-swap-panes = Swap panes
chan-close-pane = Close pane
chan-local-time = { $time } local time

## Archive, convert and leave

chan-archive-title = Archive { $name }?
chan-archive-description = Nobody can post in it any more and it leaves everyone's sidebar. Its messages and files stay on the server.
chan-archive = Archive
chan-archived-note = You are viewing an archived channel. New messages can't be posted.
listed-direct-with = Direct Message (with { $name })
listed-thread-in = Thread in { $name }
listed-archived = { $name } (Archived)
listed-another-channel = Another channel
chan-deactivated-note = This person's account is deactivated. New messages can't be sent.
chan-read-only-note = This channel is read-only. Only members with permission can post here.
chan-remote-conversation-note = Your server doesn't allow direct or group messages with people from other servers.
chan-no-shared-team-note = You no longer have any teams in common with this person. New messages can't be posted.
# A shared channel's mark in its header (Shared Channels).
chan-shared = Shared with trusted organizations
chan-unarchive = Unarchive
chan-unarchive-failed = Couldn't unarchive the channel: { $error }
chan-change-failed = Couldn't change the channel: { $error }
chan-privacy-failed = Couldn't change who can see the channel: { $error }
chan-convert-group-failed = Couldn't convert the group message: { $error }
chan-convert-title = Make { $name } private?
chan-convert-description = Only its members will see it, and people join by invitation. Its history and members stay.
chan-convert-public-title = Make { $name } public?
chan-convert-public-description = Anyone on the team can find it in Browse channels and join without an invitation. Its history and members stay.
chan-convert-public = Make public
chan-convert = Make private
chan-leave-label = Leave channel
chan-leave-title = Leave { $name }?
chan-leave-description = You stop receiving its messages and it leaves your sidebar. You can join again later.
chan-leave = Leave

## The composer

chan-placeholder-direct = Message { $name }
chan-placeholder-channel = Message #{ $name }
chan-placeholder-none = Write a message…
chan-emoji = Emoji
chan-attach = Attach files
chan-bold = Bold
chan-italic = Italic
chan-code = Code
chan-show-formatting = Show formatting
chan-hide-formatting = Hide formatting
chan-preview = Preview
chan-mention = Mention someone
chan-send = Send
chan-drop = Files go into the message you are writing.
chan-typing-one = { $name } is typing…
chan-typing-two = { $first } and { $second } are typing…
chan-typing-many = Several people are typing…
# Above a direct message's composer (#1286).
chan-dm-dnd = { $name } is set to Do Not Disturb
# The person has an automatic out of office reply on.
chan-dm-ooo = { $name } is out of office
chan-dm-late = The time for { $name } is { $time }
chan-mention-here = Everyone online here
chan-mention-channel = Everyone in the channel
# Headings in the @ suggestions, as Mattermost groups them.
chan-suggest-members = Channel members
chan-suggest-others = Other members
chan-suggest-groups = Group mentions
chan-suggest-special = Special mentions
chan-suggest-my-channels = My channels
chan-suggest-other-channels = Other channels

## Empty and offline channels

chan-offline-title = You're offline
chan-offline-place-direct = your conversation with { $name }
chan-offline-description = Matty hasn't saved { $place } on this computer yet. Its messages load when you're back online.
chan-start-direct = This is the start of your conversation with { $name }
chan-intro-direct = This is the start of your direct message history with { $name }. Messages and files shared here are not shown to anyone else.
chan-intro-group = This is the start of your group message history with { $name }. Messages and files shared here are not shown to anyone else.
chan-intro-group-all = You're notified of everything in this group message.
chan-intro-group-mentions = You chose to be notified here only when mentioned.
chan-intro-group-none = You chose never to be notified in this group message.
chan-intro-group-muted = This group message is muted, so you aren't notified.
chan-welcome = Welcome to #{ $name }
chan-empty-direct = Messages here stay between the two of you.
chan-empty-group = Messages here stay within this group.
chan-empty-channel = Nothing has been posted yet. Say hello, or set a purpose so people know what belongs here.
chan-no-channel = No channel open
chan-no-channel-detail = Pick a channel or a conversation in the sidebar.
chan-not-connected = Not connected yet
chan-not-connected-detail = Your channels appear here once Matty is connected to a Mattermost server.

## Asking before a channel-wide mention (#960)

chan-wide-label = Notify everyone
chan-wide-title = Notify everyone in this channel?
chan-wide-description = { $count ->
        [one] @all, @channel and @here notify its { $count } member.
       *[other] @all, @channel and @here notify all { $count } members.
    }
chan-wide-description-zones = { $zones ->
        [one] @all, @channel and @here notify all { $count } members, in 1 time zone.
       *[other] @all, @channel and @here notify all { $count } members, in { $zones } time zones.
    }
chan-wide-send = Send
# Before a mention of user groups with more than five people between them.
chan-groups-title = { $count ->
        [one] Notify everyone in { $mention }?
       *[other] Notify everyone in these groups?
    }
chan-groups-description = { $count ->
        [one] { $count } person is in { $mentions }. They get a notification if they're in this channel.
       *[other] { $count } people are in { $mentions }. Each of them in this channel gets a notification.
    }
chan-edit-history = View edit history

## File preview (#1002)

# The image viewer's caption: where the image was shared.
lightbox-shared-in = Shared in #{ $channel }
file-preview-label = File preview
file-preview-detail = A preview of the downloaded file.
file-preview-cut = The first { $lines } lines. The downloaded file has the rest.
file-preview-reveal = Show in folder
file-preview-close = Close
# A Markdown file's preview switches between its text and how it looks.
file-preview-view = Markdown view
file-preview-code = Code
file-preview-rendered = Preview
chan-add-mentioned = Would you like to [add them to the channel]({ $link })? They will have access to all message history.

## Burn-on-read messages (burn.rs)
burn-concealed-title = Burn-on-read message
burn-concealed-subtitle = Message will be deleted { $time } after you view it
burn-concealed-aria = Burn-on-read message from { $author }. Click to reveal content.
burn-view-message = View message
burn-less-than-a-minute = less than 1 min
burn-minutes = { $count ->
    [one] { $count } min
   *[other] { $count } mins
}
burn-deletes-in = Deletes in { $time }
burn-delete-now-hint = Click here to delete immediately
burn-sender-delete = Click to delete message for everyone
burn-confirm-title = Delete Message Now?
burn-confirm-receiver = This message will be permanently deleted for you right away and can't be undone.
burn-confirm-sender = This message will be permanently deleted for all recipients right away. This action can't be undone. Are you sure you want to delete this message?
burn-confirm = Delete Now
burn-reveal-offline = Couldn't reveal the message. Try again once you're connected.
burn-button-title = Burn-on-read
burn-button-hint = Message will be deleted for a recipient { $minutes } minutes after they open it
burn-label-minutes = BURN ON READ ({ $minutes }m)
burn-label-hours = BURN ON READ ({ $hours }h)
burn-label-hours-minutes = BURN ON READ ({ $hours }h { $minutes }m)
