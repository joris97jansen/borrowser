//! Flex formatting inputs collected from the generated layout tree.

use css::values::{
    ComputedAdvancedLayoutValue, ContentAlignment, FlexBasis, FlexDirection, FlexWrap,
    ItemAlignment,
};
use css::{ComputedStyle, ComputedValue, Length, LengthPercentage, PropertyId};

use super::FlexMainAxis;
use crate::{CssPx, FlexFormattingParticipation, LayoutBox, SizeResolutionReason, UsedAxisSize};

pub(crate) struct FlexFormattingContext {
    pub direction: FlexDirection,
    pub wrap: FlexWrap,
    pub item_gap: Option<LengthPercentage>,
    pub line_gap: Option<LengthPercentage>,
    pub justify: ContentAlignment,
    pub align_content: ContentAlignment,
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
        let PropertyValue::ContentAlignment(justify) = computed(style, PropertyId::JustifyContent)
        else {
            unreachable!("justify-content has a typed computed value");
        };
        let PropertyValue::ContentAlignment(align_content) =
            computed(style, PropertyId::AlignContent)
        else {
            unreachable!("align-content has a typed computed value");
        };
        let PropertyValue::ItemAlignment(align_items) = computed(style, PropertyId::AlignItems)
        else {
            unreachable!("align-items has a typed computed value");
        };
        let mut items: Vec<_> = container
            .children
            .iter()
            .enumerate()
            .filter(|(_, child)| {
                child.flex_formatting_participation() == FlexFormattingParticipation::FlexItem
            })
            .map(|(source_index, child)| FlexItem::collect(source_index, child, align_items))
            .collect();
        // Keep children in generated order. Reversals change axis orientation,
        // never the order-modified sequence used to form lines.
        items.sort_unstable_by_key(|item| (item.order, item.source_index));
        Self {
            direction,
            wrap,
            item_gap,
            line_gap,
            justify,
            align_content,
            items,
        }
    }

    pub fn main_axis(&self) -> FlexMainAxis {
        match self.direction {
            FlexDirection::Row => FlexMainAxis::Row,
            FlexDirection::RowReverse => FlexMainAxis::RowReverse,
            FlexDirection::Column => FlexMainAxis::Column,
            FlexDirection::ColumnReverse => FlexMainAxis::ColumnReverse,
        }
    }

    pub fn is_row(&self) -> bool {
        matches!(
            self.direction,
            FlexDirection::Row | FlexDirection::RowReverse
        )
    }

    pub fn main_reversed(&self) -> bool {
        matches!(
            self.direction,
            FlexDirection::RowReverse | FlexDirection::ColumnReverse
        )
    }

    pub fn cross_reversed(&self) -> bool {
        self.wrap == FlexWrap::WrapReverse
    }

    pub fn wraps(&self) -> bool {
        self.wrap != FlexWrap::NoWrap
    }
}

pub(crate) fn resolve_gap(value: Option<LengthPercentage>, size: Option<CssPx>) -> CssPx {
    let gap = match value {
        Some(LengthPercentage::Length(Length::Px(px))) => px,
        Some(LengthPercentage::Percentage(percent)) => {
            size.map_or(0.0, |size| size.get() * percent.fraction())
        }
        None => 0.0,
    };
    CssPx::saturating(gap)
}

pub(crate) fn definite_inline_basis(size: UsedAxisSize) -> Option<CssPx> {
    matches!(
        size.preferred_reason(),
        SizeResolutionReason::DefiniteLength
            | SizeResolutionReason::PercentageOfDefiniteContainingBlock
            | SizeResolutionReason::AutoStretchToContainingBlock
            | SizeResolutionReason::FlexDistributed
            | SizeResolutionReason::GridStretch
    )
    .then_some(size.value())
}

/// An unresolved percentage flex basis falls back to content.
pub(crate) fn length_basis(
    basis: &FlexBasis<LengthPercentage>,
    available: Option<CssPx>,
) -> Option<CssPx> {
    match basis {
        FlexBasis::LengthPercentage(LengthPercentage::Length(Length::Px(px))) => {
            Some(CssPx::saturating(*px))
        }
        FlexBasis::LengthPercentage(LengthPercentage::Percentage(percent)) => {
            available.map(|available| CssPx::saturating(available.get() * percent.fraction()))
        }
        _ => None,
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
    pub alignment: ItemAlignment,
    pub min_inline: Option<LengthPercentage>,
    pub max_inline: Option<LengthPercentage>,
}

impl FlexItem {
    fn collect(source_index: usize, child: &LayoutBox<'_, '_>, align_items: ItemAlignment) -> Self {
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
        let PropertyValue::ItemAlignment(align_self) = computed(style, PropertyId::AlignSelf)
        else {
            unreachable!("align-self has a typed computed value");
        };
        let alignment = if align_self == ItemAlignment::Auto {
            align_items
        } else {
            align_self
        };
        Self {
            alignment,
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
