# Scheduled messages: the composer's schedule menu and dialog, and the
# Scheduled tab of the Drafts view.

schedule-message = Schedule message
schedule-preset-tomorrow = Tomorrow at { $time }
schedule-preset-monday = Monday at { $time }
# Offered on a Monday, for the Monday a week away.
schedule-preset-next-monday = Next Monday at { $time }
# Heads the last custom time picked, offered again while it is ahead.
schedule-recent = Recently used custom time
# Under Tomorrow in a direct message: that time where the other person is.
schedule-teammate-time = { $time } { $user }’s time
schedule-custom-time = Custom time…
# $day is today, tomorrow or other; $date is set for other.
schedule-when = { $day ->
    [today] Today at { $time }
    [tomorrow] Tomorrow at { $time }
   *[other] { $date } at { $time }
}
schedule-edit-title = Edit scheduled message
schedule-description = It posts at the time you pick, in your time zone, even while Matty is closed.
schedule-posts-at = Posts at
schedule-time-passed = Pick a time that is still ahead.
schedule-cancel = Cancel
schedule-save = Save
schedule-confirm = Schedule

scheduled-in-channel = { $count ->
    [one] { $count } scheduled message in this channel.
   *[other] { $count } scheduled messages in this channel.
}
scheduled-in-thread = { $count ->
    [one] { $count } scheduled message in this thread.
   *[other] { $count } scheduled messages in this thread.
}
scheduled-one = { $day ->
    [today] Message scheduled for today at { $time }.
    [tomorrow] Message scheduled for tomorrow at { $time }.
   *[other] Message scheduled for { $date } at { $time }.
}
scheduled-see-all = See all
scheduled-send-at = { $day ->
    [today] Send today at { $time }
    [tomorrow] Send tomorrow at { $time }
   *[other] Send on { $date } at { $time }
}
scheduled-failed = Could not send
# Why the server could not post it, as Mattermost names it.
scheduled-error-archived = Channel archived
scheduled-error-removed = Channel removed
scheduled-error-user-deleted = User deleted
scheduled-error-permission = Missing permission
scheduled-error-not-member = Not in channel
scheduled-error-thread-deleted = Thread deleted
scheduled-error-unable = Unable to send
scheduled-error-invalid = Invalid post
scheduled-delete = Delete
scheduled-open = Open
scheduled-copy = Copy text
scheduled-edit = Edit
scheduled-send-now = Send now
scheduled-empty-title = No scheduled messages
scheduled-empty-body = Schedule a message from the arrow beside Send, and it waits here until it posts.

# "Remind me → Custom…" on a message reuses the schedule dialog.
remind-title = Set a reminder
remind-description = Matty brings this message back at the time you pick, in your time zone.
remind-at = Remind at
remind-confirm = Set reminder
scheduled-delete-title = Delete scheduled post
scheduled-delete-text = Are you sure you want to delete this scheduled post to { $name }?
scheduled-delete-confirm = Yes, delete
scheduled-send-title = Send message now
scheduled-send-text = Are you sure you want to send this message to { $name }?
scheduled-send-confirm = Yes, send now
