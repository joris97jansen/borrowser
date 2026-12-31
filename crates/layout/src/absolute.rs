use crate::containing_block::{absolute_reference, flow_reference_for_children, resolve_inset};
use crate::margin_collapse::BlockMarginCollapse;
use crate::relative::place_relative_box;
use crate::{
    AvailableSize, AvailableSpace, BoxId, BoxKind, ConstraintSpace, ContainingBlock,
    ContainingBlockReference, CssPx, DisplayBoxBehavior, InitialContainingBlock, LayoutBox,
    PositioningScheme, SignedCssPx, TextMeasurer,
};

#[derive(Clone, Debug)]
pub(crate) enum AbsolutePosition {
    StaticAnchor([f32; 2]),
    Placed(Box<AbsolutePlacement>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AbsolutePlacement {
    pub(crate) origin: [f32; 2],
    pub(crate) bases: [AvailableSize; 2],
    pub(crate) insets: [Option<f32>; 4],
    pub(crate) static_anchor: [f32; 2],
}

#[derive(Clone, Copy)]
pub(crate) struct AbsoluteSizing {
    pub(crate) space: ConstraintSpace,
    pub(crate) shrink_to_fit_inline: bool,
    pub(crate) fill_block: bool,
}

#[derive(Clone, Copy)]
struct Anchor {
    reference: ContainingBlock,
    translation: [f64; 2],
    atomic_scope: Option<BoxId>,
}

#[derive(Clone, Copy)]
struct Context {
    flow: ContainingBlock,
    absolute: Anchor,
    translation: [f64; 2],
    atomic_scope: Option<BoxId>,
}

pub(crate) fn place_positioned_boxes(
    measurer: &dyn TextMeasurer,
    root: &mut LayoutBox<'_, '_>,
    initial: InitialContainingBlock,
) {
    let flow = initial.flow_reference();
    let anchor = Anchor {
        reference: flow,
        translation: [0.0; 2],
        atomic_scope: None,
    };
    place_box(
        measurer,
        root,
        initial,
        Context {
            flow,
            absolute: anchor,
            translation: [0.0; 2],
            atomic_scope: None,
        },
    );
}

fn place_box(
    measurer: &dyn TextMeasurer,
    layout: &mut LayoutBox<'_, '_>,
    initial: InitialContainingBlock,
    mut context: Context,
) {
    // Paint projects each atomic inline subtree onto its own line fragment.
    if layout.is_line_placed_atomic() {
        context.atomic_scope = Some(layout.box_id());
        context.translation = [0.0; 2];
    }

    let scheme = layout.positioning_scheme();
    if scheme.is_absolutely_positioned() {
        let anchor = if scheme == PositioningScheme::Fixed {
            Anchor {
                reference: initial.fixed_reference(),
                translation: [0.0; 2],
                atomic_scope: None,
            }
        } else {
            context.absolute
        };
        // The current line handoff cannot place a box against a reference
        // outside its atomic inline coordinate space. Native inline controls
        // also require a box-owned replacement path.
        if context.atomic_scope != anchor.atomic_scope || layout.kind == BoxKind::ReplacedInline {
            return;
        }
        let Some(translation) = place_absolute_box(measurer, layout, context, anchor) else {
            return;
        };
        context.translation = translation;
    } else if layout.positioning_deferred {
        return;
    }

    context.translation = place_relative_box(layout, context.flow, context.translation);
    if layout.children.is_empty() {
        return;
    }

    context.flow = flow_reference_for_children(layout, true).unwrap_or(context.flow);
    if layout.establishes_positioned_containing_block()
        && layout.display_behavior() != DisplayBoxBehavior::DocumentRoot
    {
        let reference = absolute_reference(initial, Some((layout, true)));
        context.absolute = if reference.id == ContainingBlockReference::Initial {
            Anchor {
                reference,
                translation: [0.0; 2],
                atomic_scope: None,
            }
        } else {
            Anchor {
                reference,
                translation: context.translation,
                atomic_scope: context.atomic_scope,
            }
        };
    }

    for child in &mut layout.children {
        place_box(measurer, child, initial, context);
    }
}

fn place_absolute_box(
    measurer: &dyn TextMeasurer,
    layout: &mut LayoutBox<'_, '_>,
    context: Context,
    anchor: Anchor,
) -> Option<[f64; 2]> {
    let reference = anchor.reference;
    let [x, y] = reference.origin?;
    let reference_source = match reference.id {
        ContainingBlockReference::PaddingBox(source) => Some(source),
        _ => reference.unsupported_inline_ancestor,
    };
    debug_assert!(
        reference_source.is_none()
            || reference_source == layout.positioned_containing_block().map(|id| id.box_id())
    );
    let static_anchor = match layout.absolute_position {
        Some(AbsolutePosition::StaticAnchor(point)) => point,
        _ => context.flow.origin.unwrap_or([x, y]),
    };

    let style = layout.style;
    let margins = layout.flow_margins();
    let inline = Axis {
        origin: x,
        basis: reference.inline_size,
        start: resolve_inset(style.left(), reference.inline_size),
        end: resolve_inset(style.right(), reference.inline_size),
        static_start: static_anchor[0],
        margins: [margins.left().get(), margins.right().get()],
    };
    let block = Axis {
        origin: y,
        basis: reference.block_size,
        start: resolve_inset(style.top(), reference.block_size),
        end: resolve_inset(style.bottom(), reference.block_size),
        static_start: static_anchor[1],
        margins: [margins.top().get(), margins.bottom().get()],
    };
    let sizing = AbsoluteSizing {
        space: ConstraintSpace::new(None, inline.basis, block.basis).with_available_space(
            AvailableSpace::new(
                inline.available_border_size(),
                block.available_border_size(),
            ),
        ),
        shrink_to_fit_inline: !(inline.start.is_some() && inline.end.is_some()),
        fill_block: block.start.is_some()
            && block.end.is_some()
            && block.basis.is_definite()
            && style.height().is_none(),
    };

    activate_subtree(layout);
    crate::inline::layout_absolute_subtree(measurer, layout, sizing);
    let [x, y] = [
        inline.border_start(layout.rect.width),
        block.border_start(layout.rect.height),
    ];
    shift_subtree(layout, [x, y]);

    layout.absolute_position = Some(AbsolutePosition::Placed(Box::new(AbsolutePlacement {
        origin: [inline.origin, block.origin],
        bases: [inline.basis, block.basis],
        insets: [block.start, inline.end, block.end, inline.start],
        static_anchor,
    })));

    Some(std::array::from_fn(|axis| {
        if [inline, block][axis].uses_static_anchor() {
            context.translation[axis]
        } else {
            anchor.translation[axis]
        }
    }))
}

#[derive(Clone, Copy)]
struct Axis {
    origin: f32,
    basis: AvailableSize,
    start: Option<f32>,
    end: Option<f32>,
    static_start: f32,
    margins: [f32; 2],
}

impl Axis {
    fn uses_static_anchor(self) -> bool {
        self.start.is_none() && (self.end.is_none() || !self.basis.is_definite())
    }

    fn available_border_size(self) -> AvailableSize {
        let Some(basis) = self.basis.definite_value() else {
            return AvailableSize::Indefinite;
        };
        let start = if self.uses_static_anchor() {
            f64::from(self.static_start) - f64::from(self.origin)
        } else {
            f64::from(self.start.unwrap_or(0.0))
        };
        let end = f64::from(self.end.unwrap_or(0.0));
        let [before, after] = self.margins.map(f64::from);
        let width = f64::from(basis.get()) - start - end - before - after;
        AvailableSize::Definite(CssPx::saturating(width as f32))
    }

    fn border_start(self, border_size: f32) -> f32 {
        let [before, after] = self.margins.map(f64::from);
        let origin = f64::from(self.origin);
        let result = if let Some(start) = self.start {
            origin + f64::from(start) + before
        } else if let (Some(end), Some(basis)) = (self.end, self.basis.definite_value()) {
            origin + (f64::from(basis.get()) - f64::from(end) - after - f64::from(border_size))
        } else {
            f64::from(self.static_start) + before
        };
        SignedCssPx::saturating(result as f32).get()
    }
}

// Normal-flow descendants of this root use ordinary local layout, including
// their own adjoining margins. Nested positioned boxes await their own pass.
fn activate_subtree(layout: &mut LayoutBox<'_, '_>) {
    layout.positioning_deferred = false;
    for child in &mut layout.children {
        if child.flow_participation().contributes_to_parent_flow() {
            activate_subtree(child);
        }
    }
    layout.block_margin_collapse = BlockMarginCollapse::for_box(layout);
}

fn shift_subtree(layout: &mut LayoutBox<'_, '_>, [x, y]: [f32; 2]) {
    let add = |value, delta| SignedCssPx::saturating(value + delta).get();
    if let Some(AbsolutePosition::StaticAnchor(point)) = &mut layout.absolute_position {
        *point = [add(point[0], x), add(point[1], y)];
    }
    if layout.positioning_deferred {
        return;
    }

    layout.rect.x = add(layout.rect.x, x);
    layout.rect.y = add(layout.rect.y, y);
    layout.block_flow_placement = layout
        .block_flow_placement
        .map(|placement| placement.with_origin(SignedCssPx::saturating(y)));
    for child in &mut layout.children {
        shift_subtree(child, [x, y]);
    }
}
