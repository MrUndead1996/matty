## Profile card and editor (profile.rs, profile_editor.rs)

profile-local-time = { $time } local time
# The profile card's local time when their clock differs from yours.
profile-local-time-apart = { $time } local time ({ $apart })
profile-time-ahead = { $hours } hr ahead
profile-time-behind = { $hours } hr behind
profile-last-online-minutes = Last online { $minutes } min ago
profile-last-online-hours = Last online { $hours } hr ago
profile-last-online-yesterday = Last online yesterday
profile-last-online-date = Last online { $date }
profile-email-send = Email { $email }
profile-message = Message
profile-mention = Mention
profile-message-yourself = Send yourself a message
# On your own card when you have no custom status.
profile-set-status = Set a status
# The profile card's accessible name.
profile-card-label = { $name }'s profile
profile-view = View profile
# Picks a channel for the person on the card to join.
profile-add-to-channel = Add to channel
profile-role-system-admin = System Admin
profile-role-team-admin = Team Admin
profile-role-channel-admin = Channel Admin
profile-position = Position
profile-time-zone = Time zone
profile-edit-title = Edit profile
profile-edit-hint = People see these on your messages and profile card.
profile-first-name = First name
profile-last-name = Last name
profile-nickname = Nickname
profile-position-hint = Your job title, such as Product designer.
profile-username = Username
profile-username-hint = Others mention you with @ and this name.
profile-username-length = Use 3 to 22 characters.
profile-username-start = Start with a lowercase letter.
profile-username-characters = Use lowercase letters, digits, '.', '-' or '_'.
profile-email = Email
profile-email-hint = Where notifications and password resets go.
# The email of someone who signs in through GitLab, LDAP or another service.
profile-email-sso = You sign in through { $service }, so your email can't be changed here. Email notifications go to this address.
profile-email-confirm = Confirm the change with your current password.
profile-email-invalid = Enter an email address, such as ada@example.com.
profile-current-password = Current password
profile-picture = Your picture
profile-picture-prompt = Choose picture
profile-picture-upload = Upload picture…
profile-picture-remove = Remove
profile-picture-hint = JPEG, PNG, GIF or BMP.
profile-picture-type = Choose a JPEG, PNG, GIF or BMP image.
profile-picture-unreadable = Couldn't read that file.
# Under a profile field an AD/LDAP, SAML or OAuth sign-in keeps in sync.
profile-handled-externally = Your sign-in service manages this. Change it there.
profile-cancel = Cancel
profile-save = Save
profile-save-failed = Couldn't save your profile: { $error }
# The card a webhook post's name opens, naming who made the integration.
webhook-made-by = This post was created by an integration from @{ $username }
