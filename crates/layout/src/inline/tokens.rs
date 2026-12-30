//! Lower normalized inline items to the existing line engine's input.

use css::{ComputedStyle, TextDecorationLine};
use html::{Node, internal::Id};
use std::sync::Arc;

use crate::{LayoutBox, ReplacedKind};

use super::get_attr;
use super::items::{InlineFormattingContext, InlineItemKind, InlineTextItem};
use super::types::{InlineAction, InlineActionKind};

#[derive(Clone, Default)]
pub(super) struct InlineContext {
    // The enclosing box owns this run, even when text copies its entire style.
    pub(super) container: Option<crate::BoxId>,
    pub(super) link_target: Option<Id>,
    /// Cloned per token; keep this cheap (shared string).
    pub(super) link_href: Option<Arc<str>>,
    pub(super) text_decoration_line: Option<TextDecorationLine>,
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
        self.with_style_decoration(layout.style)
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

    #[inline(always)]
    pub(super) fn active_text_decoration_line(&self) -> Option<TextDecorationLine> {
        self.text_decoration_line
    }

    #[inline(always)]
    pub(super) fn with_style_decoration(mut self, style: &ComputedStyle) -> Self {
        if matches!(style.text_decoration_line(), TextDecorationLine::Underline) {
            self.text_decoration_line = Some(TextDecorationLine::Underline);
        }
        self
    }
}

// Internal token representation after whitespace processing.
// Not exported outside inline; only used within this module tree.
// A document Space is a collapsed run. Textarea values preserve each space.
// Box/Replaced sizes are border-box sizes. The engine derives margin-box advances.
// Only text-control tokens carry byte ranges for editing and hit-testing.
#[derive(Clone)]
pub(super) enum InlineToken<'style_tree, 'dom> {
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
    }, // a single collapsible space
    /// Force a new line (e.g. preserved '\n' in `<textarea>`).
    HardBreak {
        source_range: Option<(usize, usize)>,
    },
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

#[derive(Clone, Copy, Debug)]
pub(super) enum TokenCollectMode {
    Height,
    Paint,
}

impl<'style_tree, 'dom> InlineToken<'style_tree, 'dom> {
    pub(super) fn from_text_item(
        item: InlineTextItem<'_>,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        source_range: Option<(usize, usize)>,
    ) -> Self {
        match item {
            InlineTextItem::Run(text) => Self::Word {
                text: text.to_owned(),
                style,
                ctx,
                source_range,
            },
            InlineTextItem::Space => Self::Space {
                style,
                ctx,
                source_range,
            },
            InlineTextItem::ForcedBreak => Self::HardBreak { source_range },
        }
    }
}

pub(super) fn collect_inline_tokens_for_block_layout<'style_tree, 'dom>(
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<InlineToken<'style_tree, 'dom>> {
    collect_inline_tokens(block, TokenCollectMode::Height)
}

pub(super) fn collect_inline_tokens_for_block_layout_for_paint<'style_tree, 'dom>(
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<InlineToken<'style_tree, 'dom>> {
    collect_inline_tokens(block, TokenCollectMode::Paint)
}

fn collect_inline_tokens<'style_tree, 'dom>(
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    mode: TokenCollectMode,
) -> Vec<InlineToken<'style_tree, 'dom>> {
    let Some(context) = InlineFormattingContext::collect(block) else {
        return Vec::new();
    };
    let for_paint = matches!(mode, TokenCollectMode::Paint);
    let mut contexts = vec![
        InlineContext {
            container: for_paint.then(|| context.owner.box_id()),
            ..InlineContext::default()
        }
        .with_style_decoration(context.owner.style),
    ];
    let mut tokens = Vec::new();

    for item in context.items {
        let source = item.source;
        let style = source.style;
        let ctx = contexts.last().expect("root inline context");
        match item.kind {
            InlineItemKind::BoxStart => {
                let mut next = ctx.clone().for_box(source);
                if for_paint {
                    next.container = Some(source.box_id());
                }
                contexts.push(next);
            }
            InlineItemKind::BoxEnd => {
                contexts.pop();
            }
            InlineItemKind::Text(text) => {
                tokens.push(InlineToken::from_text_item(text, style, ctx.clone(), None));
            }
            InlineItemKind::AtomicInline => tokens.push(InlineToken::Box {
                width: source.rect.width.max(0.0),
                height: source.rect.height.max(0.0),
                style,
                ctx: ctx.clone().for_box(source),
                layout: for_paint.then_some(source),
            }),
            InlineItemKind::Replaced(kind) => tokens.push(InlineToken::Replaced {
                width: source.rect.width.max(0.0),
                height: source.rect.height.max(0.0),
                style,
                ctx: ctx.clone().for_box(source),
                kind,
                layout: for_paint.then_some(source),
            }),
            InlineItemKind::Unsupported => {}
        }
    }
    debug_assert_eq!(contexts.len(), 1);
    tokens
}
