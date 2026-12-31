//! Layout-owned inline content before measurement and line placement.

use std::{borrow::Cow, ops::Range};

use ::text::runs::TextRun;
use css::{Length, values::TextTransform};
use html::Node;

use super::whitespace::{Segment, allows_wrap, segments, transform};
use crate::{BoxKind, InlineFormattingParticipation, LayoutBox, ReplacedKind};

pub(super) enum InlineItemKind<'text> {
    Text {
        text: Cow<'text, str>,
        preserved: bool,
        source_bytes: Range<usize>,
    },
    Space {
        source_bytes: Range<usize>,
        wraps: bool,
    },
    ForcedBreak(Option<Range<usize>>),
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

/// Collect a standalone text box with the same edge trimming as an inline context.
pub(super) fn collect_text<'layout, 'dom>(
    source: SourceBox<'layout, 'dom>,
    text: &'layout str,
) -> Vec<InlineItem<'layout, 'dom>> {
    let mut collector = ItemCollector::default();
    collector.visit_text(source, text);
    collector.items
}

struct PendingSpace<'layout, 'dom> {
    index: usize,
    source: SourceBox<'layout, 'dom>,
    source_bytes: Range<usize>,
    wraps: bool,
}

#[derive(Default)]
struct ItemCollector<'layout, 'dom> {
    items: Vec<InlineItem<'layout, 'dom>>,
    pending_space: Option<PendingSpace<'layout, 'dom>>,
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
                self.visit_text(source, text);
            }
            InlineFormattingParticipation::InlineContainer => {
                if matches!(
                    source.node.node,
                    Node::Element { element } if element.expanded_name().is_html("br")
                ) {
                    self.push_break(source, None);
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

    fn visit_text(&mut self, source: SourceBox<'layout, 'dom>, text: &'layout str) {
        let mode = source.style.white_space();
        for (source_bytes, segment) in segments(text, mode) {
            let raw = &text[source_bytes.clone()];
            match segment {
                Segment::Collapsible if self.has_content => {
                    let wraps = allows_wrap(mode);
                    if let Some(pending) = &mut self.pending_space {
                        // A collapsed-away space can still provide a wrap opportunity.
                        pending.wraps |= wraps;
                    } else {
                        self.pending_space = Some(PendingSpace {
                            index: self.items.len(),
                            source,
                            source_bytes,
                            wraps,
                        });
                    }
                }
                Segment::Collapsible => {}
                Segment::Break => self.push_break(source, Some(source_bytes)),
                Segment::Text | Segment::Preserved | Segment::CarriageReturn | Segment::Tab => {
                    let normalized = match segment {
                        Segment::Text => transform(raw, source.style.text_transform()),
                        Segment::Preserved => Cow::Borrowed(raw),
                        Segment::CarriageReturn => Cow::Borrowed(" "),
                        Segment::Tab => Cow::Borrowed("        "),
                        _ => unreachable!("text or preserved whitespace"),
                    };
                    self.push_content(
                        source,
                        InlineItemKind::Text {
                            text: normalized,
                            source_bytes,
                            preserved: !matches!(segment, Segment::Text),
                        },
                    );
                }
            }
        }
    }

    fn push_break(&mut self, source: SourceBox<'layout, 'dom>, source_bytes: Option<Range<usize>>) {
        self.pending_space = None;
        self.has_content = false;
        self.items.push(InlineItem {
            source,
            kind: InlineItemKind::ForcedBreak(source_bytes),
        });
    }

    fn push_content(&mut self, source: SourceBox<'layout, 'dom>, kind: InlineItemKind<'layout>) {
        if let Some(pending) = self.pending_space.take() {
            // Insert at the original position, inside the original style boundary.
            // Only intervening boundaries can move, and each moves at most once.
            self.items.insert(
                pending.index,
                InlineItem {
                    source: pending.source,
                    kind: InlineItemKind::Space {
                        source_bytes: pending.source_bytes,
                        wraps: pending.wraps,
                    },
                },
            );
        }
        self.items.push(InlineItem { source, kind });
        self.has_content = true;
    }
}

impl crate::LayoutPhaseOutput<'_, '_> {
    /// Internal evidence for inline collection, ordered by generated box and
    /// normalized item order, including escaped original and processed text.
    pub fn to_inline_items_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 3\nlayout-inline-items\n");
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
            let style = item.source.style;
            let mode = style.white_space().as_css_keyword();
            let original = |range: Range<usize>| match item.source.node.node {
                Node::Text { text, .. } => &text[range],
                _ => unreachable!("source byte range requires text"),
            };
            let label = match item.kind {
                InlineItemKind::Text {
                    text,
                    source_bytes,
                    preserved,
                } => {
                    let Length::Px(font_size) = style.font_size();
                    let transform = match style.text_transform() {
                        TextTransform::Capitalize => "capitalize(deferred)",
                        supported => supported.as_css_keyword(),
                    };
                    let raw = original(source_bytes.clone());
                    let whitespace = match (preserved, raw) {
                        (true, "\t") => "expanded-tab",
                        (true, "\r") => "carriage-return",
                        (true, _) => "preserved",
                        (false, _) => "text",
                    };
                    format!(
                        "text bytes={} source-bytes={}..{} size={font_size}px transform={transform} shaping={:?} white-space={mode} normalization={whitespace} original={raw:?} processed={text:?}",
                        text.len(),
                        source_bytes.start,
                        source_bytes.end,
                        TextRun { text: &text, style }.shaping_run().mode(),
                    )
                }
                InlineItemKind::Space {
                    source_bytes,
                    wraps,
                } => {
                    let raw = original(source_bytes.clone());
                    format!(
                        "space source-bytes={}..{} white-space={mode} normalization=collapsed wrap={wraps} original={raw:?} processed=\" \"",
                        source_bytes.start, source_bytes.end,
                    )
                }
                InlineItemKind::ForcedBreak(Some(source_bytes)) => {
                    let raw = original(source_bytes.clone());
                    format!(
                        "forced-break source-bytes={}..{} white-space={mode} normalization=segment-break original={raw:?} processed=\"\\n\"",
                        source_bytes.start, source_bytes.end,
                    )
                }
                InlineItemKind::ForcedBreak(None) => "forced-break".into(),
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
