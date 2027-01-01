//! Lower normalized inline items to the existing line engine's input.

use css::ComputedStyle;
use html::{Node, internal::Id};
use std::sync::Arc;

use crate::{LayoutBox, ReplacedKind, TextMeasurer};

use super::InlineTextDecorations;

use super::breaks::{BreakAt, SoftBreak, prepare};
use super::get_attr;
use super::items::{InlineFormattingContext, InlineItemKind};
use super::runs::PreservedSpace;
use super::types::{InlineAction, InlineActionKind, InlineTextSource};

#[derive(Clone, Default)]
pub(super) struct InlineContext {
    // The enclosing box owns this run, even when text copies its entire style.
    pub(super) container: Option<crate::BoxId>,
    pub(super) text_source: Option<InlineTextSource>,
    pub(super) link_target: Option<Id>,
    /// Cloned per token; keep this cheap (shared string).
    pub(super) link_href: Option<Arc<str>>,
    pub(super) decorations: InlineTextDecorations,
}

impl InlineContext {
    fn for_box(mut self, layout: &LayoutBox<'_, '_>) -> Self {
        if matches!(
            layout.node.node,
            Node::Element { element }
                if element.namespace() == html::ElementNamespace::Html
                    && element.name() == "a"
        ) {
            self.link_target = Some(layout.node_id());
            self.link_href = get_attr(layout.node.node, "href").map(Arc::from);
        }
        self
    }

    #[inline(always)]
    pub(super) fn to_action(&self) -> Option<InlineAction> {
        let id = self.link_target?;
        Some(InlineAction {
            target: id,
            kind: InlineActionKind::Link,
            href: self.link_href.clone(),
        })
    }
}

// Internal token representation after whitespace processing.
// Not exported outside inline; only used within this module tree.
// A document Space is collapsed. Preserved text keeps its measured advance.
// Box/Replaced sizes are border-box sizes. The engine derives margin-box advances.
// Only text-control tokens carry byte ranges for editing and hit-testing.
#[derive(Clone)]
pub(super) enum InlineToken<'style_tree, 'dom> {
    DocumentText {
        text: String,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        before: Option<SoftBreak>,
        emergency: Vec<BreakAt>,
    },
    Word {
        text: String,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        source_range: Option<(usize, usize)>,
    },
    Space {
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        source_range: Option<(usize, usize)>,
        wraps: bool,
    }, // collapsible in document text
    PreservedSpace {
        text: String,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        mode: PreservedSpace,
        wraps_after: bool,
    },
    /// Force a new line (e.g. preserved '\n' in `<textarea>`).
    HardBreak {
        source_range: Option<(usize, usize)>,
    },
    Start(&'style_tree LayoutBox<'style_tree, 'dom>),
    End(&'style_tree LayoutBox<'style_tree, 'dom>),
    /// A token representing an atomic inline-level box.
    /// Width/height are the actual border-box paint size in px.
    Box {
        width: f32,
        height: f32,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>,
    },
    Replaced {
        width: f32,
        height: f32,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        kind: ReplacedKind,
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>,
    },
}

pub(super) fn collect_inline_tokens_for_block_layout<'style_tree, 'dom>(
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    decoration_measurer: Option<&dyn TextMeasurer>,
) -> Vec<InlineToken<'style_tree, 'dom>> {
    let Some(context) = InlineFormattingContext::collect(block) else {
        return Vec::new();
    };
    let mut contexts = vec![InlineContext {
        container: Some(context.owner.box_id()),
        decorations: decoration_measurer.map_or_else(Default::default, |measurer| {
            InlineTextDecorations::default().with_origin(context.owner, measurer)
        }),
        ..InlineContext::default()
    }];
    let mut tokens = Vec::new();

    for prepared in prepare(context.items, context.owner.style.white_space()) {
        let item = prepared.item;
        let source = item.source;
        let style = source.style;
        let ctx = contexts.last().expect("root inline context");
        match item.kind {
            InlineItemKind::BoxStart => {
                let mut next = ctx.clone().for_box(source);
                next.container = Some(source.box_id());
                if let Some(measurer) = decoration_measurer {
                    next.decorations = next.decorations.with_origin(source, measurer);
                }
                contexts.push(next);
                tokens.push(InlineToken::Start(source));
            }
            InlineItemKind::BoxEnd => {
                contexts.pop();
                tokens.push(InlineToken::End(source));
            }
            InlineItemKind::Text {
                text, preserved, ..
            } => {
                let ctx = InlineContext {
                    text_source: Some(InlineTextSource {
                        box_id: source.box_id(),
                        node_id: source.node_id(),
                    }),
                    ..ctx.clone()
                };
                let text = text.into_owned();
                tokens.push(if preserved {
                    InlineToken::PreservedSpace {
                        text,
                        style,
                        ctx,
                        mode: PreservedSpace::from_white_space(style.white_space()),
                        wraps_after: prepared.preserved_wraps_after,
                    }
                } else {
                    InlineToken::DocumentText {
                        text,
                        style,
                        ctx,
                        before: prepared.before,
                        emergency: prepared.emergency,
                    }
                });
            }
            InlineItemKind::Space { wraps, .. } => tokens.push(InlineToken::Space {
                style,
                ctx: InlineContext {
                    text_source: Some(InlineTextSource {
                        box_id: source.box_id(),
                        node_id: source.node_id(),
                    }),
                    ..ctx.clone()
                },
                source_range: None,
                wraps,
            }),
            InlineItemKind::ForcedBreak(_) => {
                tokens.push(InlineToken::HardBreak { source_range: None })
            }
            InlineItemKind::AtomicInline => tokens.push(InlineToken::Box {
                width: source.rect.width.max(0.0),
                height: source.rect.height.max(0.0),
                style,
                ctx: ctx.clone().for_box(source),
                layout: Some(source),
            }),
            InlineItemKind::Replaced(kind) => tokens.push(InlineToken::Replaced {
                width: source.rect.width.max(0.0),
                height: source.rect.height.max(0.0),
                style,
                ctx: ctx.clone().for_box(source),
                kind,
                layout: Some(source),
            }),
            InlineItemKind::Unsupported => {}
        }
    }
    debug_assert_eq!(contexts.len(), 1);
    tokens
}
