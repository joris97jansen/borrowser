mod decoration;
pub use decoration::{InlineTextDecoration, InlineTextDecorations};
mod breaker;
mod breaks;
mod button;
mod debug;
mod dom_attrs;
mod engine;
mod geometry;
mod intrinsic;
mod items;
mod metrics;
mod options;
mod progress;
mod refine;
mod replaced;
mod runs;
mod textarea;
mod tokens;
mod types;
mod whitespace;

#[cfg(test)]
mod tests;

pub use button::button_label_from_layout;
pub(crate) use debug::append_lines_debug;
pub(crate) use dom_attrs::get_attr;
pub(crate) use engine::layout_document_fragments;
pub use engine::{
    layout_inline_content_for_paint, layout_inline_for_paint, layout_inline_paint_fragments,
};
pub use refine::refine_layout_with_inline;
pub(crate) use refine::{layout_absolute_subtree, refine_layout_with_containing_block};
pub use textarea::layout_textarea_value_for_paint;
pub(crate) use types::LineEnd;
pub use types::{
    AdvanceRect, InlineAction, InlineActionKind, InlineFragment, InlineTextSource, LineBox,
    LineFragment, PaintRect,
};
pub(crate) use whitespace::text_can_be_elided;
