## Message priority and acknowledgements (priority.rs)

priority-standard = Standard
priority-important = Important
priority-urgent = Urgent
priority-heading = Message priority
priority-request-ack = Request acknowledgement
priority-send-persistent = Send persistent notifications
# Parts of the composer's priority tag, joined with " · ".
priority-ack-requested = Acknowledgement requested
priority-persistent = Persistent notifications
# Stands in for the viewer's own name among who acknowledged.
priority-you = You
# The avatars of who acknowledged.
priority-acked-by = Acknowledged by
priority-acknowledge = Acknowledge
priority-acknowledged = Acknowledged
priority-acknowledge-tip = Let the author know you saw this
priority-remove-ack = Remove acknowledgement

## Before an urgent post with persistent notifications goes (as the web app)

persistent-confirm-title = Send persistent notifications?
persistent-confirm-description = { $count ->
        [one] Mentioned recipients will be notified every minute until they've acknowledged the message.
       *[other] Mentioned recipients will be notified every { $count } minutes until they've acknowledged the message.
    }
persistent-confirm-person = { $count ->
        [one] { $person } will be notified every minute until they've acknowledged the message.
       *[other] { $person } will be notified every { $count } minutes until they've acknowledged the message.
    }
persistent-channel-wide = { $mention } can't be used with persistent notifications
persistent-too-few-title = Recipients must be @mentioned
persistent-too-few-description = There are no recipients mentioned in your message. Mention someone to send persistent notifications.
persistent-too-many-title = Too many recipients
persistent-too-many-description = You can send persistent notifications to at most { $max } recipients, and your message mentions { $count }. Change who you've mentioned before you send.
persistent-send = Send
persistent-got-it = Got it
