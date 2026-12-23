use std::cell::RefCell;
use std::ops::Range;

use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Token {
    Comment,
    Function,
    Keyword,
    Number,
    Operator,
    Punctuation,
    String,
}

const CAPTURES: [(&str, Token); 9] = [
    ("comment", Token::Comment),
    ("function", Token::Function),
    ("keyword", Token::Keyword),
    ("boolean", Token::Keyword),
    ("number", Token::Number),
    ("operator", Token::Operator),
    ("punctuation", Token::Punctuation),
    ("string", Token::String),
    ("constant.builtin", Token::Keyword),
];

thread_local! {
    static SCAD: (HighlightConfiguration, RefCell<Highlighter>) = {
        let mut config = HighlightConfiguration::new(
            tree_sitter_openscad::LANGUAGE.into(),
            "openscad",
            // The upstream query also tags comments for spellchecking; this editor only needs the color capture.
            &tree_sitter_openscad::HIGHLIGHTS_QUERY.replace("@comment @spell", "@comment"),
            "",
            tree_sitter_openscad::LOCALS_QUERY,
        ).expect("valid bundled OpenSCAD highlight queries");
        config.configure(&CAPTURES.map(|(name, _)| name));
        (config, RefCell::new(Highlighter::new()))
    };
}

/// Returns non-overlapping highlighted byte ranges in the source.
pub fn highlight_scad(source: &str) -> Vec<(Range<usize>, Token)> {
    SCAD.with(|(config, highlighter)| {
        let mut highlighter = highlighter.borrow_mut();
        let Ok(events) = highlighter.highlight(config, source.as_bytes(), None, |_| None) else {
            return Vec::new();
        };
        let mut active = Vec::new();
        let mut spans = Vec::new();
        for event in events {
            match event {
                Ok(HighlightEvent::HighlightStart(highlight)) => {
                    active.push(CAPTURES[highlight.0].1);
                }
                Ok(HighlightEvent::HighlightEnd) => {
                    active.pop();
                }
                Ok(HighlightEvent::Source { start, end }) => {
                    if let Some(&token) = active.last() {
                        spans.push((start..end, token));
                    }
                }
                Err(_) => return Vec::new(),
            }
        }
        spans
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_line_and_block_comments() {
        let source = "// line\n/* block */\ncube(1);";
        let spans = highlight_scad(source);
        assert!(spans.contains(&(0..7, Token::Comment)), "{spans:?}");
        assert!(spans.contains(&(8..19, Token::Comment)), "{spans:?}");
    }

    #[test]
    fn highlights_use_utf8_byte_ranges_after_unicode_and_tabs() {
        let source = "\ttext(\"é漢\");\tcube([10, 20, -5]);\n";
        let spans = highlight_scad(source);
        assert!(
            spans
                .iter()
                .all(|(range, _)| source.get(range.clone()).is_some())
        );
        let start = source.find("20").unwrap();
        assert!(spans.contains(&(start..start + 2, Token::Number)));
        let start = source.find("é漢").unwrap();
        let end = start + "é漢".len();
        assert!(spans.iter().any(|(range, token)| {
            *token == Token::String && range.start <= start && range.end >= end
        }));
    }
}
