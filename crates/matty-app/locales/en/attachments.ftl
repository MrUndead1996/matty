## File uploads and downloads (attachments.rs)

# A file's kind when its name has no extension.
attachments-file = File
attachments-queued = Queued
attachments-too-big-one = { $name } is { $size }. Files must be under { $limit }.
attachments-too-big-many = { $count } files were not added. Files must be under { $limit }.
attachments-too-many-one = { $name } was not added: a message can carry { $max } files.
attachments-empty-one = { $name } is empty. It was added anyway.
attachments-empty-many = { $count } of the files are empty. They were added anyway.
attachments-too-many-many = { $count } files were not added: a message can carry { $max } files.
attachments-off = This server doesn't allow files in messages.
attachments-pasted-name = Image Pasted at { $when }
attachments-upload-failed = Not sent: an upload failed. Retry it or remove it, then send.
attachments-downloading-percent = Downloading… { $percent }%
attachments-downloading-size = Downloading… { $size }
attachments-downloaded = Downloaded · { $meta }
attachments-download-failed = Download failed · Click to retry
# An image attachment that would not load; $meta is "PNG · 1.2 MB".
attachments-image-unavailable = Image didn't load · { $meta }
attachments-waiting = Waiting for uploads
attachments-sends-when-done = Sends when the uploads finish…
attachments-queued-offline = Queued: files upload when you're back online. You can send now.
# The drop overlay: a channel by its handle, or a conversation by its name.
attachments-drop-channel = Drop to upload to #{ $channel }
attachments-drop-conversation = Drop to upload to { $channel }

## The header's Downloads list (chrome.rs)

chrome-downloads = Downloads
chrome-downloads-clear = Clear all
chrome-downloads-saved = In { $folder }
chrome-downloads-failed = Download failed
# The folder button's accessible name on one download.
chrome-downloads-show = Show { $name } in its folder
chrome-downloads-show-tip = Show in folder
