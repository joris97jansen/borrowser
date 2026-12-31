//! Layout-owned inline content before measurement and line placement.

use std::ops::Range;

use ::text::runs::TextRun;
use css::{Length, values::TextTransform};
use html::Node;

use crate::text::is_html_ascii_whitespace;
use crate::{BoxKind, InlineFormattingParticipation, LayoutBox, ReplacedKind};

pub(super) enum InlineItemKind<'text> {
    Text {
        run: TextRun<'text, 'text>,
        source_bytes: Range<usize>,
    },
    Space {
        source_byte: usize,
    },
    ForcedBreak,
    BoxStart,
    BoxEnd,
    AtomicInline,
    Replaced(ReplacedKind),
    Unsupported,
}

type SourceBox<'layout, 'dom> = &'layout LayoutBox<'layout, 'dom>;

pub(super) struct InlineItem<'layout, 'dom> {
    pub(super) source: SourceBox<'layout, 'dom>,
    pub(super) kind: InlineItemKind<'layout>,
}

pub(super) struct InlineFormattingContext<'layout, 'dom> {
    pub(super) owner: SourceBox<'layout, 'dom>,
    pub(super) items: Vec<InlineItem<'layout, 'dom>>,
}

impl<'layout, 'dom> InlineFormattingContext<'layout, 'dom> {
    pub(super) fn collect(owner: SourceBox<'layout, 'dom>) -> Option<Self> {
        if !owner.establishes_inline_formatting_context() {
            return None;
        }

        let mut collector = ItemCollector::default();
        for child in &owner.children {
            collector.visit(child);
        }
        Some(Self {
            owner,
            items: collector.items,
        })
    }
}

/// Split the current normal-like whitespace subset into runs and separators.
/// Each chunk ends at at most one collapsible character.
fn text_segments(text: &str) -> impl Iterator<Item = (&str, bool)> {
    text.split_inclusive(is_html_ascii_whitespace).map(|chunk| {
        match chunk.strip_suffix(is_html_ascii_whitespace) {
            Some(run) => (run, true),
            None => (chunk, false),
        }
    })
}

#[derive(Default)]
struct ItemCollector<'layout, 'dom> {
    items: Vec<InlineItem<'layout, 'dom>>,
    pending_space: Option<(usize, SourceBox<'layout, 'dom>, usize)>,
    has_content: bool,
}

impl<'layout, 'dom> ItemCollector<'layout, 'dom> {
    fn visit(&mut self, source: SourceBox<'layout, 'dom>) {
        use InlineItemKind::*;

        // Positioned descendants do not interrupt the surrounding inline run.
        if !source.flow_participation().contributes_to_parent_flow() {
            return;
        }

        match source.inline_formatting_participation() {
            InlineFormattingParticipation::TextRun => {
                let Node::Text { text, .. } = source.node.node else {
                    unreachable!("text-run participation requires a text source");
                };
                let mut start = 0;
                for (text, followed_by_space) in text_segments(text) {
                    let end = start + text.len();
                    if !text.is_empty() {
                        self.push_content(
                            source,
                            Text {
                                run: TextRun {
                                    text,
                                    style: source.style,
                                },
                                source_bytes: start..end,
                            },
                        );
                    }
                    if followed_by_space && self.has_content && self.pending_space.is_none() {
                        self.pending_space = Some((self.items.len(), source, end));
                    }
                    // Every separator in the current collapse subset is one byte.
                    start = end + usize::from(followed_by_space);
                }
            }
            InlineFormattingParticipation::InlineContainer => {
                if matches!(
                    source.node.node,
                    Node::Element { element } if element.expanded_name().is_html("br")
                ) {
                    self.pending_space = None;
                    self.has_content = false;
                    self.items.push(InlineItem {
                        source,
                        kind: ForcedBreak,
                    });
                    return;
                }
                self.items.push(InlineItem {
                    source,
                    kind: BoxStart,
                });
                for child in &source.children {
                    self.visit(child);
                }
                self.items.push(InlineItem {
                    source,
                    kind: BoxEnd,
                });
            }
            InlineFormattingParticipation::AtomicInline => {
                let kind = match source.kind {
                    BoxKind::InlineBlock => AtomicInline,
                    BoxKind::ReplacedInline => {
                        Replaced(source.replaced.expect("replaced box must have a kind"))
                    }
                    _ => unreachable!("atomic participation requires an atomic box"),
                };
                self.push_content(source, kind);
            }
            InlineFormattingParticipation::None => {
                // A block nested in an ordinary inline still lacks block-in-inline
                // fix-up. Preserve its source without collecting its descendants.
                self.pending_space = None;
                self.items.push(InlineItem {
                    source,
                    kind: Unsupported,
                });
            }
        }
    }

    fn push_content(&mut self, source: SourceBox<'layout, 'dom>, kind: InlineItemKind<'layout>) {
        if let Some((index, space_source, source_byte)) = self.pending_space.take() {
            // Insert at the original position, inside the original style boundary.
            // Only intervening boundaries can move, and each moves at most once.
            self.items.insert(
                index,
                InlineItem {
                    source: space_source,
                    kind: InlineItemKind::Space { source_byte },
                },
            );
        }
        self.items.push(InlineItem { source, kind });
        self.has_content = true;
    }
}

impl crate::LayoutPhaseOutput<'_, '_> {
    /// Internal evidence for inline collection, ordered by generated box and
    /// normalized item order. Text lengths omit document content.
    pub fn to_inline_items_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 2\nlayout-inline-items\n");
        append_inline_contexts(&mut out, self.root());
        out
    }
}

fn append_inline_contexts(out: &mut String, owner: &LayoutBox<'_, '_>) {
    use crate::debug::{
        box_id_debug_label, layout_box_source_debug_label, replaced_kind_debug_label,
    };
    use std::fmt::Write;

    if let Some(context) = InlineFormattingContext::collect(owner) {
        writeln!(
            out,
            "context={} source={} items={}",
            box_id_debug_label(context.owner.box_id()),
            layout_box_source_debug_label(context.owner.source),
            context.items.len(),
        )
        .expect("write snapshot");
        for item in context.items {
            let label = match item.kind {
                InlineItemKind::Text { run, source_bytes } => {
                    let Length::Px(font_size) = run.style.font_size();
                    let transform = match run.style.text_transform() {
                        TextTransform::None => "none".into(),
                        deferred => format!("{deferred:?}(deferred)"),
                    };
                    format!(
                        "text bytes={} source-bytes={}..{} size={font_size}px transform={transform} shaping={:?}",
                        run.text.len(),
                        source_bytes.start,
                        source_bytes.end,
                        run.shaping_run().mode(),
                    )
                }
                InlineItemKind::Space { source_byte } => {
                    format!("space source-bytes={source_byte}..{}", source_byte + 1)
                }
                InlineItemKind::ForcedBreak => "forced-break".into(),
                InlineItemKind::BoxStart => "box-start".into(),
                InlineItemKind::BoxEnd => "box-end".into(),
                InlineItemKind::AtomicInline => "atomic-inline".into(),
                InlineItemKind::Replaced(kind) => {
                    format!("replaced kind={}", replaced_kind_debug_label(Some(kind)))
                }
                InlineItemKind::Unsupported => "unsupported".into(),
            };
            writeln!(
                out,
                "  box={} source={} {label}",
                box_id_debug_label(item.source.box_id()),
                layout_box_source_debug_label(item.source.source),
            )
            .expect("write snapshot");
        }
    }
    for child in &owner.children {
        append_inline_contexts(out, child);
    }
}

#[cfg(test)]
mod tests {
    use super::text_segments;

    #[test]
    fn splits_only_the_html_ascii_whitespace_set() {
        let segments: Vec<_> = text_segments(" \n\t\r\u{000c}\u{00a0}\u{2003}\u{000b}a").collect();
        assert_eq!(
            segments,
            [
                ("", true),
                ("", true),
                ("", true),
                ("", true),
                ("", true),
                ("\u{00a0}\u{2003}\u{000b}a", false),
            ]
        );
    }
}
