use crate::{LayoutBox, Rectangle, ReplacedKind};
use css::{ComputedStyle, TextDecorationLine, values::VerticalAlign};
use html::internal::Id;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdvanceRect(Rectangle);

impl AdvanceRect {
    #[inline]
    pub(super) fn new(rect: Rectangle) -> Self {
        Self(rect)
    }

    #[inline]
    pub fn rect(self) -> Rectangle {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintRect(Rectangle);

impl PaintRect {
    #[inline]
    pub(super) fn new(rect: Rectangle) -> Self {
        Self(rect)
    }

    #[inline]
    pub fn rect(self) -> Rectangle {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineActionKind {
    Link,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineAction {
    pub target: Id,
    pub kind: InlineActionKind,
    pub href: Option<Arc<str>>,
}

/// Layout-owned text decoration metadata for one inline text fragment.
///
/// The geometry is finalized by paint from the fragment rectangle and
/// baseline. Thickness and offset are deterministic CSS-px values derived
/// from inline metrics when the text fragment is created.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlineTextDecoration {
    pub line: TextDecorationLine,
    pub color: (u8, u8, u8, u8),
    pub font_size_px: f32,
    pub thickness: f32,
    pub underline_offset: f32,
}

/// The logical content carried by a placed line fragment.
pub enum InlineFragment<'style_tree, 'dom> {
    Text {
        /// Enclosing generated container for painting a flattened DOM run.
        container: Option<crate::BoxId>,
        /// Generated text-run box. Control values have no document source.
        source: Option<crate::BoxId>,
        text: String,
        style: &'style_tree ComputedStyle,
        decoration: Option<InlineTextDecoration>,
        action: Option<InlineAction>,
    },
    /// One slice of a non-replaced inline box, ordered before its descendants.
    Container {
        layout: &'style_tree LayoutBox<'style_tree, 'dom>,
        /// These flags identify the slices that carry the inline-start and
        /// inline-end margin, border and padding.
        first: bool,
        last: bool,
    },
    Box {
        /// Style of the inline box (for color, etc.).
        style: &'style_tree ComputedStyle,
        action: Option<InlineAction>,
        /// Source box for a document inline-block.
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>,
    },
    Replaced {
        style: &'style_tree ComputedStyle,
        kind: ReplacedKind,
        action: Option<InlineAction>,
        /// Source box for a document replaced element.
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>,
    },
}

/// A placed fragment of inline content on one line.
pub struct LineFragment<'style_tree, 'dom> {
    pub kind: InlineFragment<'style_tree, 'dom>,
    /// Layout bounds, usually the margin box for atomic inlines. For a
    /// container slice these span its descendants and their advances.
    pub advance_rect: AdvanceRect,
    /// Rect used for painting/hit-testing (typically border-box for inline boxes).
    pub paint_rect: PaintRect,
    /// Optional mapping back to a source text byte range (start, end).
    ///
    /// This is `None` for DOM-driven inline layout, but can be populated by
    /// host controls like `<textarea>` that lay out their own internal text.
    pub source_range: Option<(usize, usize)>,
    /// Signed distance from the advance rectangle's top edge to the baseline (CSS px).
    pub ascent: f32,
    /// Signed distance from the baseline to the advance rectangle's bottom edge (CSS px).
    pub descent: f32,
    /// Absolute baseline in layout coordinates (CSS px).
    pub baseline: f32,
}

impl LineFragment<'_, '_> {
    pub(super) fn vertical_alignment(&self) -> VerticalAlign {
        match &self.kind {
            InlineFragment::Box { style, .. } | InlineFragment::Replaced { style, .. } => {
                style.vertical_align()
            }
            _ => VerticalAlign::Baseline,
        }
    }

    /// Baseline anchored to the projected fragment. At large origins its
    /// rounding can differ from the shared line baseline. Paint can use this
    /// anchor for adornments that have to follow the projected fragment.
    pub fn paint_baseline(&self) -> f32 {
        (self.advance_rect.rect().y + self.ascent).clamp(-f32::MAX, f32::MAX)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LineEnd {
    SoftWrap,
    ForcedBreak,
    EndOfContent,
}

/// One horizontal line of inline content. Width records occupied advance
/// and may exceed the available inline size for unbreakable content.
pub struct LineBox<'style_tree, 'dom> {
    pub fragments: Vec<LineFragment<'style_tree, 'dom>>,
    pub rect: Rectangle,
    /// Line baseline in layout coordinates (CSS px).
    pub baseline: f32,
    /// Distances above and below the baseline, before projecting its position.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    pub(crate) end: LineEnd,
    pub(crate) float_available: Option<Rectangle>,
    pub(crate) alignment_offset: f32,
    /// Optional mapping back to the source text byte range (start, end) covered by this line.
    pub source_range: Option<(usize, usize)>,
}
