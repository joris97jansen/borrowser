use super::intrinsic::{ImageFallback, IntrinsicSize};
use super::length::{LIMIT, Range, image_available_width, image_metrics};
use crate::{
    AvailableSize, AvailableSpace, AxisSizeConstraints, ConstraintSpace, ContainingSize, CssPx,
    LayoutBox, ResolvedAxisSize, SizeAxis, SizeResolutionReason as Reason, StyleMaximumSize,
    StyleMinimumSize, StylePreferredSize, StyleSizeInputs, UsedAxisSize, UsedContentSize,
};
use css::ComputedStyle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RatioSource {
    Natural,
    Hint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ImageSizing {
    pub inline: ResolvedAxisSize,
    pub block: ResolvedAxisSize,
    pub fallback: Option<ImageFallback>,
    pub ratio: Option<(RatioSource, [u32; 2])>,
    pub range: Range,
    pub basis: [AvailableSize; 2],
    pub transferred: [bool; 2],
}

impl ImageSizing {
    pub fn apply(self, node: &mut LayoutBox<'_, '_>) {
        node.rect.width = self.inline.border().get();
        node.rect.height = self.block.border().get();
        node.used_content_size = Some(UsedContentSize::new(
            self.inline.content(),
            self.block.content(),
        ));
        node.image_sizing = Some(self);
    }
}

pub(crate) fn image_space(containing: Option<f32>, available: Option<f32>) -> ConstraintSpace {
    let size = |v: Option<f32>| {
        v.and_then(AvailableSize::definite)
            .unwrap_or(AvailableSize::Indefinite)
    };
    ConstraintSpace::from_containing_size(ContainingSize::new(
        None,
        size(containing),
        AvailableSize::Indefinite,
    ))
    .with_available_space(AvailableSpace::new(
        size(available),
        AvailableSize::Indefinite,
    ))
}

fn preferred(
    value: StylePreferredSize,
    basis: AvailableSize,
    range: &mut Range,
) -> (Option<CssPx>, Reason) {
    match value {
        StylePreferredSize::Auto => (None, Reason::AutoContentBased),
        StylePreferredSize::Length(px) => {
            (range.component(px.get().into()), Reason::DefiniteLength)
        }
        StylePreferredSize::Percentage(p) => match range.percentage(p, basis) {
            Some(px) => (Some(px), Reason::PercentageOfDefiniteContainingBlock),
            None => (None, Reason::DeferredIndefinitePercentage),
        },
    }
}

fn automatic_reason(reason: Reason, transfer: bool, natural: bool) -> Reason {
    if reason == Reason::DeferredIndefinitePercentage {
        reason
    } else if transfer {
        Reason::IntrinsicAspectRatioTransfer
    } else if natural {
        Reason::IntrinsicPreferredSize
    } else {
        Reason::AutoContentBased
    }
}

fn inline_limits(
    axis: crate::AxisStyleSizeInput,
    basis: AvailableSize,
    range: &mut Range,
) -> (Option<CssPx>, Option<CssPx>) {
    let min = match axis.min() {
        StyleMinimumSize::Auto => None,
        StyleMinimumSize::Length(v) => range.component(v.get().into()),
        StyleMinimumSize::Percentage(p) => range.percentage(p, basis),
    };
    let max = match axis.max() {
        StyleMaximumSize::None => None,
        StyleMaximumSize::Length(v) => range.component(v.get().into()),
        StyleMaximumSize::Percentage(p) => range.percentage(p, basis),
    };
    (min, max)
}

// Flex resolves the main-axis basis and constraints before the image leaf
// receives its forced sizes. Use the same checked components in both passes.
pub(crate) fn flex_image_inputs(style: &ComputedStyle, basis: AvailableSize) -> StyleSizeInputs {
    let inputs = StyleSizeInputs::for_image(style);
    let mut range = Range::default();
    let axis = inputs.inline();
    let width = preferred(axis.preferred(), basis, &mut range).0;
    let (min, max) = inline_limits(axis, basis, &mut range);
    StyleSizeInputs::new(
        crate::AxisStyleSizeInput::new(
            width.map_or(StylePreferredSize::Auto, StylePreferredSize::Length),
            min.map_or(StyleMinimumSize::Auto, StyleMinimumSize::Length),
            max.map_or(StyleMaximumSize::None, StyleMaximumSize::Length),
        ),
        inputs.block(),
        inputs.box_metrics(),
    )
}

/// A rounded border size cannot recover the original content. Keep it when
/// flex leaves the axis alone. Otherwise subtract the same edge total that
/// the distributed sizing resolver will add after applying constraints.
pub(crate) fn image_flex_content(
    basis: ResolvedAxisSize,
    target: CssPx,
    edges: f64,
    range: &mut Range,
) -> CssPx {
    if target == basis.border() {
        return basis.content().value();
    }
    let content = f64::from(target.get()) - edges;
    range
        .component(content.max(0.0))
        .expect("finite flex sizes and bounded image edges")
}

/// Atomic available space is the width offered before image margins.
/// Forced flex sizes already include their own edge expansion.
pub(crate) fn resolve_image(
    style: &ComputedStyle,
    intrinsic: IntrinsicSize,
    space: ConstraintSpace,
    atomic: bool,
    forced: [Option<ResolvedAxisSize>; 2],
) -> ImageSizing {
    resolve_image_with_inputs(
        style,
        intrinsic,
        space,
        atomic,
        forced,
        StyleSizeInputs::for_image(style),
    )
}

/// Flex's content basis ignores the preferred main size while retaining
/// the image's opposite-axis size, natural dimensions and ratio.
pub(crate) fn flex_image_basis(
    node: &LayoutBox<'_, '_>,
    space: ConstraintSpace,
    main_axis: SizeAxis,
    use_preferred: bool,
    cross_size: Option<ResolvedAxisSize>,
) -> ImageSizing {
    let style = StyleSizeInputs::for_image(node.style);
    let automatic = |axis: crate::AxisStyleSizeInput| {
        crate::AxisStyleSizeInput::new(StylePreferredSize::Auto, axis.min(), axis.max())
    };
    let style = match (main_axis, use_preferred) {
        (_, true) => style,
        (SizeAxis::Inline, false) => StyleSizeInputs::new(
            automatic(style.inline()),
            style.block(),
            style.box_metrics(),
        ),
        (SizeAxis::Block, false) => StyleSizeInputs::new(
            style.inline(),
            automatic(style.block()),
            style.box_metrics(),
        ),
    };
    let forced = match main_axis {
        SizeAxis::Inline => [None, cross_size],
        SizeAxis::Block => [cross_size, None],
    };
    resolve_image_with_inputs(
        node.style,
        node.replaced_intrinsic.unwrap_or_default(),
        space,
        false,
        forced,
        style,
    )
}

fn resolve_image_with_inputs(
    style: &ComputedStyle,
    intrinsic: IntrinsicSize,
    space: ConstraintSpace,
    atomic: bool,
    forced: [Option<ResolvedAxisSize>; 2],
    inputs: StyleSizeInputs,
) -> ImageSizing {
    let edges = image_metrics(style.box_metrics());
    let mut range = Range {
        bounded: edges != style.box_metrics(),
        ..Range::default()
    };
    let basis = [
        space.containing_size().inline_size(),
        space.containing_size().block_size(),
    ];
    let (width, mut wr) = preferred(inputs.inline().preferred(), basis[0], &mut range);
    let (height, mut hr) = preferred(inputs.block().preferred(), basis[1], &mut range);
    let height = forced[1].map(|s| s.content().value()).or(height);
    let ratio = intrinsic
        .ratio()
        .map(|r| (RatioSource::Natural, r))
        .or_else(|| style.image_ratio().map(|r| (RatioSource::Hint, r)));
    let factor = ratio.map(|(_, [w, h])| f64::from(w) / f64::from(h));
    let natural = intrinsic.dimensions().filter(|pair| {
        pair.iter()
            .all(|v| *v <= f64::from(LIMIT) && *v as f32 > 0.0)
    });
    let fallback = match intrinsic {
        IntrinsicSize::Natural { .. } if natural.is_some() => None,
        IntrinsicSize::Natural { .. } => {
            range.unavailable = true;
            Some(ImageFallback::ScaleOutOfRange)
        }
        IntrinsicSize::RatioOnly { reason, .. } | IntrinsicSize::Unavailable(reason) => {
            Some(reason)
        }
    };
    let [nw, nh] = natural.unwrap_or([300.0, 150.0]);
    let mut transferred = [false; 2];
    // Keep the automatic preferred width for comparison even when flex
    // supplies the final inline size. It may have left the basis unchanged.
    let preferred_width = width.unwrap_or_else(|| {
        let transfer = match (height, factor) {
            (Some(h), Some(r)) if forced[0].is_none() => Some(f64::from(h.get()) * r),
            (None, Some(r)) if natural.is_none() => Some((nh * r).min(nw)),
            _ => None,
        };
        let result = transfer.and_then(|v| range.component(v));
        transferred[0] = forced[0].is_none() && result.is_some();
        wr = automatic_reason(wr, transferred[0], natural.is_some());
        result.unwrap_or_else(|| CssPx::new(nw as f32).expect("validated natural or default width"))
    });
    let (min, max) = inline_limits(inputs.inline(), basis[0], &mut range);
    let horizontal = inputs.box_metrics().image_inline_edges();
    let vertical = inputs.box_metrics().image_block_edges();
    let available = space
        .available_inline_size()
        .definite_value()
        .filter(|_| atomic && forced[0].is_none())
        .map(|offered| image_available_width(offered, edges));
    let (w, adjustment) =
        AxisSizeConstraints::new(min, max).clamp_with_available_space(preferred_width, available);
    let inline = forced[0].unwrap_or_else(|| {
        ResolvedAxisSize::for_image(
            UsedAxisSize::constrained(preferred_width, wr, w, adjustment),
            horizontal,
        )
    });
    let h = height.unwrap_or_else(|| {
        // Fit each automatic axis independently. Transferring a rounded
        // fitted width back to height can move an exact fit by one ULP.
        let used_width = inline.content().value();
        let result = match factor {
            Some(r) if width.is_some() || used_width != preferred_width => {
                range.component(f64::from(used_width.get()) / r)
            }
            Some(r) if natural.is_none() => range.component((nw / r).min(nh)),
            _ => None,
        };
        transferred[1] = result.is_some();
        hr = automatic_reason(hr, transferred[1], natural.is_some());
        result
            .unwrap_or_else(|| CssPx::new(nh as f32).expect("validated natural or default height"))
    });
    let block = forced[1].unwrap_or_else(|| {
        ResolvedAxisSize::for_image(UsedAxisSize::unconstrained(h, hr), vertical)
    });
    ImageSizing {
        inline,
        block,
        fallback,
        ratio,
        range,
        basis,
        transferred,
    }
}

pub(crate) fn intrinsic_image(node: &LayoutBox<'_, '_>) -> ImageSizing {
    resolve_image(
        node.style,
        node.replaced_intrinsic.unwrap_or_default(),
        image_space(None, None),
        false,
        [None; 2],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppliedSizeConstraint;
    use css::{ComputedValue, Length, LengthPercentage, PropertyId};

    fn compute_replaced_size(
        style: &ComputedStyle,
        intrinsic: IntrinsicSize,
        available: Option<f32>,
    ) -> (f32, f32) {
        let size = resolve_image(
            style,
            intrinsic,
            image_space(available, available),
            true,
            [None; 2],
        );
        (size.inline.border().get(), size.block.border().get())
    }

    fn style_with(property: PropertyId, value: ComputedValue) -> ComputedStyle {
        ComputedStyle::initial()
            .with_property(property, value)
            .unwrap_or_else(|error| panic!("failed to build test style: {error}"))
    }

    fn assert_close(a: f32, b: f32) {
        let eps = 0.001;
        assert!((a - b).abs() <= eps, "expected {a} ≈ {b}");
    }

    #[test]
    fn intrinsic_size_clamps_preserving_ratio() {
        let style = ComputedStyle::initial();
        let intrinsic = IntrinsicSize::raster([200, 100]); // 2:1

        let (w, h) = compute_replaced_size(&style, intrinsic, Some(100.0));
        assert_close(w, 100.0);
        assert_close(h, 50.0);
    }

    #[test]
    fn width_only_computes_height_from_ratio() {
        let style = style_with(
            PropertyId::Width,
            ComputedValue::LengthPercentageOrAuto(Some(LengthPercentage::Length(Length::Px(
                120.0,
            )))),
        );

        let intrinsic = IntrinsicSize::raster([200, 100]); // 2:1
        let (w, h) = compute_replaced_size(&style, intrinsic, None);

        assert_close(w, 120.0);
        assert_close(h, 60.0);
    }

    #[test]
    fn height_only_computes_width_from_ratio() {
        let style = style_with(
            PropertyId::Height,
            ComputedValue::LengthPercentageOrAuto(Some(LengthPercentage::Length(Length::Px(25.0)))),
        );

        let intrinsic = IntrinsicSize::raster([200, 100]); // 2:1
        let (w, h) = compute_replaced_size(&style, intrinsic, None);

        assert_close(w, 50.0);
        assert_close(h, 25.0);
    }

    #[test]
    fn max_width_clamps_and_scales_auto_height() {
        let style = style_with(
            PropertyId::MaxWidth,
            ComputedValue::LengthPercentageOrNone(Some(LengthPercentage::Length(Length::Px(80.0)))),
        );

        let intrinsic = IntrinsicSize::raster([200, 100]); // 2:1
        let (w, h) = compute_replaced_size(&style, intrinsic, None);

        assert_close(w, 80.0);
        assert_close(h, 40.0);
    }

    fn pixels(px: f32) -> ComputedValue {
        ComputedValue::LengthPercentageOrAuto(Some(LengthPercentage::Length(Length::Px(px))))
    }

    #[test]
    fn ak7_density_corrected_and_independently_definite_axes() {
        let intrinsic = IntrinsicSize::Natural {
            css_px: [1.5, 0.5],
            ratio: [3, 1],
        };
        let width = style_with(PropertyId::Width, pixels(90.0));
        let height = style_with(PropertyId::Height, pixels(25.0));
        let both = width
            .with_property(PropertyId::Height, pixels(25.0))
            .unwrap();
        for (style, expected) in [
            (ComputedStyle::initial(), (1.5, 0.5)),
            (width, (90., 30.)),
            (height, (75., 25.)),
            (both.clone(), (90., 25.)),
            (style_with(PropertyId::Width, pixels(0.)), (0., 0.)),
        ] {
            assert_eq!(compute_replaced_size(&style, intrinsic, None), expected);
        }
        assert_eq!(compute_replaced_size(&both, intrinsic, Some(0.)), (0., 25.));
    }

    #[test]
    fn ak7_ratio_only_and_unavailable_defaults_are_distinct() {
        for (ratio, expected) in [([1, 1], (150., 150.)), ([3, 1], (300., 100.))] {
            let input = IntrinsicSize::RatioOnly {
                ratio,
                reason: ImageFallback::ZeroDensity,
            };
            assert_eq!(
                compute_replaced_size(&ComputedStyle::initial(), input, None),
                expected
            );
        }
        for reason in [
            ImageFallback::Missing,
            ImageFallback::Failed,
            ImageFallback::Unsupported,
            ImageFallback::Discarded,
            ImageFallback::Pending,
        ] {
            let input = IntrinsicSize::Unavailable(reason);
            assert_eq!(
                compute_replaced_size(&ComputedStyle::initial(), input, None),
                (300., 150.)
            );
            assert_eq!(
                compute_replaced_size(&style_with(PropertyId::Width, pixels(80.)), input, None),
                (80., 150.)
            );
            assert_eq!(
                compute_replaced_size(&style_with(PropertyId::Height, pixels(20.)), input, None),
                (300., 20.)
            );
        }
    }

    #[test]
    fn ak7_ratio_only_fit_preserves_the_limiting_axis_until_width_changes() {
        let auto = ComputedStyle::initial();
        // The first two fitted widths round in opposite directions. Both
        // heights are exactly 150px before any width constraint applies.
        for (ratio, expected) in [
            ([67, 39], (150. * 67. / 39., 150.)),
            ([53, 31], (150. * 53. / 31., 150.)),
            ([39, 17], (300., 300. * 17. / 39.)),
        ] {
            let input = IntrinsicSize::RatioOnly {
                ratio,
                reason: ImageFallback::ZeroDensity,
            };
            assert_eq!(compute_replaced_size(&auto, input, None), expected);
            assert_eq!(compute_replaced_size(&auto, input, Some(400.)), expected);
        }

        let input = IntrinsicSize::RatioOnly {
            ratio: [67, 39],
            reason: ImageFallback::ZeroDensity,
        };
        let min = style_with(PropertyId::MinWidth, pixels(335.));
        let max = style_with(
            PropertyId::MaxWidth,
            ComputedValue::LengthPercentageOrNone(Some(LengthPercentage::Length(Length::Px(67.)))),
        );
        assert_eq!(compute_replaced_size(&max, input, None), (67., 39.));
        assert_eq!(compute_replaced_size(&auto, input, Some(134.)), (134., 78.));
        assert_eq!(compute_replaced_size(&min, input, Some(400.)), (335., 195.));
    }

    #[test]
    fn ak7_crossed_width_constraints_and_percentage_bases() {
        let percentage = LengthPercentage::Percentage(css::Percentage::from_percent(50.).unwrap());
        let half = ComputedValue::LengthPercentageOrAuto(Some(percentage));
        let style = style_with(PropertyId::Width, half.clone())
            .with_property(PropertyId::Height, half)
            .unwrap()
            .with_property(
                PropertyId::MaxWidth,
                ComputedValue::LengthPercentageOrNone(Some(percentage)),
            )
            .unwrap();
        let image = IntrinsicSize::raster([90, 30]);
        let indefinite = resolve_image(&style, image, image_space(None, None), true, [None; 2]);
        assert_eq!(indefinite.inline.content().value().get(), 90.);
        let deferred = resolve_image(
            &style,
            image,
            image_space(Some(300.), Some(120.)),
            true,
            [None; 2],
        );
        assert_eq!(deferred.inline.content().value().get(), 120.);
        assert_eq!(deferred.block.content().value().get(), 40.);
        assert_eq!(
            deferred.block.content().preferred_reason(),
            Reason::DeferredIndefinitePercentage
        );
        let definite = AvailableSize::definite(200.).unwrap();
        let space =
            ConstraintSpace::from_containing_size(ContainingSize::new(None, definite, definite));
        let constrained = style
            .with_property(PropertyId::MinWidth, pixels(180.))
            .unwrap();
        let fixed = resolve_image(&constrained, image, space, true, [None; 2]);
        assert_eq!(fixed.inline.content().value().get(), 180.);
        assert_eq!(fixed.block.content().value().get(), 100.);
        let auto = constrained
            .with_property(
                PropertyId::Height,
                ComputedValue::LengthPercentageOrAuto(None),
            )
            .unwrap();
        assert_eq!(compute_replaced_size(&auto, image, Some(30.)), (180., 60.));
    }

    fn unavailable_block(style: &ComputedStyle, basis: Option<f32>) -> ImageSizing {
        resolve_image(
            style,
            IntrinsicSize::Unavailable(ImageFallback::Missing),
            image_space(basis, None),
            false,
            [None; 2],
        )
    }

    #[test]
    fn ak7_underflowing_percentage_width_stays_definite() {
        let half = LengthPercentage::Percentage(css::Percentage::from_percent(50.).unwrap());
        let style = style_with(
            PropertyId::Width,
            ComputedValue::LengthPercentageOrAuto(Some(half)),
        );
        let definite = Reason::PercentageOfDefiniteContainingBlock;
        for (basis, expected, reason, loss) in [
            (Some(f32::from_bits(1)), 0., definite, true),
            (Some(0.), 0., definite, false),
            (Some(100.), 50., definite, false),
            (None, 300., Reason::DeferredIndefinitePercentage, false),
        ] {
            let size = unavailable_block(&style, basis);
            let width = size.inline.content();
            assert_eq!(width.preferred_reason(), reason);
            assert_eq!(width.preferred_value().get(), expected);
            assert_eq!(width.applied_constraint(), AppliedSizeConstraint::None);
            assert_eq!(width.value().get(), expected);
            assert_eq!(size.inline.border().get(), expected);
            assert_eq!(size.block.border().get(), 150.);
            assert_eq!(size.range.unavailable, loss);
            assert!(!size.range.bounded);
        }
    }

    #[test]
    fn ak7_underflowing_percentage_maximum_clamps_to_zero() {
        let half = LengthPercentage::Percentage(css::Percentage::from_percent(50.).unwrap());
        let style = style_with(PropertyId::Width, pixels(80.))
            .with_property(
                PropertyId::MaxWidth,
                ComputedValue::LengthPercentageOrNone(Some(half)),
            )
            .unwrap();
        for (basis, expected, adjustment, loss) in [
            (
                Some(f32::from_bits(1)),
                0.,
                AppliedSizeConstraint::Max,
                true,
            ),
            (Some(0.), 0., AppliedSizeConstraint::Max, false),
            (Some(100.), 50., AppliedSizeConstraint::Max, false),
            (None, 80., AppliedSizeConstraint::None, false),
        ] {
            let size = unavailable_block(&style, basis);
            let width = size.inline.content();
            assert_eq!(width.preferred_reason(), Reason::DefiniteLength);
            assert_eq!(width.preferred_value().get(), 80.);
            assert_eq!(width.applied_constraint(), adjustment);
            assert_eq!(width.value().get(), expected);
            assert_eq!(size.inline.border().get(), expected);
            assert_eq!(size.block.border().get(), 150.);
            assert_eq!(size.range.unavailable, loss);
            assert!(!size.range.bounded);
        }
    }

    #[test]
    fn ak7_unrepresentable_pair_retains_ratio_and_failed_transfer_recovers() {
        for v in [f64::MAX, f64::MIN_POSITIVE, f64::INFINITY] {
            let size = resolve_image(
                &ComputedStyle::initial(),
                IntrinsicSize::Natural {
                    css_px: [v, v],
                    ratio: [1, 1],
                },
                image_space(None, None),
                false,
                [None; 2],
            );
            assert_eq!(size.fallback, Some(ImageFallback::ScaleOutOfRange));
            assert_eq!(size.inline.content().value().get(), 150.);
            assert!(size.range.unavailable);
        }
        let tiny = style_with(PropertyId::Width, pixels(f32::from_bits(1)));
        let size = resolve_image(
            &tiny,
            IntrinsicSize::RatioOnly {
                ratio: [10, 1],
                reason: ImageFallback::ZeroDensity,
            },
            image_space(None, None),
            true,
            [None; 2],
        );
        assert!(size.range.unavailable);
        assert_eq!(size.block.content().value().get(), 150.);
        let huge = style_with(PropertyId::Width, pixels(2e38));
        let size = resolve_image(
            &huge,
            IntrinsicSize::raster([1, 10]),
            image_space(None, None),
            false,
            [None; 2],
        );
        assert!(size.range.bounded);
        assert_eq!(size.block.content().value().get(), LIMIT);
    }
}
