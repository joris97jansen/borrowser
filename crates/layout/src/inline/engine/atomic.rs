use css::ComputedStyle;

use crate::replaced::length::{image_metrics, image_outer_size};
use crate::{CssPx, FlowMargins, LayoutBox, Rectangle, ReplacedKind};

use super::super::geometry::{BorderBoxSize, Pos, split_margin_and_paint_rect};
use super::super::metrics::{
    inline_block_baseline_metrics_placeholder_bottom_edge, replaced_baseline_metrics_bottom_edge,
};
use super::super::tokens::InlineContext;
use super::super::types::{AdvanceRect, InlineFragment, LineFragment};
use super::state::InlineLayoutEngine;

impl<'m, 'style_tree, 'dom> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    pub(super) fn box_fragment(
        &self,
        width: f32,
        height: f32,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>,
    ) -> LineFragment<'style_tree, 'dom> {
        let margins = FlowMargins::from_box_metrics(style.box_metrics())
            .expect("computed style must materialize finite flow margins");
        let advance_height = margins
            .margin_box_block_size(css_px_from_size(height))
            .get();

        let metrics = inline_block_baseline_metrics_placeholder_bottom_edge(advance_height);
        let (advance_rect, paint_rect) = split_margin_and_paint_rect(
            Pos { x: 0.0, y: 0.0 },
            BorderBoxSize { width, height },
            margins,
        );

        LineFragment {
            kind: InlineFragment::Box {
                style,
                action: ctx.to_action(),
                layout,
            },
            advance_rect,
            paint_rect,
            source_range: None,
            ascent: metrics.ascent,
            descent: metrics.descent(),
            baseline: 0.0,
        }
    }

    pub(super) fn replaced_fragment(
        &self,
        width: f32,
        height: f32,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        kind: ReplacedKind,
        layout: Option<&'style_tree LayoutBox<'style_tree, 'dom>>,
    ) -> LineFragment<'style_tree, 'dom> {
        let edges = if kind == ReplacedKind::Img {
            image_metrics(style.box_metrics())
        } else {
            style.box_metrics()
        };
        let margins = FlowMargins::from_box_metrics(edges)
            .expect("computed style must materialize finite flow margins");
        let (advance_width, advance_height) = if kind == ReplacedKind::Img {
            (
                image_outer_size(width, edges.margin_left, edges.margin_right),
                image_outer_size(height, edges.margin_top, edges.margin_bottom),
            )
        } else {
            let width = css_px_from_size(width);
            let height = css_px_from_size(height);
            (
                margins.margin_box_inline_size(width).get(),
                margins.margin_box_block_size(height).get(),
            )
        };

        let metrics = replaced_baseline_metrics_bottom_edge(advance_height);
        let (advance_rect, paint_rect) = split_margin_and_paint_rect(
            Pos { x: 0.0, y: 0.0 },
            BorderBoxSize { width, height },
            margins,
        );
        // Keep the fragment's margin box identical to the advance used for
        // wrapping and baseline placement, including rounded image margins.
        let advance_rect = AdvanceRect::new(Rectangle {
            width: advance_width,
            height: advance_height,
            ..advance_rect.rect()
        });

        LineFragment {
            kind: InlineFragment::Replaced {
                style,
                kind,
                action: ctx.to_action(),
                layout,
            },
            advance_rect,
            paint_rect,
            source_range: None,
            ascent: metrics.ascent,
            descent: metrics.descent(),
            baseline: 0.0,
        }
    }
}

fn css_px_from_size(value: f32) -> CssPx {
    assert!(
        value.is_finite(),
        "atomic inline size must be finite: {value}"
    );
    CssPx::new(value.max(0.0)).expect("atomic inline size must be finite")
}
