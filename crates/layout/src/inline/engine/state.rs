use css::{
    ComputedStyle,
    values::{TextAlign, VerticalAlign, WhiteSpace},
};

use crate::float::FloatExclusions;
use crate::{Rectangle, TextMeasurer};

use super::super::metrics::{FragmentMetrics, LineMetrics, compute_strut_metrics};
use super::super::options::InlineLayoutOptions;
use super::super::progress::{FittingAdvance, Progress};
use super::super::tokens::InlineToken;
use super::super::types::{LineBox, LineFragment};
use super::document::OpenInline;
use super::line::InlineOffset;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LineOutput {
    All,
    Paint,
    Content,
    Height,
}

pub(super) struct DocumentFlow {
    pub(super) white_space: WhiteSpace,
    pub(super) text_align: TextAlign,
    pub(super) rect: Rectangle,
    pub(super) top: Progress,
    pub(super) inline: FittingAdvance,
    pub(super) inline_start: f32,
    pub(super) inline_size: f32,
}

pub(super) struct InlineLayoutEngine<'m, 'style_tree, 'dom> {
    pub(super) measurer: &'m dyn TextMeasurer,
    pub(super) options: InlineLayoutOptions,
    pub(super) line_start_x: f32,
    pub(super) max_x: f32,
    pub(super) bottom_limit: Option<f32>,
    pub(super) document: Option<DocumentFlow>,
    pub(super) break_trace: Option<String>,
    pub(super) line_floats: FloatExclusions<'m>,
    pub(super) measured_height: f32,
    pub(super) first_baseline: Option<f32>,
    pub(super) output: LineOutput,
    pub(super) base_line_height: f32,
    pub(super) base_strut: FragmentMetrics,
    pub(super) lines: Vec<LineBox<'style_tree, 'dom>>,
    pub(super) line_fragments: Vec<LineFragment<'style_tree, 'dom>>,
    // The local advance of each fragment when this line may shift on alignment.
    pub(super) pending_inline_positions: Vec<Progress>,
    pub(super) cursor_x: f32,
    pub(super) cursor_y: f32,
    pub(super) line_metrics: LineMetrics,
    pub(super) is_first_in_line: bool,
    pub(super) current_line_start_idx: usize,
    pub(super) line_source_start: Option<usize>,
    pub(super) line_source_end: Option<usize>,
    pub(super) open_inlines: Vec<OpenInline<'style_tree, 'dom>>,
    // Indices into the open-inline stack. Only the placed prefix has a
    // fragment on this line. Undecorated ancestors need no continuation work.
    pub(super) slice_owners: Vec<usize>,
    pub(super) placed_slices: usize,
    pub(super) stopped: bool,
}

// Consuming a token or a nonempty UTF-8 prefix makes progress even when a
// valid zero advance leaves the cursor in place.
pub(super) fn measure_inline_advance(
    measurer: &dyn TextMeasurer,
    text: &str,
    style: &ComputedStyle,
) -> f32 {
    normalize_inline_advance(measurer, style, measurer.measure(text, style))
}

pub(super) fn normalize_inline_advance(
    measurer: &dyn TextMeasurer,
    style: &ComputedStyle,
    width: f32,
) -> f32 {
    if width.is_finite() && width > 0.0 {
        width
    } else if width == 0.0 && measurer.accepts_zero_advance(style) {
        0.0
    } else {
        1.0
    }
}

impl<'m, 'style_tree, 'dom> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    pub(super) fn new(
        measurer: &'m dyn TextMeasurer,
        rect: Rectangle,
        block_style: &'style_tree ComputedStyle,
        options: InlineLayoutOptions,
        height: Option<f32>,
    ) -> Self {
        let padding = options.padding;
        let available_height = height.map(|h| h - 2.0 * padding);
        let (base_line_height, base_strut) =
            compute_strut_metrics(measurer, block_style, available_height);
        let line_start_x = rect.x + padding;

        Self {
            measurer,
            options,
            line_start_x,
            max_x: rect.x + rect.width - padding,
            bottom_limit: available_height.map(|h| rect.y + padding + h),
            document: None,
            break_trace: None,
            line_floats: FloatExclusions::default(),
            measured_height: 0.0,
            first_baseline: None,
            output: LineOutput::All,
            base_line_height,
            base_strut,
            lines: Vec::new(),
            line_fragments: Vec::new(),
            pending_inline_positions: Vec::new(),
            cursor_x: line_start_x,
            cursor_y: rect.y + padding,
            line_metrics: LineMetrics::new(base_strut),
            is_first_in_line: true,
            current_line_start_idx: 0,
            line_source_start: None,
            line_source_end: None,
            open_inlines: Vec::new(),
            slice_owners: Vec::new(),
            placed_slices: 0,
            stopped: false,
        }
    }

    pub(super) fn for_document(
        measurer: &'m dyn TextMeasurer,
        rect: Rectangle,
        block_style: &'style_tree ComputedStyle,
        height: Option<f32>,
    ) -> Self {
        Self::for_document_with_options(
            measurer,
            rect,
            block_style,
            height,
            InlineLayoutOptions::html_defaults(),
        )
    }

    pub(super) fn for_document_with_options(
        measurer: &'m dyn TextMeasurer,
        rect: Rectangle,
        block_style: &'style_tree ComputedStyle,
        height: Option<f32>,
        options: InlineLayoutOptions,
    ) -> Self {
        let mut engine = Self::new(measurer, rect, block_style, options, height);
        engine.document = Some(DocumentFlow {
            white_space: block_style.white_space(),
            text_align: block_style.text_align(),
            rect,
            top: Progress::default().plus(options.padding),
            inline: FittingAdvance::default(),
            inline_start: 0.0,
            inline_size: rect.width,
        });
        // Atomic placement compares both insets and line progress to the
        // full content height. Absolute coordinates are only for output.
        engine.bottom_limit = height;
        engine.cursor_x = 0.0;
        engine.cursor_y = 0.0;
        engine.reset_inline_cursor();
        engine
    }

    pub(super) fn reset_inline_cursor(&mut self) {
        if let Some(flow) = &mut self.document {
            flow.inline = FittingAdvance::default();
            flow.inline_start = 0.0;
            flow.inline_size = flow.rect.width;
        } else {
            self.cursor_x = self.line_start_x;
        }
    }

    pub(super) fn push_fragment(
        &mut self,
        mut fragment: LineFragment<'style_tree, 'dom>,
        hangs: bool,
    ) {
        let advance = fragment.advance_rect.rect();
        let alignment = if self.document.is_some() {
            self.resume_inlines();
            let flow = self.document.as_mut().expect("document flow");
            let position = flow.inline.full;
            flow.inline = flow.inline.text(advance.width, hangs);
            if self.output != LineOutput::Height {
                self.prepare_inline_projection(&mut fragment, position);
            }
            fragment.vertical_alignment()
        } else {
            self.cursor_x += advance.width;
            VerticalAlign::Baseline
        };

        self.is_first_in_line = false;
        self.line_metrics.include(
            FragmentMetrics {
                ascent: fragment.ascent,
                height: advance.height,
            },
            alignment,
        );
        self.note_source_range(fragment.source_range);
        if self.output != LineOutput::Height {
            self.line_fragments.push(fragment);
        }
    }

    pub(super) fn prepare_inline_projection(
        &mut self,
        fragment: &mut LineFragment<'_, '_>,
        position: Progress,
    ) {
        let flow = self.document.as_ref().expect("document flow");
        if flow.may_shift() {
            self.pending_inline_positions.push(position);
        } else {
            flow.project_inline(fragment, position, self.options.padding, InlineOffset::None);
        }
    }

    pub(super) fn layout(mut self, tokens: Vec<InlineToken<'style_tree, 'dom>>) -> Self {
        if self.document.is_some() {
            self.layout_document(tokens);
        } else {
            for token in tokens {
                if self.stopped {
                    break;
                }
                match token {
                    InlineToken::Space {
                        style,
                        ctx,
                        source_range,
                        ..
                    } => {
                        self.layout_space_token(style, ctx, source_range);
                    }
                    InlineToken::Word {
                        text,
                        style,
                        ctx,
                        source_range,
                    } => {
                        self.layout_word_token(text, style, ctx, source_range);
                    }
                    InlineToken::HardBreak { source_range } => self.layout_hard_break(source_range),
                    _ => unreachable!("text controls have only text and breaks"),
                }
            }
        }

        self.flush_final_line();
        self
    }
}
