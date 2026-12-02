## Drafts view (drafts.rs)

drafts-title = Drafts
drafts-tabs = Drafts and scheduled messages
drafts-tab-count = Drafts ({ $count })
drafts-scheduled = Scheduled
drafts-scheduled-count = Scheduled ({ $count })
drafts-unsent = { $count ->
    [one] 1 unsent message
   *[other] { $count } unsent messages
}
# Card headings, as Mattermost's Drafts writes them.
drafts-in = In: { $channel }
drafts-thread-in = Thread in: { $channel }
drafts-to = To: { $channel }
drafts-thread-to = Thread to: { $channel }
drafts-delete = Delete
drafts-open = Open
drafts-send = Send
drafts-schedule = Schedule
drafts-empty = No drafts
drafts-empty-hint = Anything you type and leave unsent waits here.
drafts-cancel = Cancel
drafts-delete-title = Delete draft
drafts-delete-text = Are you sure you want to delete this draft to { $name }?
drafts-delete-confirm = Yes, delete
drafts-send-title = Send message now
drafts-send-text = Are you sure you want to send this message to { $name }?
drafts-send-confirm = Yes, send now
