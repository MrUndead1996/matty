## The right pane (right_pane.rs): threads, search, channel info and
## the saved, pinned, mentions and unreads listings.

pane-thread = Thread
pane-channel-info = Channel info
pane-files = Files
# The stand-in for a thread root the server no longer has.
pane-root-gone = Part of this thread has been deleted due to a data retention policy. You can no longer reply to this thread.
# In place of the reply box under that stand-in.
pane-root-gone-closed = You can no longer reply to this thread.
pane-pinned = Pinned messages
pane-saved = Saved messages
pane-mentions = Recent mentions
pane-unreads = Unreads
pane-search = Search
pane-profile = Profile

pane-open-in-window = Open in new window
pane-expand = Expand
pane-collapse = Collapse
pane-close = Close
pane-download = Download
pane-message-actions = Message actions
pane-jump = Jump
pane-loading = Loading…

## The thread

pane-reply-placeholder = Reply…
pane-reply = Reply
pane-attach = Attach files
pane-emoji = Emoji
pane-drop = Files go into your reply.
pane-replies = { $count ->
        [one] { $count } reply
       *[other] { $count } replies
    }
pane-following = Following
pane-follow = Follow
pane-older-offline = Older replies load when you're back online.
pane-older-failed = Couldn't load older replies.
pane-older-retry = Retry
pane-older-loading = Loading older replies
pane-older-loading-text = Loading older replies…
pane-no-thread = No thread open
pane-no-thread-detail = Hover a message and choose Reply in thread to follow it here.
pane-discard-place = the channel

## A message's menu and hover toolbar

pane-add-reaction-menu = Add reaction…
pane-copy-text = Copy text
pane-copy-markdown = Copy as Markdown
pane-dismiss = Dismiss message
pane-forward = Forward…
pane-mark-unread = Mark as unread
pane-remind = Remind me
pane-save = Save
pane-unsave = Unsave
pane-pin = Pin to channel
pane-unpin = Unpin from channel
pane-copy-link = Copy link
pane-retry = Retry
pane-edit = Edit
pane-delete = Delete…

## Search

pane-search-placeholder = Search messages
pane-back = Back
pane-back-search = Back to search results
pane-back-saved = Back to saved messages
pane-back-pinned = Back to pinned messages
pane-back-mentions = Back to recent mentions
pane-back-files = Back to channel files
pane-search-empty = Search messages
pane-search-empty-detail = Words, “exact phrases”, from:someone, in:channel, on:, before: or after: a date, -word to leave a word out, -from: or -in: to leave a person or channel out, and depl* for words that start with depl.
pane-search-hint = from:name  in:channel  on:date  -word  “exact phrase”
pane-searching = Searching for “{ $query }”…
pane-search-count = { $count ->
        [one] { $count } result for “{ $query }”
       *[other] { $count } results for “{ $query }”
    }
pane-search-nothing = Nothing matched
pane-search-nothing-detail = Try fewer words, or narrow with from: and in:.
pane-search-results = Search results
pane-search-messages-tab = Messages ({ $count }{ $more })
pane-search-files-tab = Files ({ $count })
pane-search-suggestion = Search { $query }
pane-search-more = Show more results
pane-search-scope = Search in
pane-search-this-team = This team
pane-search-all-teams = All teams
pane-search-loading-more = Loading more…
pane-recent-searches = Recent searches
pane-recent-clear = Clear
pane-recent-again = Search again for { $query }
pane-today = Today
pane-yesterday = Yesterday
pane-weekday-monday = Monday
pane-weekday-tuesday = Tuesday
pane-weekday-wednesday = Wednesday
pane-weekday-thursday = Thursday
pane-weekday-friday = Friday
pane-weekday-saturday = Saturday
pane-weekday-sunday = Sunday

## Files, pinned, saved, mentions and unreads

pane-files-empty = No files yet
pane-files-empty-detail = Files shared in this channel show up here.
pane-file-kind = File type
pane-file-kind-none = No files of this type.
pane-file-kind-all = All file types
pane-file-kind-documents = Documents
pane-file-kind-spreadsheets = Spreadsheets
pane-file-kind-presentations = Presentations
pane-file-kind-code = Code
pane-file-kind-images = Images
pane-file-kind-audio = Audio
pane-file-kind-video = Video
pane-pinned-empty = Nothing pinned yet
pane-pinned-empty-detail = Pin a message from its More menu to keep it here for everyone.
pane-saved-empty = Nothing saved yet
pane-saved-empty-detail = Save a message from its hover toolbar to find it here later.
pane-mentions-empty = No mentions yet
pane-mentions-empty-detail = Messages that mention you or your keywords show up here.
pane-mentions-filtered-empty = No matching mentions
pane-mentions-filtered-empty-detail = Try another date or mention type.
pane-mentions-date = Date
pane-mentions-date-any = Any time
pane-mentions-date-today = Today
pane-mentions-date-week = Last 7 days
pane-mentions-type = Mention type
pane-mentions-type-all = All mentions
pane-mentions-type-direct = Directly mentioning you
pane-mentions-type-group = Group mentions
pane-mentions-type-keyword = Keywords
pane-unreads-empty = You're all caught up
pane-unreads-empty-detail = Unread messages from every channel in the team show up here.

## Channel info

pane-favorite = Favorite
pane-favorited = Favorited
pane-mute = Mute
pane-muted = Muted
pane-pinned-count = { $count } pinned
pane-files-count = { $count ->
    [one] 1 file
   *[other] { $count } files
}
pane-channel-id = ID: { $id }
pane-channel-handle = Channel handle: { $handle }
pane-archived = This channel is archived.
pane-add-purpose = Add a channel purpose
pane-add-header = Add a channel header
pane-rename-channel = Rename channel
pane-edit-purpose = Edit channel purpose
pane-edit-header = Edit channel header
pane-leave = Leave
pane-notifications = Notifications
pane-leave-channel = Leave channel
pane-members = Members · { $count }
pane-add-members = Add members
pane-add = Add
pane-all-members = Show all { $count } members
pane-search-members = Search members
pane-guests-only-removable = Everyone on the team is in this channel, so you can only remove guests.
pane-channel-admins = Channel admins
pane-channel-members = Members
pane-make-admin = Make channel admin
pane-remove-admin = Remove channel admin
pane-remove-member = Remove from channel
pane-admin = Admin
pane-member = Member
pane-manage = Manage
pane-manage-done = Done
pane-leave-this-channel = this channel
pane-leave-title = Leave { $name }?
pane-leave-description = You stop receiving its messages and it leaves your sidebar. You can join again later.
pane-leave-cancel = Cancel

## Edit history (#963)

pane-edit-history = Edit history
pane-current-version = Current version
pane-earlier-version = Earlier version
pane-restore = Restore
