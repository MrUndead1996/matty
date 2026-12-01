//! One line of a message, with its inline marks: what a one-line place
//! such as the channel bar shows of a channel header.

use std::ops::Range;

use crate::{Block, Inline, flavor::mattermost_strong, parse::parse};

/// How a run of a line is marked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// `**strong**`.
    pub strong: bool,
    /// `*emphasis*`.
    pub emphasis: bool,
    /// `~~strikethrough~~`.
    pub strike: bool,
    /// `` `code` ``.
    pub code: bool,
    /// Inside a link to this address.
    pub link: Option<String>,
}

/// A marked run of a line's text, by byte range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineSpan {
    /// Where it is in the line's text.
    pub range: Range<usize>,
    /// How it is marked.
    pub marks: Marks,
}

/// The first line with words in `text`, read as Mattermost Markdown: its
/// plain text and the marked runs in it. Lists, quotes and headings give
/// their first line; a code block its first line, as code.
pub fn first_line(text: &str) -> (String, Vec<LineSpan>) {
    let document = parse(&mattermost_strong(text));
    let mut line = Line::default();
    for block in &document.blocks {
        if line.block(block) {
            break;
        }
    }
    line.finish()
}

#[derive(Default)]
struct Line {
    text: String,
    spans: Vec<LineSpan>,
}

impl Line {
    /// Adds `block`'s first line; true once the line has words.
    fn block(&mut self, block: &Block) -> bool {
        match block {
            Block::Paragraph(inlines)
            | Block::Heading {
                content: inlines, ..
            } => {
                self.inlines(inlines, &Marks::default());
            }
            Block::CodeBlock { code, .. } => {
                if let Some(first) = code.lines().map(str::trim).find(|line| !line.is_empty()) {
                    let marks = Marks {
                        code: true,
                        ..Marks::default()
                    };
                    self.push(first, &marks);
                }
            }
            Block::BlockQuote(blocks) => {
                for block in blocks {
                    if self.block(block) {
                        break;
                    }
                }
            }
            Block::List { items, .. } => {
                for block in items.iter().flat_map(|item| &item.blocks) {
                    if self.block(block) {
                        break;
                    }
                }
            }
            Block::Table { header, .. } => {
                for (index, cell) in header.iter().enumerate() {
                    if index > 0 {
                        self.push(" | ", &Marks::default());
                    }
                    self.inlines(cell, &Marks::default());
                }
            }
            Block::ThematicBreak => {}
        }
        self.has_words()
    }

    /// Adds `inlines` up to the first line break after some words; true
    /// when it stopped there.
    fn inlines(&mut self, inlines: &[Inline], marks: &Marks) -> bool {
        for inline in inlines {
            let stopped = match inline {
                Inline::Text(text) => {
                    self.push(text, marks);
                    false
                }
                Inline::Code(code) | Inline::Math(code) => {
                    let marks = Marks {
                        code: true,
                        ..marks.clone()
                    };
                    self.push(code, &marks);
                    false
                }
                Inline::Emphasis(children) => self.inlines(
                    children,
                    &Marks {
                        emphasis: true,
                        ..marks.clone()
                    },
                ),
                Inline::Strong(children) => self.inlines(
                    children,
                    &Marks {
                        strong: true,
                        ..marks.clone()
                    },
                ),
                Inline::Strikethrough(children) => self.inlines(
                    children,
                    &Marks {
                        strike: true,
                        ..marks.clone()
                    },
                ),
                Inline::Link { url, children, .. } => self.inlines(
                    children,
                    &Marks {
                        link: Some(url.clone()),
                        ..marks.clone()
                    },
                ),
                Inline::Image { alt, .. } => {
                    self.push(alt, marks);
                    false
                }
                Inline::SoftBreak | Inline::HardBreak => self.has_words(),
            };
            if stopped {
                return true;
            }
        }
        false
    }

    fn push(&mut self, text: &str, marks: &Marks) {
        // Words start the line: leading space before them is dropped.
        let text = if self.has_words() {
            text
        } else {
            self.text.clear();
            self.spans.clear();
            text.trim_start()
        };
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        if *marks != Marks::default() {
            self.spans.push(LineSpan {
                range: start..self.text.len(),
                marks: marks.clone(),
            });
        }
    }

    fn has_words(&self) -> bool {
        !self.text.trim().is_empty()
    }

    fn finish(mut self) -> (String, Vec<LineSpan>) {
        let end = self.text.trim_end().len();
        self.text.truncate(end);
        for span in &mut self.spans {
            span.range.end = span.range.end.min(end);
        }
        self.spans.retain(|span| !span.range.is_empty());
        (self.text, self.spans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_bold_and_links_in_the_first_line() {
        let (text, spans) =
            first_line("Header for **Busy** with a [link](https://example.com)\nmore");
        assert_eq!(text, "Header for Busy with a link");
        assert_eq!(spans.len(), 2);
        assert_eq!(&text[spans[0].range.clone()], "Busy");
        assert!(spans[0].marks.strong);
        assert_eq!(&text[spans[1].range.clone()], "link");
        assert_eq!(spans[1].marks.link.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn skips_blank_lines_and_reads_into_lists() {
        assert_eq!(
            first_line("\n\n  - first *item*\n  - second").0,
            "first item"
        );
        assert_eq!(first_line("```\n\ncode here\n```").0, "code here");
        assert_eq!(first_line("").0, "");
    }
}
