## Threads view (threads.rs)

threads-title = Threads
threads-filter = Show
threads-filter-all = All
threads-filter-unread = Unread
threads-filter-unread-count = Unread { $count }
threads-mark-all-read = Mark all as read
threads-options = Thread options
threads-open-in-channel = Open in channel
threads-open-in-window = Open in new window
threads-copy-link = Copy link
threads-mark-read = Mark as read
threads-mark-unread = Mark as unread
threads-save = Save
threads-unsave = Remove from saved
threads-unfollow = Unfollow thread
threads-more-failed = Couldn't load more threads.
threads-retry = Retry
threads-loading-more = Loading more threads
threads-loading-more-text = Loading more threads…
threads-in-channel = in { $channel }
threads-replies = { $count ->
    [one] 1 reply
   *[other] { $count } replies
}
threads-new-replies = { $count ->
    [one] 1 new reply
   *[other] { $count } new replies
}
# A thread row's accessible name.
threads-row-label = { $mentions ->
    [0] { $author }, { $replies }, in { $channel }
    [one] { $author }, { $replies }, 1 mention, in { $channel }
   *[other] { $author }, { $replies }, { $mentions } mentions, in { $channel }
}
threads-empty-unread = No unread threads
threads-empty-unread-hint = You are caught up. New replies will show here.
threads-empty = No followed threads
threads-empty-hint = Reply in a thread, or choose Follow on one, and it shows up here.
threads-pick = Pick a thread to read it
threads-pick-hint = Nothing is marked read until you open it.
threads-catch-up = Catch up on your threads
threads-catch-up-hint = { $count ->
    [one] You have 1 thread with unread replies.
   *[other] You have { $count } threads with unread replies.
}
threads-show-unread = Show unread threads
threads-end = That's the end of the list
threads-end-hint = Looking for older conversations? Search with { $keys }.
threads-end-search = Looking for older conversations? Try searching.
# When a thread's newest reply came, as the list says it.
threads-ago-now = now
threads-ago-minutes = { $count ->
    [one] 1 minute ago
   *[other] { $count } minutes ago
}
threads-ago-hours = { $count ->
    [one] 1 hour ago
   *[other] { $count } hours ago
}
threads-ago-days = { $count ->
    [one] yesterday
   *[other] { $count } days ago
}
threads-ago-weeks = { $count ->
    [one] last week
   *[other] { $count } weeks ago
}
threads-ago-months = { $count ->
    [one] last month
   *[other] { $count } months ago
}
threads-ago-years = { $count ->
    [one] last year
   *[other] { $count } years ago
}
