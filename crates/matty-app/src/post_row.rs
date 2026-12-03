//! One post row for every pane that shows posts (#684): the channel (and
//! its pop-out) and the thread pane. Each pane implements [`PostHost`] for
//! what a row's controls do there; [`post_message`] builds the row and
//! [`hover_actions`] its toolbar, so the panes can't drift apart again.

use crate::attachments::PostFile;
use std::rc::Rc;

use gpui_icons::LucideIcon;
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, SharedString, Styled as _, WeakEntity, Window, div, prelude::FluentBuilder as _,
};

use crate::channel::{
    Post, PostKind, PostStatus, copy_prefix, message_density, post_editor, post_markers, post_time,
    queued, queued_marker, quick_reaction_buttons, reaction_tooltip,
};
use crate::interactive::{ActionChoice, Menus};
use crate::style;
use crate::t;
use crate::ui::menu::MenuItem;
use crate::ui::{
    attachment::{Attachment, AttachmentStatus},
    button::{Button, ButtonSize, ButtonVariant},
    composer::ComposerState,
    embed::MessageEmbed,
    message::{Message, MessageHighlight, MessageStatus, message_action, message_actions},
    theme::UiTheme,
};

/// What a row's controls do in the pane that shows it.
pub(crate) trait PostHost: Sized + 'static {
    /// The start of the row's element ids: `post` in the channel, `thread`
    /// in the thread pane.
    const PREFIX: &'static str;

    /// Sends a failed post again.
    fn retry_post(&mut self, id: SharedString, cx: &mut Context<Self>);
    /// Deletes a failed post, or dismisses an ephemeral one.
    fn discard_post(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>);
    /// Adds or removes the user's `emoji` on post `id`.
    fn react_to(&mut self, id: SharedString, emoji: SharedString, cx: &mut Context<Self>);
    /// Opens the emoji picker to react to post `id` beside `at`, the
    /// pointer on the button that asked for it, or closes it when it is
    /// already open for `id`.
    fn pick_reaction(
        &mut self,
        id: SharedString,
        at: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    );
    /// Opens the emoji picker for the post being edited, `id`, beside `at`,
    /// or closes it when it is already open for it; a pick goes into the
    /// edit box.
    fn pick_edit_emoji(
        &mut self,
        id: SharedString,
        at: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    );
    /// Whether the user may react to posts here; a moderated channel can
    /// take that away.
    fn may_react(&self) -> bool {
        true
    }
    /// Whether the pane's post menu or a post's reaction picker is open,
    /// which hides the toolbar's tooltips so they don't sit over it.
    fn post_menu_open(&self, cx: &App) -> bool;
    /// Opens the More menu for `post` at `at`.
    fn open_post_menu_at(
        &mut self,
        post: &Post,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Opens a link in a post's text.
    fn open_post_link(&mut self, url: SharedString, cx: &mut Context<Self>);
    /// Opens the right-click menu of post `id` for a link `url` in its
    /// text: [`link_items`] first, then the post's own menu (#757).
    fn open_link_menu(
        &mut self,
        id: SharedString,
        url: SharedString,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Opens or downloads one of a post's files.
    fn open_post_file(&mut self, file: SharedString, cx: &mut Context<Self>);
    /// Copies a public link to one of a post's files.
    fn copy_post_file_link(&mut self, file: SharedString, cx: &mut Context<Self>);
    /// Opens the right-click menu of post `id` for its `file`:
    /// [`file_items`] first, then the post's own menu.
    fn open_file_menu(
        &mut self,
        id: SharedString,
        file: SharedString,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Reveals a burn-on-read post, which starts its countdown.
    fn reveal_post(&mut self, id: SharedString, cx: &mut Context<Self>);
    /// Asks to burn a burn-on-read post now: for the reader, or for
    /// everyone when `mine`.
    fn burn_post_now(&mut self, id: SharedString, mine: bool, cx: &mut Context<Self>);
    /// Opens a post the client can't draw in the browser.
    fn open_in_browser(&mut self, post: SharedString, cx: &mut Context<Self>);
    /// Opens the image viewer at a post's `index`th file image.
    fn open_post_image(
        &mut self,
        post: &Post,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Opens the image viewer at a linked image of a post.
    fn open_linked_post_image(
        &mut self,
        post: &Post,
        url: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Acknowledges a priority post, or takes the acknowledgement back.
    fn acknowledge_post(&mut self, post: SharedString, acknowledged: bool, cx: &mut Context<Self>);
    /// Runs an attachment button or menu choice.
    fn run_post_action(&mut self, choice: ActionChoice, cx: &mut Context<Self>);
    /// Shows a quoted post in its channel.
    fn jump_to_post(&mut self, channel: SharedString, post: SharedString, cx: &mut Context<Self>);
    /// Takes the link preview off the user's own post `post`.
    fn remove_link_preview(&mut self, post: SharedString, cx: &mut Context<Self>);
    /// Collapses or expands a post's link previews.
    fn collapse_post_previews(
        &mut self,
        post: SharedString,
        collapsed: bool,
        cx: &mut Context<Self>,
    );
    /// Leaves the inline editor without saving.
    fn cancel_post_edit(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Saves the inline editor's text.
    fn save_post_edit(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>);
    /// Takes `file` off the post being edited; it goes when the edit is
    /// saved, as in Mattermost's edit box. A file the edit added is
    /// dropped and stops uploading.
    fn remove_edit_file(&mut self, file: SharedString, cx: &mut Context<Self>);
    /// Opens the edit history of the user's post `id`.
    fn open_edit_history(&mut self, id: SharedString, cx: &mut Context<Self>);
    /// Opens the file picker to add files to the post being edited.
    fn attach_edit_files(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Uploads a file added to the edit box again after it failed.
    fn retry_edit_upload(&mut self, file: SharedString, cx: &mut Context<Self>);
}

/// The ids of the post's files an edit keeps, when it removed or added
/// any; None leaves the post's files alone.
pub(crate) fn kept_files(
    files: &[PostFile],
    removed: &[SharedString],
    adding: bool,
) -> Option<Vec<String>> {
    (adding || !removed.is_empty()).then(|| {
        files
            .iter()
            .filter(|file| !removed.contains(&file.id))
            .map(|file| file.id.to_string())
            .collect()
    })
}

/// How many of `files` an edit leaves on the post.
pub(crate) fn left_after(files: &[PostFile], removed: &[SharedString]) -> usize {
    files
        .iter()
        .filter(|file| !removed.contains(&file.id))
        .count()
}

/// A row's inline editor: its composer, the composer's height cap, the
/// files the edit has taken off the post so far and the ones it adds.
pub(crate) struct EditBox {
    pub composer: Entity<ComposerState>,
    /// The formatting row's text style menu over `composer`.
    pub heading: Entity<crate::ui::menu::MenuState>,
    pub cap: Pixels,
    pub removed: Vec<SharedString>,
    pub added: Vec<crate::attachments::Upload>,
}

/// What differs between rows, beyond the post itself.
pub(crate) struct RowParts<'a> {
    /// Offline: unsent posts wait to send.
    pub away: bool,
    pub highlight: MessageHighlight,
    /// Joins the previous post's header.
    pub continuation: bool,
    pub avatar: AnyElement,
    /// Replaces the author's plain name, as the channel's profile card does.
    pub author: Option<AnyElement>,
    /// The inline editor while the post is being edited.
    pub editor: Option<&'a EditBox>,
    /// Shown above the text, as the channel's "replying to" line.
    pub above_body: Option<AnyElement>,
    /// The attachment menus and whether link previews are collapsed;
    /// without them the post's cards are left out (search listings).
    pub embeds: Option<(&'a Menus, bool)>,
    /// Whether reactions can be added here: the chip row's add button.
    pub reactable: bool,
}

fn element_id<H: PostHost>(id: &str, part: &str) -> gpui_kit::ElementId {
    gpui_kit::ElementId::Name(format!("{}.{id}.{part}", H::PREFIX).into())
}

/// Runs `f` on the host behind `view`, if it is still there.
fn with<H: PostHost>(view: &WeakEntity<H>, cx: &mut App, f: impl FnOnce(&mut H, &mut Context<H>)) {
    view.update(cx, f).ok();
}

/// The row for `post`: header, text or editor, cards, files, reactions and
/// the controls every pane shares. The caller adds its own padding, toolbar
/// and click handlers.
pub(crate) fn post_message<H: PostHost>(
    view: &WeakEntity<H>,
    post: &Post,
    parts: RowParts,
    cx: &App,
) -> Message {
    let theme = UiTheme::read(cx).clone();
    let id = post.id.clone();
    let away = parts.away;
    let time = post_time(post, away, cx);
    let mut row = Message::new(gpui_kit::ElementId::Name(
        format!("{}.{id}", H::PREFIX).into(),
    ))
    .author(post.author.clone())
    .when_some(
        parts.author.or_else(|| {
            // Where the host draws no name of its own (the thread pane and
            // listings), a bot, guest or out-of-office reply still carries
            // its tag.
            let status = author_status(H::PREFIX, post, cx);
            (post.tag.is_some() || status.is_some()).then(|| {
                gpui_kit::div()
                    .flex()
                    .items_center()
                    .gap(theme.space(1.5))
                    .child(post.author.clone())
                    .children(status)
                    .children(post.tag.map(|tag| crate::profile::author_tag(tag, cx)))
                    .into_any_element()
            })
        }),
        |row, name| row.author_element(name),
    )
    .timestamp(time.clone())
    .gutter_time(time.clone())
    .copy_prefix(copy_prefix(post, cx))
    .when(
        matches!(post.status, PostStatus::Sent | PostStatus::Ephemeral) && !post.date.is_empty(),
        |row| {
            row.timestamp_tooltip(t!(
                "chan-sent-at",
                date = post.date.to_string(),
                time = time.to_string()
            ))
        },
    )
    // A queued post keeps its header so the clock shows (#195).
    .continuation(parts.continuation && !queued(post, away))
    .density(message_density(cx))
    .highlight(parts.highlight)
    .avatar(parts.avatar)
    .status(match post.status {
        PostStatus::Sent | PostStatus::Ephemeral => MessageStatus::Sent,
        PostStatus::Pending => MessageStatus::Pending,
        PostStatus::Failed => MessageStatus::Failed,
    })
    .on_retry({
        let (view, id) = (view.clone(), id.clone());
        move |_, _, cx| with(&view, cx, |this, cx| this.retry_post(id.clone(), cx))
    })
    .on_delete({
        let (view, id) = (view.clone(), id.clone());
        move |_, window, cx| {
            with(&view, cx, |this, cx| {
                this.discard_post(id.clone(), window, cx)
            })
        }
    })
    .reactions(
        post.reactions.iter().map(|reaction| {
            crate::emoji::reaction(&reaction.emoji, reaction.count, reaction.mine, cx)
        }),
    )
    .reaction_tooltip(reaction_tooltip(post.reactions.clone()))
    .on_reaction({
        let (view, id) = (view.clone(), id.clone());
        move |emoji, _, cx| {
            let emoji = emoji.clone();
            with(&view, cx, |this, cx| this.react_to(id.clone(), emoji, cx))
        }
    })
    .children(parts.above_body)
    .child(body(view, post, parts.editor, cx));
    if queued(post, away) {
        // Queued: a clock marks "Will send when back online" (#195).
        row = row.header_child(queued_marker(&theme));
    }
    if let Some(label) = crate::priority::label(post.priority.as_ref(), cx) {
        row = row.header_child(label);
    }
    for marker in post_markers(post, &theme) {
        row = row.header_child(marker);
    }
    if let Some(burn) = post.burn {
        let (burn_view, burn_id) = (view.clone(), id.clone());
        let mine = burn == crate::channel::Burn::Mine;
        if let Some(chip) = crate::burn::chip(
            element_id::<H>(&id, "burn-chip"),
            burn,
            crate::channel::now_ms(),
            move |_, cx| {
                with(&burn_view, cx, |this, cx| {
                    this.burn_post_now(burn_id.clone(), mine, cx)
                })
            },
            cx,
        ) {
            row = row.header_child(chip);
        }
    }
    if post.edited && !edited_in_text(post, cx) && parts.editor.is_none() {
        let (history, history_id) = (view.clone(), id.clone());
        row = row.header_child(crate::channel::edited_marker(
            element_id::<H>(&id, "edited"),
            post.mine,
            &theme,
            move |_, cx| {
                with(&history, cx, |this, cx| {
                    this.open_edit_history(history_id.clone(), cx)
                })
            },
        ));
    }
    let ack_view = view.clone();
    let ack_post = id.clone();
    row = row.children(crate::priority::ack_bar(
        &format!("{}.{id}", H::PREFIX),
        post.priority.as_ref(),
        post.status == PostStatus::Sent,
        Rc::new(move |acknowledged, _, cx| {
            with(&ack_view, cx, |this, cx| {
                this.acknowledge_post(ack_post.clone(), acknowledged, cx)
            })
        }),
        cx,
    ));
    let can_react = crate::priority::Features::read(cx).can_react_anew(post.reactions.len());
    if parts.reactable && !post.reactions.is_empty() && can_react {
        // The chip row gets an add button; posts without reactions use the
        // hover toolbar, so the transcript stays quiet.
        let (view, id) = (view.clone(), id.clone());
        row = row.on_add_reaction(move |event, _, cx| {
            let at = pointer(event);
            with(&view, cx, |this, cx| this.pick_reaction(id.clone(), at, cx))
        });
    }
    if let Some((menus, collapsed)) = parts.embeds.filter(|_| !post.embeds.is_empty()) {
        row = row.child(embeds(view, post, menus, collapsed, cx));
    }
    // While editing, the files are in the edit box, where they can go.
    if !post.files.is_empty() && parts.editor.is_none() {
        let (image_view, image_post) = (view.clone(), post.clone());
        let file_view = view.clone();
        let (menu_view, menu_post) = (view.clone(), id.clone());
        let menu: Rc<crate::attachments::FileMenu> = Rc::new(move |file, at, window, cx| {
            with(&menu_view, cx, |this, cx| {
                this.open_file_menu(menu_post.clone(), file, at, window, cx)
            })
        });
        row = row.child(crate::attachments::post_files_with_menu(
            &format!("{}.{id}", H::PREFIX),
            &post.files,
            move |index, window, cx| {
                with(&image_view, cx, |this, cx| {
                    this.open_post_image(&image_post, index, window, cx)
                })
            },
            move |file, _, cx| with(&file_view, cx, |this, cx| this.open_post_file(file, cx)),
            Some(menu),
            cx,
        ));
    }
    row
}

/// The inline editor for `post`: its text, its files and the ones being
/// added, each removable, and the emoji and attach buttons, as in
/// Mattermost's edit box.
fn edit_box<H: PostHost>(
    view: &WeakEntity<H>,
    post: &Post,
    editor: &EditBox,
    cx: &App,
) -> AnyElement {
    let theme = UiTheme::read(cx).clone();
    let features = crate::priority::Features::read(cx);
    let (cancel, save) = (view.clone(), view.clone());
    let prefix = format!("{}.edit", H::PREFIX);
    // Only a sent post's files can change: a waiting one is sent as queued.
    let sent = post.status == PostStatus::Sent;
    let mut files: Vec<Attachment> = post
        .files
        .iter()
        .filter(|file| !editor.removed.contains(&file.id))
        .map(|file| {
            let remove = view.clone();
            let file_id = file.id.clone();
            let mut chip = Attachment::new(
                gpui_kit::ElementId::Name(format!("{prefix}.file.{}", file.id).into()),
                file.name.clone(),
            )
            .meta(file.meta())
            .icon(crate::attachments::icon_for(&file.name))
            .status(AttachmentStatus::Ready);
            if sent {
                chip = chip.on_remove(move |_, _, cx| {
                    with(&remove, cx, |this, cx| {
                        this.remove_edit_file(file_id.clone(), cx)
                    })
                });
            }
            if let Some(image) = file.image() {
                chip = chip.image(image);
            }
            chip
        })
        .collect();
    files.extend(editor.added.iter().map(|upload| {
        let (remove, retry) = (view.clone(), view.clone());
        let (remove_id, retry_id) = (upload.id.clone(), upload.id.clone());
        upload.chip(
            &prefix,
            move |_, _, cx| {
                with(&remove, cx, |this, cx| {
                    this.remove_edit_file(remove_id.clone(), cx)
                })
            },
            move |_, _, cx| {
                with(&retry, cx, |this, cx| {
                    this.retry_edit_upload(retry_id.clone(), cx)
                })
            },
        )
    }));
    let mut tools = Vec::new();
    if sent && !features.no_attachments {
        let attach = view.clone();
        tools.push(edit_tool(
            &prefix,
            "attach",
            t!("chan-attach"),
            LucideIcon::Paperclip,
            move |_, window, cx| with(&attach, cx, |this, cx| this.attach_edit_files(window, cx)),
            &theme,
        ));
    }
    if !features.no_emoji_picker {
        let (emoji, emoji_id) = (view.clone(), post.id.clone());
        tools.push(edit_tool(
            &prefix,
            "emoji",
            t!("chan-emoji"),
            LucideIcon::FaceSlightlySmiling,
            move |event, _, cx| {
                let at = pointer(event);
                with(&emoji, cx, |this, cx| {
                    this.pick_edit_emoji(emoji_id.clone(), at, cx)
                })
            },
            &theme,
        ));
    }
    post_editor(
        &prefix,
        editor,
        files,
        tools,
        move |window, cx| with(&cancel, cx, |this, cx| this.cancel_post_edit(window, cx)),
        move |text, window, cx| with(&save, cx, |this, cx| this.save_post_edit(text, window, cx)),
        cx,
    )
    .into_any_element()
}

/// An icon button above the edit box, with its tooltip.
fn edit_tool(
    prefix: &str,
    name: &str,
    label: SharedString,
    icon: LucideIcon,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    theme: &UiTheme,
) -> AnyElement {
    style::tipped(
        gpui_kit::ElementId::Name(format!("{prefix}.{name}.tip").into()),
        label.clone(),
        Button::new(gpui_kit::ElementId::Name(format!("{prefix}.{name}").into()))
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::IconSm)
            .aria_label(label)
            .child(
                gpui_icons::lucide(icon)
                    .size(style::scaled(theme, style::metrics::ICON))
                    .text_color(theme.colors.muted_foreground),
            )
            .on_click(on_click),
    )
    .into_any_element()
}

/// The post's text, its inline editor, or a card for a type the client
/// can't draw.
fn body<H: PostHost>(
    view: &WeakEntity<H>,
    post: &Post,
    editor: Option<&EditBox>,
    cx: &App,
) -> AnyElement {
    let id = &post.id;
    if let Some(editor) = editor {
        return edit_box(view, post, editor, cx);
    }
    if let PostKind::Unsupported(_) = &post.kind {
        return unsupported_card(view, id, cx).into_any_element();
    }
    if post.burn == Some(crate::channel::Burn::Concealed) {
        let (view, reveal) = (view.clone(), id.clone());
        return crate::burn::concealed(
            element_id::<H>(id, "burn"),
            element_id::<H>(id, "reveal"),
            &post.author,
            crate::priority::Features::read(cx).burn_on_read,
            move |_, cx| with(&view, cx, |this, cx| this.reveal_post(reveal.clone(), cx)),
            cx,
        );
    }
    let link_view = view.clone();
    let (menu_view, menu_id) = (view.clone(), id.clone());
    let link_menu: crate::links::LinkMenu = std::sync::Arc::new(move |url, at, window, cx| {
        let url = url.clone();
        with(&menu_view, cx, |this, cx| {
            this.open_link_menu(menu_id.clone(), url, at, window, cx)
        })
    });
    crate::links::message_body(
        element_id::<H>(id, "body"),
        &post.body,
        &post.image_sizes,
        move |url, _, cx| {
            let url = url.clone();
            with(&link_view, cx, |this, cx| this.open_post_link(url, cx))
        },
        Some(link_menu),
        &post.own_mentions,
        edited_in_text(post, cx).then(|| {
            let history = view.clone();
            let history_id = id.clone();
            crate::links::EditedMark::new(post.mine.then(|| {
                let open: crate::links::OpenHistory = std::sync::Arc::new(move |_, cx| {
                    with(&history, cx, |this, cx| {
                        this.open_edit_history(history_id.clone(), cx)
                    })
                });
                open
            }))
        }),
        cx,
    )
    .into_any_element()
}

/// Whether an edited post says so after its words, as Mattermost does;
/// else (no words, or Markdown off) the header says it.
fn edited_in_text(post: &Post, cx: &App) -> bool {
    post.edited
        && !post.body.trim().is_empty()
        && !matches!(post.kind, PostKind::Unsupported(_))
        && crate::settings::SettingsStore::try_global(cx)
            .is_none_or(|store| store.read(cx).get().formatting)
}

/// A post type the client can't draw yet, with a way to see it on the web.
fn unsupported_card<H: PostHost>(
    view: &WeakEntity<H>,
    id: &SharedString,
    cx: &App,
) -> impl IntoElement + use<H> {
    let theme = UiTheme::read(cx).clone();
    let (view, open) = (view.clone(), id.clone());
    MessageEmbed::new(element_id::<H>(id, "unsupported"))
        .density(message_density(cx))
        .mt(theme.space(1.))
        .body(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(theme.space(2.))
                .child(
                    div()
                        .text_color(theme.colors.muted_foreground)
                        .child(t!("chan-unsupported")),
                )
                .child(
                    Button::new(element_id::<H>(id, "open-in-browser"))
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::Sm)
                        .label(t!("chan-open-in-browser"))
                        .on_click(move |_, _, cx| {
                            with(&view, cx, |this, cx| this.open_in_browser(open.clone(), cx))
                        }),
                ),
        )
}

/// The cards under a post: link previews, quoted posts and attachments,
/// with an attachment's buttons and menus.
fn embeds<H: PostHost>(
    view: &WeakEntity<H>,
    post: &Post,
    menus: &Menus,
    collapsed: bool,
    cx: &App,
) -> AnyElement {
    // The real id: a choice names its post by it.
    let id = post.id.clone();
    let (toggle_view, toggle_id) = (view.clone(), id.clone());
    let (image_view, image_post) = (view.clone(), post.clone());
    let jump_view = view.clone();
    let action_view = view.clone();
    let remove = (post.mine && post.status == crate::channel::PostStatus::Sent).then(|| {
        let (remove_view, remove_id) = (view.clone(), id.clone());
        Rc::new(move |_: &mut Window, cx: &mut App| {
            with(&remove_view, cx, |this, cx| {
                this.remove_link_preview(remove_id.clone(), cx)
            })
        }) as crate::embeds::RemoveHandler
    });
    crate::embeds::post_embeds(
        &id,
        &post.embeds,
        collapsed,
        Rc::new(move |collapsed, _, cx| {
            with(&toggle_view, cx, |this, cx| {
                this.collapse_post_previews(toggle_id.clone(), collapsed, cx)
            })
        }),
        Rc::new(move |url, window, cx| {
            with(&image_view, cx, |this, cx| {
                this.open_linked_post_image(&image_post, url, window, cx)
            })
        }),
        Rc::new(move |channel, post, _, cx| {
            let (channel, post) = (channel.clone(), post.clone());
            with(&jump_view, cx, |this, cx| {
                this.jump_to_post(channel, post, cx)
            })
        }),
        remove,
        (
            menus,
            Rc::new(move |choice, _, cx| {
                with(&action_view, cx, |this, cx| {
                    this.run_post_action(choice, cx)
                })
            }),
        ),
        cx,
    )
    .into_any_element()
}

/// The author's custom status emoji, which follows their name as in
/// Mattermost; resting on it shows the status text.
pub(crate) fn author_status(prefix: &str, post: &Post, cx: &App) -> Option<AnyElement> {
    let status = post.author_status.as_ref()?;
    let theme = UiTheme::read(cx);
    let tip = if status.text.is_empty() {
        SharedString::from(format!(":{}:", status.emoji))
    } else {
        status.text.clone()
    };
    Some(
        crate::style::tipped(
            SharedString::from(format!("{prefix}.{}.status", post.id)),
            tip,
            crate::custom_status::emoji(&status.emoji, crate::style::scaled(theme, 14.0), cx),
        )
        .into_any_element(),
    )
}

/// A post's hover toolbar: Dismiss for an ephemeral post; for a sent one
/// the quick reactions, the emoji picker and the pane's `extra` actions;
/// then More.
pub(crate) fn hover_actions<H: PostHost>(
    view: &WeakEntity<H>,
    post: &Post,
    extra: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let id = post.id.clone();
    let menu_open = view
        .upgrade()
        .is_some_and(|host| host.read(cx).post_menu_open(cx));
    let may_react = view.upgrade().is_none_or(|host| host.read(cx).may_react());
    let ephemeral = post.status == PostStatus::Ephemeral;
    let sent = post.status == PostStatus::Sent;
    let tipped = |part: &str, label: SharedString, icon: LucideIcon, cx: &App| {
        let button = message_action(element_id::<H>(&id, part), icon, label.clone(), cx);
        (element_id::<H>(&id, &format!("{part}.tip")), label, button)
    };
    let mut actions = message_actions(cx);
    if ephemeral {
        let (tip, label, button) = tipped("dismiss", t!("chan-dismiss"), LucideIcon::X, cx);
        let (view, dismiss) = (view.clone(), id.clone());
        actions = actions.child(style::tipped_when(
            !menu_open,
            tip,
            label,
            button.on_click(move |_, window, cx| {
                with(&view, cx, |this, cx| {
                    this.discard_post(dismiss.clone(), window, cx)
                })
            }),
        ));
    }
    if sent {
        let quick_view = view.clone();
        let quick_id = id.clone();
        let quick = quick_reaction_buttons(
            &id,
            move |emoji, cx| {
                with(&quick_view, cx, |this, cx| {
                    this.react_to(quick_id.clone(), emoji, cx)
                })
            },
            cx,
        );
        let (tip, label, button) = tipped(
            "react",
            t!("chan-add-reaction"),
            LucideIcon::FaceSlightlySmilingPlus,
            cx,
        );
        let (react_view, react_id) = (view.clone(), id.clone());
        let selector = format!("{}.{id}.react", H::PREFIX);
        let picker =
            may_react && crate::priority::Features::read(cx).can_react_anew(post.reactions.len());
        actions = actions
            // Quick reactions add emoji the post may not have yet.
            .when(picker, |actions| actions.children(quick))
            .when(picker, |actions| {
                actions.child(
                    style::tipped_when(
                        !menu_open,
                        tip,
                        label,
                        button.on_click(move |event, _, cx| {
                            let at = pointer(event);
                            with(&react_view, cx, |this, cx| {
                                this.pick_reaction(react_id.clone(), at, cx)
                            })
                        }),
                    )
                    .debug_selector(move || selector.clone()),
                )
            })
            .children(extra);
    }
    let (tip, label, button) = tipped("more", t!("chan-more-actions"), LucideIcon::Ellipsis, cx);
    let (more_view, more_post) = (view.clone(), Rc::new(post.clone()));
    actions
        .child(style::tipped_when(
            !menu_open,
            tip,
            label,
            button.on_click(move |event: &gpui_kit::ClickEvent, window, cx| {
                let at = event.position();
                with(&more_view, cx, |this, cx| {
                    this.open_post_menu_at(&more_post, at, window, cx)
                })
            }),
        ))
        .into_any_element()
}

/// A toolbar button that `extra` can hold: `label` as tooltip, unless the
/// post menu is open.
pub(crate) fn extra_action<H: PostHost>(
    view: &WeakEntity<H>,
    post: &SharedString,
    part: &str,
    icon: LucideIcon,
    label: SharedString,
    on_click: impl Fn(&mut H, &mut Window, &mut Context<H>) + 'static,
    cx: &App,
) -> AnyElement {
    let menu_open = view
        .upgrade()
        .is_some_and(|host| host.read(cx).post_menu_open(cx));
    let view = view.clone();
    style::tipped_when(
        !menu_open,
        element_id::<H>(post, &format!("{part}.tip")),
        label.clone(),
        message_action(element_id::<H>(post, part), icon, label, cx)
            .on_click(move |_, window, cx| with(&view, cx, |this, cx| on_click(this, window, cx))),
    )
    .into_any_element()
}

/// A link's own menu items (#757): open it, copy it, then a separator
/// before the post's menu. `matty:` links (mentions, channels, hashtags)
/// only open.
pub(crate) fn link_items<H: PostHost>(view: &WeakEntity<H>, url: &SharedString) -> Vec<MenuItem> {
    let open = {
        let (view, url) = (view.clone(), url.clone());
        MenuItem::new(
            gpui_kit::ElementId::Name(format!("{}.link.open", H::PREFIX).into()),
            t!("chan-open-link"),
        )
        .on_click(move |_, _, cx| {
            let url = url.clone();
            with(&view, cx, |this, cx| this.open_post_link(url, cx))
        })
    };
    let mut items = vec![open];
    if !url.starts_with("matty:") {
        let url = url.clone();
        items.push(
            MenuItem::new(
                gpui_kit::ElementId::Name(format!("{}.link.copy", H::PREFIX).into()),
                t!("chan-copy-link-address"),
            )
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(url.to_string()))
            }),
        );
    }
    items.push(MenuItem::separator());
    items
}

/// The first entries of a file's right-click menu: Download, Copy image
/// for a shown image, as the desktop app's image menu has, and Copy public
/// link where the server allows them.
pub(crate) fn file_items<H: PostHost>(
    view: &WeakEntity<H>,
    file: &SharedString,
    files: &[crate::attachments::PostFile],
    cx: &App,
) -> Vec<MenuItem> {
    let download = {
        let (view, file) = (view.clone(), file.clone());
        MenuItem::new(
            gpui_kit::ElementId::Name(format!("{}.file.download", H::PREFIX).into()),
            t!("chan-download"),
        )
        .on_click(move |_, _, cx| {
            let file = file.clone();
            with(&view, cx, |this, cx| this.open_post_file(file, cx))
        })
    };
    let mut items = vec![download];
    // Every file of the post at once, as the official media gallery's
    // Download all; ones already saved or on their way are left alone, so
    // nothing opens.
    if files.len() > 1 {
        let view = view.clone();
        let ids: Vec<SharedString> = files.iter().map(|file| file.id.clone()).collect();
        items.push(
            MenuItem::new(
                gpui_kit::ElementId::Name(format!("{}.file.download-all", H::PREFIX).into()),
                t!("chan-download-all", count = files.len()),
            )
            .on_click(move |_, _, cx| {
                let waiting: Vec<SharedString> = ids
                    .iter()
                    .filter(|id| {
                        !matches!(
                            crate::attachments::Downloads::get(cx, id),
                            Some(
                                crate::attachments::FileDownload::Downloading { .. }
                                    | crate::attachments::FileDownload::Saved(_)
                            )
                        )
                    })
                    .cloned()
                    .collect();
                for file in &waiting {
                    crate::attachments::QuietDownloads::mark(cx, file.clone());
                }
                with(&view, cx, |this, cx| {
                    for file in waiting {
                        this.open_post_file(file, cx);
                    }
                })
            }),
        );
    }
    let image = files
        .iter()
        .find(|shown| shown.id == *file)
        .and_then(|shown| match &shown.preview {
            Some(crate::attachments::UploadSource::Image(image)) => Some(image.clone()),
            _ => None,
        });
    if let Some(image) = image {
        items.push(
            MenuItem::new(
                gpui_kit::ElementId::Name(format!("{}.file.copy-image", H::PREFIX).into()),
                t!("chan-copy-image"),
            )
            .on_click(move |_, _, cx| {
                // A shown picture is a handle without bytes (they wait in
                // decoded_images); the handle itself pastes as a 0 B file.
                match crate::decoded_images::bytes(&image) {
                    Some(image) => {
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&image))
                    }
                    None => tracing::warn!("copy image: its bytes have left the store"),
                }
            }),
        );
    }
    if crate::priority::Features::read(cx).public_links {
        let (view, file) = (view.clone(), file.clone());
        items.push(
            MenuItem::new(
                gpui_kit::ElementId::Name(format!("{}.file.public-link", H::PREFIX).into()),
                t!("chan-copy-public-link"),
            )
            .on_click(move |_, _, cx| {
                let file = file.clone();
                with(&view, cx, |this, cx| this.copy_post_file_link(file, cx))
            }),
        );
    }
    items.push(MenuItem::separator());
    items
}

/// Where a press `event` was, or `None` for a key press, which has no
/// pointer to open a picker beside.
pub(crate) fn pointer(event: &gpui_kit::ClickEvent) -> Option<Point<Pixels>> {
    (!event.is_keyboard()).then(|| event.position())
}

/// Whether the press `at` on post `id`'s reaction button is the press that
/// just closed its picker (`closed`): a press outside the picker closes it
/// before the button sees the click, so the button must not open it again.
pub(crate) fn closed_by_press(
    closed: Option<(SharedString, Point<Pixels>)>,
    id: &SharedString,
    at: Option<Point<Pixels>>,
) -> bool {
    let (Some((post, closed)), Some(at)) = (closed, at) else {
        return false;
    };
    let near = gpui_kit::px(4.);
    &post == id && (closed.x - at.x).abs() < near && (closed.y - at.y).abs() < near
}

/// A post's reaction picker, opened beside the button at `at` as in
/// Mattermost: below it in the top half of the window and above it in the
/// bottom half, toward the window's middle. A press outside it calls
/// `on_dismiss` with where the press was.
pub(crate) fn reaction_picker(
    picker: &Entity<crate::ui::emoji_picker::EmojiPickerState>,
    at: Point<Pixels>,
    on_dismiss: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    use gpui_kit::{Anchor, anchored, deferred, point, px};
    let viewport = window.viewport_size();
    let up = at.y > viewport.height / 2.;
    let left = at.x > viewport.width / 2.;
    // Clear of the button the pointer is on.
    let gap = px(18.);
    let corner = match (up, left) {
        (false, false) => Anchor::TopLeft,
        (false, true) => Anchor::TopRight,
        (true, false) => Anchor::BottomLeft,
        (true, true) => Anchor::BottomRight,
    };
    let position = point(at.x, if up { at.y - gap } else { at.y + gap });
    picker.update(cx, |picker, cx| picker.open(window, cx));
    let popup = crate::channel::emoji_popup(
        crate::ui::emoji_picker::EmojiPicker::new(picker).bordered(false),
        cx,
    );
    deferred(
        anchored()
            .position(position)
            .anchor(corner)
            .snap_to_window_with_margin(px(8.))
            .child(
                div()
                    .id("reaction-picker")
                    .occlude()
                    .on_mouse_down_out(move |event, window, cx| {
                        on_dismiss(event.position, window, cx)
                    })
                    .child(popup),
            ),
    )
    .with_priority(1)
    .into_any_element()
}
