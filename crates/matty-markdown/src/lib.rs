//! Mattermost Markdown flavor (CommonMark, GFM tables and strikethrough,
//! autolinks, @mentions, ~channels, :emoji:, hashtags) parsed into an AST that
//! the view renders through the gpuicn rich text view (PLAN §6.8).
//!
//! Plain Rust: this crate must never depend on GPUI.

mod ast;
mod autolink;
mod entities;
mod flavor;
mod html;
mod line;
mod parse;
mod plain;
mod source;

pub use ast::{Alignment, Block, Document, Inline, ListItem};
pub use entities::{SPECIAL_MENTIONS, link_entities};
pub use flavor::{close_fences_with_trailing_text, hard_line_breaks, mattermost_strong};
pub use html::to_html;
pub use line::{LineSpan, Marks, first_line};
pub use parse::{MAX_DEPTH, parse, parse_with};
pub use plain::to_plain;
pub use source::{
    emoticons_as_emoji_codes, label_channel_links, link_entities_and_emoji_in_source,
    link_entities_in_source, mark_words_in_source,
};
