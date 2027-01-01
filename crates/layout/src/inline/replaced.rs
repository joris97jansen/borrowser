use css::{ComputedStyle, Length, LengthPercentage};

use crate::{BoxKind, CssPx, LayoutBox, ReplacedKind, SignedCssPx, TextMeasurer};

use crate::replaced::size::{image_space, resolve_image};

use super::{button::button_label_from_layout, dom_attrs::get_attr};

pub(super) fn select_intrinsic_width(measurer: &dyn TextMeasurer, style: &ComputedStyle) -> f32 {
    // Use a stable default that reserves room for the disclosure indicator.
    8.0 * measurer.measure("0", style).max(4.0) + 22.0
}

pub(crate) fn resolve_replaced_width_px(
    style: &ComputedStyle,
    available_width: f32,
    intrinsic_width: f32,
) -> f32 {
    let mut w = intrinsic_width.max(0.0);

    // CSS width wins (px-only in Phase 1)
    if let Some(px) = non_negative_px(style.width()) {
        w = px;
    }

    // Clamp with min/max-width (px-only)
    if let Some(min_px) = non_negative_px(style.min_width()) {
        w = w.max(min_px);
    }
    if let Some(max_px) = non_negative_px(style.max_width()) {
        w = w.min(max_px);
    }

    // Final clamp to available inline space
    w = w.min(available_width.max(0.0));

    w.max(0.0)
}

pub(crate) fn size_replaced_inline_children<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    parent: &mut LayoutBox<'style_tree, 'dom>,
    content_x: f32,
    content_top: f32,
    content_width: f32,
) {
    for child in &mut parent.children {
        if !child.flow_participation().contributes_to_parent_flow() {
            continue;
        }

        match child.kind {
            BoxKind::ReplacedInline => {
                // Position relative to this block's content box.
                let margins = child.flow_margins();
                let child_inline = margins.apply_to_child_inline_axis(
                    signed_px_from_finite(content_x, "replaced inline content x"),
                    css_px_from_nonnegative(content_width, "replaced inline content width"),
                );
                let child_x = child_inline.border_inline_start().get();
                let child_y = margins
                    .apply_block_start(signed_px_from_finite(
                        content_top,
                        "replaced inline content top",
                    ))
                    .get();
                let available_width = child_inline.available_inline_size().get();

                child.rect.x = child_x;
                child.rect.y = child_y;

                let kind = child.replaced.expect("ReplacedInline must have kind");

                match kind {
                    ReplacedKind::Img => {
                        resolve_image(
                            child.style,
                            child.replaced_intrinsic.unwrap_or_default(),
                            // The resolver deducts both margins and edges
                            // together, keeping the percentage basis intact.
                            image_space(Some(content_width), Some(content_width)),
                            true,
                            [None; 2],
                        )
                        .apply(child);
                    }

                    ReplacedKind::InputText => {
                        // Intrinsic width from size= attribute (default ~20)
                        let size_chars: u32 = get_attr(child.node.node, "size")
                            .and_then(|s| s.trim().parse::<u32>().ok())
                            .filter(|n| *n > 0)
                            .unwrap_or(20);

                        let avg_char_w = measurer.measure("0", child.style).max(4.0);
                        let fudge = 8.0;
                        let intrinsic_w = (size_chars as f32) * avg_char_w + fudge;

                        let w =
                            resolve_replaced_width_px(child.style, available_width, intrinsic_w);

                        // Height from line-height + padding (sane minimum)
                        let bm = child.style.box_metrics();
                        let line_h = crate::used_line_height(measurer, child.style);
                        let pad_y = (bm.padding_top + bm.padding_bottom).max(4.0);

                        let mut h = (line_h + pad_y).max(18.0);

                        if let Some(px) = non_negative_px(child.style.height()) {
                            h = px;
                        }

                        child.rect.width = w;
                        child.rect.height = h;
                    }

                    ReplacedKind::TextArea => {
                        // Intrinsic size from cols/rows attributes (defaults: 20x2).
                        let cols: u32 = get_attr(child.node.node, "cols")
                            .and_then(|s| s.trim().parse::<u32>().ok())
                            .filter(|n| *n > 0)
                            .unwrap_or(20);
                        let rows: u32 = get_attr(child.node.node, "rows")
                            .and_then(|s| s.trim().parse::<u32>().ok())
                            .filter(|n| *n > 0)
                            .unwrap_or(2);

                        let avg_char_w = measurer.measure("0", child.style).max(4.0);
                        let fudge_x = 8.0;
                        let intrinsic_w = (cols as f32) * avg_char_w + fudge_x;

                        let w =
                            resolve_replaced_width_px(child.style, available_width, intrinsic_w);

                        let bm = child.style.box_metrics();
                        let line_h = crate::used_line_height(measurer, child.style);
                        let pad_y = (bm.padding_top + bm.padding_bottom).max(8.0);

                        let intrinsic_h = ((rows as f32) * line_h + pad_y).max(36.0);

                        let mut h = intrinsic_h;
                        if let Some(px) = non_negative_px(child.style.height()) {
                            h = px;
                        }

                        child.rect.width = w;
                        child.rect.height = h;
                    }

                    ReplacedKind::InputCheckbox | ReplacedKind::InputRadio => {
                        // UA-ish intrinsic size that tracks the current font size.
                        let Length::Px(font_px) = child.style.font_size();
                        let intrinsic = font_px.max(12.0);

                        let width_px = non_negative_px(child.style.width());
                        let height_px = non_negative_px(child.style.height());

                        let desired_w = width_px.or(height_px).unwrap_or(intrinsic);
                        let w = resolve_replaced_width_px(child.style, available_width, desired_w);

                        // Keep the control square unless a height is explicitly specified.
                        let h = height_px.unwrap_or(w);

                        child.rect.width = w.max(1.0);
                        child.rect.height = h.max(1.0);
                    }

                    ReplacedKind::Select => {
                        let intrinsic_width = select_intrinsic_width(measurer, child.style);
                        child.rect.width = resolve_replaced_width_px(
                            child.style,
                            available_width,
                            intrinsic_width,
                        );
                        let intrinsic_height =
                            (crate::used_line_height(measurer, child.style) + 10.0).max(18.0);
                        child.rect.height =
                            non_negative_px(child.style.height()).unwrap_or(intrinsic_height);
                    }

                    ReplacedKind::Button => {
                        // Measure label text from subtree.
                        let label = button_label_from_layout(child);
                        let text_w = measurer.measure(&label, child.style);

                        let bm = child.style.box_metrics();

                        // UA-ish defaults. (Your CSS padding still applies; these are just floors.)
                        let pad_l = bm.padding_left.max(8.0);
                        let pad_r = bm.padding_right.max(8.0);
                        let pad_t = bm.padding_top.max(4.0);
                        let pad_b = bm.padding_bottom.max(4.0);

                        let line_h = crate::used_line_height(measurer, child.style);

                        // Intrinsic is text + padding (+ a tiny border fudge).
                        let intrinsic_w = (text_w + pad_l + pad_r + 2.0).max(24.0);
                        let intrinsic_h = (line_h + pad_t + pad_b + 2.0).max(18.0);

                        // Buttons do not have an intrinsic aspect ratio like images do.
                        // Keep their height stable even when width is clamped.
                        let mut w = intrinsic_w;
                        if let Some(px) = non_negative_px(child.style.width()) {
                            w = px;
                        }

                        if let Some(min_px) = non_negative_px(child.style.min_width()) {
                            w = w.max(min_px);
                        }
                        if let Some(max_px) = non_negative_px(child.style.max_width()) {
                            w = w.min(max_px);
                        }

                        // Final clamp to available inline space.
                        w = w.min(available_width.max(0.0));

                        let mut h = intrinsic_h;
                        if let Some(px) = non_negative_px(child.style.height()) {
                            h = px;
                        }

                        child.rect.width = w.max(1.0);
                        child.rect.height = h.max(1.0);
                    }
                }
            }

            BoxKind::Inline => {
                // Replaced inline elements can be nested inside inline containers such as
                // `<span>`.
                // They still size relative to the containing block's content box.
                size_replaced_inline_children(
                    measurer,
                    child,
                    content_x,
                    content_top,
                    content_width,
                );
            }

            BoxKind::InlineBlock => {
                // Leave this alone: inline-block establishes its own formatting context
                // and will get its own recompute pass elsewhere.
            }

            BoxKind::Block => {
                // Block children don't participate in this block's inline formatting.
            }
        }
    }
}

fn css_px_from_nonnegative(value: f32, label: &str) -> CssPx {
    CssPx::new(value.max(0.0)).unwrap_or_else(|| panic!("{label} must be finite: {value}"))
}

fn signed_px_from_finite(value: f32, label: &str) -> SignedCssPx {
    SignedCssPx::new(value).unwrap_or_else(|| panic!("{label} must be finite: {value}"))
}

fn non_negative_px(value: Option<LengthPercentage>) -> Option<f32> {
    match value {
        Some(LengthPercentage::Length(Length::Px(px))) if px >= 0.0 => Some(px),
        _ => None,
    }
}
