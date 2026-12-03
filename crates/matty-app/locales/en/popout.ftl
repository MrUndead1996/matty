## Pop-out windows (popout.rs) and the notices they share with the main
## window

popout-you = You
popout-thread = Thread
popout-thread-in = Thread in { $place }

notice-link-copied = Link copied
notice-link-failed = Couldn't copy the link. Try again once you're connected.
notice-integration-refused = The integration couldn't take that: { $error }
# An integration dialog's empty date field, its empty date and time field, and its empty
# multiple-choice field.
dialog-date-placeholder = Select a date
dialog-datetime-placeholder = Select a date and time
dialog-multiselect-placeholder = Choose one or more
# Under an optional single-choice field in an integration dialog, once something is picked.
dialog-radio-clear = Clear selection
notice-reminder-30-minutes = Reminder set for 30 minutes from now
notice-reminder-1-hour = Reminder set for 1 hour from now
notice-reminder-2-hours = Reminder set for 2 hours from now
notice-reminder-tomorrow = Reminder set for tomorrow at 9:00
notice-reminder-at = { $day ->
    [today] Reminder set for today at { $time }
    [tomorrow] Reminder set for tomorrow at { $time }
   *[other] Reminder set for { $date } at { $time }
}
