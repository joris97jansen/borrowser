//! Document whitespace processing over computed CSS values.

use std::{borrow::Cow, ops::Range};

use css::values::{TextTransform, WhiteSpace};

use crate::text::is_html_ascii_whitespace;

pub(super) fn allows_wrap(mode: WhiteSpace) -> bool {
    !matches!(mode, WhiteSpace::Nowrap | WhiteSpace::Pre)
}

fn preserves_spaces(mode: WhiteSpace) -> bool {
    matches!(
        mode,
        WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::BreakSpaces
    )
}

fn preserves_breaks(mode: WhiteSpace) -> bool {
    preserves_spaces(mode) || mode == WhiteSpace::PreLine
}

pub(crate) fn text_can_be_elided(text: &str, mode: WhiteSpace) -> bool {
    text.is_empty()
        || (!preserves_spaces(mode)
            && text
                .chars()
                .all(|ch| is_html_ascii_whitespace(ch) && !(preserves_breaks(mode) && ch == '\n')))
}

fn collapsible_horizontal_space(ch: char) -> bool {
    is_html_ascii_whitespace(ch) && ch != '\n'
}

pub(super) enum Segment {
    Text,
    Collapsible,
    Preserved,
    CarriageReturn,
    Tab,
    Break,
}

pub(super) fn segments(
    text: &str,
    mode: WhiteSpace,
) -> impl Iterator<Item = (Range<usize>, Segment)> {
    let preserve_spaces = preserves_spaces(mode);
    let preserve_breaks = preserves_breaks(mode);
    let classify = move |ch| match ch {
        '\n' if preserve_breaks => Segment::Break,
        '\u{000b}' | '\u{0085}' | '\u{2028}' | '\u{2029}' => Segment::Break,
        '\t' if preserve_spaces => Segment::Tab,
        '\r' if preserve_spaces => Segment::CarriageReturn,
        ' ' if preserve_spaces => Segment::Preserved,
        ch if !preserve_spaces && is_html_ascii_whitespace(ch) => Segment::Collapsible,
        _ => Segment::Text,
    };
    let mut start = 0;
    std::iter::from_fn(move || {
        let rest = &text[start..];
        if !preserve_spaces {
            let after_spaces = rest.trim_start_matches(collapsible_horizontal_space);
            if let Some(after_break) = after_spaces.strip_prefix('\n') {
                // In collapsing modes, discard local spaces and tabs next
                // to a segment break before normalizing the break itself.
                let break_byte = text.len() - after_spaces.len();
                start = text.len()
                    - after_break
                        .trim_start_matches(collapsible_horizontal_space)
                        .len();
                return Some((break_byte..break_byte + 1, classify('\n')));
            }
            if rest.len() != after_spaces.len() {
                let first_space = start..start + 1;
                start = text.len() - after_spaces.len();
                return Some((first_space, Segment::Collapsible));
            }
        }

        let first = rest.chars().next()?;
        let kind = classify(first);
        let len = match kind {
            Segment::Text => rest
                .find(|ch| !matches!(classify(ch), Segment::Text))
                .unwrap_or(rest.len()),
            Segment::Preserved if mode != WhiteSpace::BreakSpaces => {
                rest.find(|ch| ch != ' ').unwrap_or(rest.len())
            }
            _ => first.len_utf8(),
        };
        let end = start + len;
        let range = start..end;
        start = end;
        Some((range, kind))
    })
}

/// Use Unicode's unconditional case mappings, retaining the source span even
/// when one scalar expands. Context-sensitive and language-dependent mappings
/// need context beyond an individual collected span.
pub(super) fn transform(text: &str, mode: TextTransform) -> Cow<'_, str> {
    match mode {
        TextTransform::Uppercase => map_case(text, char::to_uppercase),
        TextTransform::Lowercase => map_case(text, char::to_lowercase),
        TextTransform::None | TextTransform::Capitalize => Cow::Borrowed(text),
    }
}

fn map_case<I: Iterator<Item = char>>(text: &str, mapping: fn(char) -> I) -> Cow<'_, str> {
    if text.chars().any(|ch| mapping(ch).ne(std::iter::once(ch))) {
        Cow::Owned(text.chars().flat_map(mapping).collect())
    } else {
        Cow::Borrowed(text)
    }
}
