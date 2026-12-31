//! Map Unicode boundaries in the normalized inline stream back to styled items.

use std::{borrow::Cow, ops::Range};

use css::{
    ComputedStyle,
    values::{OverflowWrap, WhiteSpace, WordBreak},
};

use super::items::{InlineItem, InlineItemKind};
use super::whitespace::allows_wrap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SoftBreak {
    Space,
    PreservedSpace,
    Atomic,
    Unicode,
    WordBreak,
    Anywhere,
    BreakWord,
}

impl SoftBreak {
    pub(super) fn is_emergency(self) -> bool {
        matches!(self, Self::Anywhere | Self::BreakWord)
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Space => "collapsed-space",
            Self::PreservedSpace => "preserved-space",
            Self::Atomic => "atomic-boundary",
            Self::Unicode => "unicode",
            Self::WordBreak => "word-break",
            Self::Anywhere => "anywhere",
            Self::BreakWord => "break-word",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct BreakAt {
    pub(super) byte: usize,
    pub(super) kind: SoftBreak,
}

pub(super) struct PreparedItem<'layout, 'dom> {
    pub(super) item: InlineItem<'layout, 'dom>,
    pub(super) before: Option<SoftBreak>,
    pub(super) ends_span: bool,
    pub(super) preserved_wraps_after: bool,
    pub(super) emergency: Vec<BreakAt>,
}

enum SpanKind {
    Word,
    Collapsible,
    Preserved,
}

struct Span {
    bytes: Range<usize>,
    item: usize,
    boundary_wraps: bool,
    kind: SpanKind,
}

pub(super) fn prepare<'layout, 'dom>(
    items: Vec<InlineItem<'layout, 'dom>>,
    white_space: WhiteSpace,
) -> Vec<PreparedItem<'layout, 'dom>> {
    let mut breaks = vec![Vec::new(); items.len()];
    let mut space_breaks = vec![None; items.len()];
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut wraps = vec![allows_wrap(white_space)];
    let mut common = 0;
    for (index, item) in items.iter().enumerate() {
        let (part, kind) = match &item.kind {
            InlineItemKind::BoxStart => {
                wraps.push(allows_wrap(item.source.style.white_space()));
                continue;
            }
            InlineItemKind::BoxEnd => {
                wraps.pop();
                common = common.min(wraps.len() - 1);
                continue;
            }
            InlineItemKind::Text {
                text, preserved, ..
            } => (
                text.as_ref(),
                if *preserved {
                    SpanKind::Preserved
                } else {
                    SpanKind::Word
                },
            ),
            InlineItemKind::Space { .. } => (" ", SpanKind::Collapsible),
            InlineItemKind::Unsupported => continue,
            InlineItemKind::AtomicInline
            | InlineItemKind::Replaced(_)
            | InlineItemKind::ForcedBreak(_) => {
                detect(&text, &spans, &items, &mut breaks, &mut space_breaks);
                text.clear();
                spans.clear();
                common = wraps.len() - 1;
                continue;
            }
        };
        let start = text.len();
        text.push_str(part);
        spans.push(Span {
            bytes: start..text.len(),
            item: index,
            boundary_wraps: wraps[common],
            kind,
        });
        common = wraps.len() - 1;
    }
    detect(&text, &spans, &items, &mut breaks, &mut space_breaks);

    let mut output = Vec::with_capacity(items.len());
    for ((mut item, breaks), space_break) in items.into_iter().zip(breaks).zip(space_breaks) {
        if let Some(allowed) = space_break
            && let InlineItemKind::Space { wraps, .. } = &mut item.kind
        {
            *wraps &= allowed;
        }
        let InlineItemKind::Text {
            text,
            preserved: false,
            source_bytes,
        } = &mut item.kind
        else {
            output.push(PreparedItem {
                item,
                before: None,
                ends_span: true,
                preserved_wraps_after: space_break.unwrap_or(true),
                emergency: Vec::new(),
            });
            continue;
        };
        let mut start = 0;
        let mut before = None;
        let mut emergency = Vec::new();
        for opportunity in breaks {
            if opportunity.kind.is_emergency() {
                emergency.push(BreakAt {
                    byte: opportunity.byte - start,
                    kind: opportunity.kind,
                });
                continue;
            }
            if opportunity.byte > start {
                output.push(PreparedItem {
                    item: InlineItem {
                        source: item.source,
                        kind: InlineItemKind::Text {
                            text: slice(text, start..opportunity.byte),
                            preserved: false,
                            source_bytes: source_bytes.clone(),
                        },
                    },
                    before,
                    ends_span: false,
                    preserved_wraps_after: true,
                    emergency: std::mem::take(&mut emergency),
                });
            }
            start = opportunity.byte;
            before = Some(opportunity.kind);
        }
        if start != 0 {
            *text = slice(text, start..text.len());
        }
        output.push(PreparedItem {
            item,
            before,
            ends_span: true,
            preserved_wraps_after: true,
            emergency,
        });
    }
    output
}

fn slice<'a>(text: &Cow<'a, str>, range: Range<usize>) -> Cow<'a, str> {
    match text {
        Cow::Borrowed(text) => Cow::Borrowed(&text[range]),
        Cow::Owned(text) => Cow::Owned(text[range].to_owned()),
    }
}

fn detect(
    text: &str,
    spans: &[Span],
    items: &[InlineItem<'_, '_>],
    breaks: &mut [Vec<BreakAt>],
    space_breaks: &mut [Option<bool>],
) {
    // At a collapsed space the UAX rules may prohibit a break even after SP,
    // such as after opening punctuation. Preserve the collector's own wrapping
    // policy and require a Unicode opportunity as well.
    for pair in spans.windows(2) {
        if matches!(pair[0].kind, SpanKind::Preserved)
            || (matches!(pair[0].kind, SpanKind::Collapsible)
                && matches!(pair[1].kind, SpanKind::Word))
        {
            space_breaks[pair[0].item] = Some(false);
        }
    }
    let mut right = 0;
    for boundary in ::text::breaks::boundaries(text) {
        while boundary.offset >= spans[right].bytes.end {
            right += 1;
        }
        let span = &spans[right];
        let byte = boundary.offset - span.bytes.start;
        let left = if byte == 0 { &spans[right - 1] } else { span };
        if byte == 0 && matches!(left.kind, SpanKind::Preserved) {
            // Preserved whitespace supplies its own CSS opportunities, but
            // still cannot split a grapheme (e.g. space plus a combining mark).
            space_breaks[left.item] = Some(true);
        }
        if !matches!(span.kind, SpanKind::Word) {
            continue;
        }
        match left.kind {
            SpanKind::Collapsible => {
                space_breaks[left.item] = Some(boundary.unicode);
                continue;
            }
            SpanKind::Preserved => continue,
            SpanKind::Word => {}
        }
        let style = items[left.item].source.style;
        let wraps = if byte == 0 {
            span.boundary_wraps
        } else {
            allows_wrap(style.white_space())
        };
        if !wraps {
            continue;
        }
        let word_break = style.word_break();
        let kind = if boundary.between_letters && word_break == WordBreak::BreakAll {
            Some(SoftBreak::WordBreak)
        } else if boundary.unicode
            && !(boundary.between_letters && word_break == WordBreak::KeepAll)
        {
            Some(SoftBreak::Unicode)
        } else {
            emergency_kind(style)
        };
        if let Some(kind) = kind {
            breaks[span.item].push(BreakAt { byte, kind });
        }
    }
}

pub(super) fn visible_text(text: &str) -> Cow<'_, str> {
    let invisible = |ch| matches!(ch, '\u{00ad}' | '\u{200b}' | '\u{2060}' | '\u{feff}');
    if text.contains(invisible) {
        Cow::Owned(text.chars().filter(|&ch| !invisible(ch)).collect())
    } else {
        Cow::Borrowed(text)
    }
}

fn emergency_kind(style: &ComputedStyle) -> Option<SoftBreak> {
    if style.word_break() == WordBreak::BreakWord {
        return Some(SoftBreak::Anywhere);
    }
    match style.overflow_wrap() {
        OverflowWrap::Normal => None,
        OverflowWrap::Anywhere => Some(SoftBreak::Anywhere),
        OverflowWrap::BreakWord => Some(SoftBreak::BreakWord),
    }
}
