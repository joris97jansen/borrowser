//! Flex formatting inputs collected from the generated layout tree.

use css::values::{ComputedAdvancedLayoutValue, FlexBasis, FlexDirection, FlexWrap};
use css::{ComputedStyle, ComputedValue, Length, LengthPercentage, PropertyId};

use crate::{CssPx, FlexFormattingParticipation, LayoutBox, SizeResolutionReason, UsedAxisSize};

pub(crate) struct FlexFormattingContext {
    pub direction: FlexDirection,
    pub wrap: FlexWrap,
    pub item_gap: Option<LengthPercentage>,
    pub line_gap: Option<LengthPercentage>,
    pub items: Vec<FlexItem>,
}

impl FlexFormattingContext {
    pub(crate) fn collect(container: &LayoutBox<'_, '_>) -> Self {
        let style = Some(container.style);
        let PropertyValue::FlexDirection(direction) = computed(style, PropertyId::FlexDirection)
        else {
            unreachable!("flex-direction has a typed computed value");
        };
        let PropertyValue::FlexWrap(wrap) = computed(style, PropertyId::FlexWrap) else {
            unreachable!("flex-wrap has a typed computed value");
        };
        let PropertyValue::Gap(row_gap) = computed(style, PropertyId::RowGap) else {
            unreachable!("row-gap has a typed computed value");
        };
        let PropertyValue::Gap(column_gap) = computed(style, PropertyId::ColumnGap) else {
            unreachable!("column-gap has a typed computed value");
        };
        let (item_gap, line_gap) = match direction {
            FlexDirection::Row | FlexDirection::RowReverse => (column_gap, row_gap),
            FlexDirection::Column | FlexDirection::ColumnReverse => (row_gap, column_gap),
        };
        let mut items: Vec<_> = container
            .children
            .iter()
            .enumerate()
            .filter(|(_, child)| {
                child.flex_formatting_participation() == FlexFormattingParticipation::FlexItem
            })
            .map(|(source_index, child)| FlexItem::collect(source_index, child))
            .collect();
        // Keep children in generated order. Reversals change axis orientation,
        // never the order-modified sequence used to form lines.
        items.sort_unstable_by_key(|item| (item.order, item.source_index));
        Self {
            direction,
            wrap,
            item_gap,
            line_gap,
            items,
        }
    }

    /// The current geometry pass has a single inline-axis row. A column's
    /// item gutter uses a block-size basis, which belongs to column layout.
    /// Intrinsic measurement has no used inline size.
    pub(crate) fn resolve_row_item_gap(&self, inline_size: Option<UsedAxisSize>) -> CssPx {
        if matches!(
            self.direction,
            FlexDirection::Column | FlexDirection::ColumnReverse
        ) {
            return CssPx::ZERO;
        }
        let gap = match self.item_gap {
            Some(LengthPercentage::Length(Length::Px(px))) => px,
            Some(LengthPercentage::Percentage(percent)) => inline_size
                // A percentage gap in an intrinsically sized flex axis is cyclic.
                .filter(|size| {
                    matches!(
                        size.preferred_reason(),
                        SizeResolutionReason::DefiniteLength
                            | SizeResolutionReason::PercentageOfDefiniteContainingBlock
                            | SizeResolutionReason::AutoStretchToContainingBlock
                            | SizeResolutionReason::FlexDistributed
                    )
                })
                .map_or(0.0, |size| size.value().get() * percent.fraction()),
            None => 0.0,
        };
        CssPx::saturating(gap)
    }
}

/// Source index is the position among the container's generated children.
/// Size inputs retain computed values until flex sizing can select a basis.
pub(crate) struct FlexItem {
    pub source_index: usize,
    pub order: i32,
    pub grow: f32,
    pub shrink: f32,
    pub basis: FlexBasis<LengthPercentage>,
    pub min_inline: Option<LengthPercentage>,
    pub max_inline: Option<LengthPercentage>,
}

impl FlexItem {
    fn collect(source_index: usize, child: &LayoutBox<'_, '_>) -> Self {
        // An anonymous wrapper borrows the container's inherited text style.
        // Look up non-inherited flex item values from the CSS initials.
        let style = (!child.is_anonymous()).then_some(child.style);
        let PropertyValue::Order(order) = computed(style, PropertyId::Order) else {
            unreachable!("order has a typed computed value");
        };
        let PropertyValue::FlexFactor(grow) = computed(style, PropertyId::FlexGrow) else {
            unreachable!("flex-grow has a typed computed value");
        };
        let PropertyValue::FlexFactor(shrink) = computed(style, PropertyId::FlexShrink) else {
            unreachable!("flex-shrink has a typed computed value");
        };
        let PropertyValue::FlexBasis(basis) = computed(style, PropertyId::FlexBasis) else {
            unreachable!("flex-basis has a typed computed value");
        };
        Self {
            source_index,
            order,
            grow,
            shrink,
            basis,
            min_inline: style.and_then(ComputedStyle::min_width),
            max_inline: style.and_then(ComputedStyle::max_width),
        }
    }
}

type PropertyValue = ComputedAdvancedLayoutValue;

fn computed(style: Option<&ComputedStyle>, property: PropertyId) -> PropertyValue {
    let value = style.map_or_else(
        || ComputedValue::from_initial(property),
        |style| style.get(property).value(),
    );
    let ComputedValue::AdvancedLayout(value) = value else {
        unreachable!("flex inputs come from advanced layout properties");
    };
    value
}
