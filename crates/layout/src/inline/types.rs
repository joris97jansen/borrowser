use crate::{LayoutBox, Rectangle, ReplacedKind};
use css::{ComputedStyle, TextDecorationLine};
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

/// The logical content carried by a line fragment.
/// - `Text` is inline text
/// - `Box` is inline-level replaced/box content (e.g., inline-block)
pub enum InlineFragment<'style_tree, 'dom> {
    Text {
        /// Enclosing generated container for painting a flattened DOM run.
        container: Option<crate::BoxId>,
        text: String,
        style: &'style_tree ComputedStyle,
        decoration: Option<InlineTextDecoration>,
        action: Option<InlineAction>,
    },
    Box {
        /// Style of the inline box (for color, etc.).
        style: &'style_tree ComputedStyle,
        action: Option<InlineAction>,
        /// Layout box for this inline-level box, if we have one.
        /// - `Some(..)` in the painting path
        /// - `None` in the height computation path
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>,
    },
    Replaced {
        style: &'style_tree ComputedStyle,
        kind: ReplacedKind,
        action: Option<InlineAction>,
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>, // usually None; future-proof (e.g. <button>)
    },
}

// One fragment of text within a line (later this can be per <span>, <a>, etc.)
pub struct LineFragment<'style_tree, 'dom> {
    pub kind: InlineFragment<'style_tree, 'dom>,
    /// Rect used for inline layout advance (typically margin-box for inline boxes).
    pub advance_rect: AdvanceRect,
    /// Rect used for painting/hit-testing (typically border-box for inline boxes).
    pub paint_rect: PaintRect,
    /// Optional mapping back to a source text byte range (start, end).
    ///
    /// This is `None` for DOM-driven inline layout, but can be populated by
    /// host controls like `<textarea>` that lay out their own internal text.
    pub source_range: Option<(usize, usize)>,
    /// Distance from the fragment top edge to its baseline (CSS px).
    pub ascent: f32,
    /// Distance from the baseline to the fragment bottom edge (CSS px).
    pub descent: f32,
    /// Additional baseline shift applied during final positioning (CSS px).
    ///
    /// This is a forward-compatible hook for CSS `vertical-align` (e.g. `super`,
    /// `sub`, `middle`, `top`, explicit lengths, etc).
    ///
    /// The fragment baseline in layout coordinates is
    /// `advance_rect.rect().y + ascent + baseline_shift`.
    pub baseline_shift: f32,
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
    /// Optional mapping back to the source text byte range (start, end) covered by this line.
    pub source_range: Option<(usize, usize)>,
}
