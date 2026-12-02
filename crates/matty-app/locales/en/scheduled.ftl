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
    [one] { $count } scheduled message in this channel
   *[other] { $count } scheduled messages in this channel
}
scheduled-see-all = See all
scheduled-send-at = { $day ->
    [today] Send today at { $time }
    [tomorrow] Send tomorrow at { $time }
   *[other] Send on { $date } at { $time }
}
scheduled-failed = Could not send
scheduled-delete = Delete
scheduled-open = Open
scheduled-edit = Edit
scheduled-send-now = Send now
scheduled-empty-title = No scheduled messages
scheduled-empty-body = Schedule a message from the arrow beside Send, and it waits here until it posts.

# "Remind me → Custom…" on a message reuses the schedule dialog.
remind-title = Set a reminder
remind-description = Matty brings this message back at the time you pick, in your time zone.
remind-at = Remind at
remind-confirm = Set reminder
