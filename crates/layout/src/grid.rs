//! Grid track definitions and item placement in logical grid coordinates.

mod placement;
pub(crate) mod sizing;

use std::ops::Range;

use css::values::{
    ComputedAdvancedLayoutValue as GridValue, GridAutoFlow, GridTrack, GridTrackListItem,
    GridTracks, ItemAlignment,
};
use css::{ComputedStyle, ComputedValue, LengthPercentage, PropertyId};

use crate::{AnonymousBoxKind, BoxSource, IntrinsicSizes, LayoutBox};

type Track = GridTrack<LengthPercentage, f32>;

#[derive(Debug)]
pub(crate) struct GridFormattingContext {
    pub auto_flow: GridAutoFlow,
    pub rows: TrackAxis,
    pub columns: TrackAxis,
    /// Order-modified generated child order, independent of placement phase.
    pub items: Vec<GridItem>,
}

#[derive(Debug)]
pub(crate) struct TrackAxis {
    pub explicit: Vec<Track>,
    pub automatic: Vec<Track>,
    pub gap: Option<LengthPercentage>,
    /// Half-open track interval. Zero anchors the first explicit grid line.
    pub bounds: Range<i32>,
}

#[derive(Debug)]
pub(crate) struct GridItem {
    pub source_index: usize,
    pub order: i32,
    pub rows: Range<i32>,
    pub columns: Range<i32>,
    pub placement: PlacementPhase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlacementPhase {
    Explicit,
    LockedFlowAxis,
    LockedCrossAxis,
    Automatic,
}

impl GridFormattingContext {
    pub(crate) fn place(style: &ComputedStyle, children: &[LayoutBox<'_, '_>]) -> Self {
        let GridValue::GridAutoFlow(auto_flow) = computed(Some(style), PropertyId::GridAutoFlow)
        else {
            unreachable!("grid-auto-flow is typed");
        };
        let GridValue::GridAreas(areas) = computed(Some(style), PropertyId::GridTemplateAreas)
        else {
            unreachable!("grid-template-areas is typed");
        };
        let mut rows = TrackAxis::collect(
            style,
            PropertyId::GridTemplateRows,
            PropertyId::GridAutoRows,
            PropertyId::RowGap,
            areas.as_ref().map_or(0, |areas| areas.rows()),
        );
        let mut columns = TrackAxis::collect(
            style,
            PropertyId::GridTemplateColumns,
            PropertyId::GridAutoColumns,
            PropertyId::ColumnGap,
            areas.as_ref().map_or(0, |areas| areas.columns()),
        );
        let items = placement::place_items(
            children,
            auto_flow.axis,
            &mut rows.bounds,
            &mut columns.bounds,
        );
        Self {
            auto_flow,
            rows,
            columns,
            items,
        }
    }
}

impl TrackAxis {
    fn collect(
        style: &ComputedStyle,
        template: PropertyId,
        auto_tracks: PropertyId,
        gap: PropertyId,
        area_extent: usize,
    ) -> Self {
        let mut explicit = expand_tracks(style, template);
        let automatic = expand_tracks(style, auto_tracks);
        let GridValue::Gap(gap) = computed(Some(style), gap) else {
            unreachable!("grid gap is typed");
        };

        // The template area matrix also sizes the explicit grid. Tracks
        // without a template size take their definition from grid-auto-*.
        let missing = area_extent.saturating_sub(explicit.len());
        explicit.extend(automatic.iter().cycle().take(missing).cloned());
        let end = i32::try_from(explicit.len()).expect("CSS bounds grid templates");
        Self {
            explicit,
            automatic,
            gap,
            bounds: 0..end,
        }
    }
}

fn expand_tracks(style: &ComputedStyle, property: PropertyId) -> Vec<Track> {
    let GridValue::GridTracks(tracks) = computed(Some(style), property) else {
        unreachable!("grid track lists are typed");
    };
    let GridTracks::List(tracks) = tracks else {
        return Vec::new();
    };
    let mut expanded = Vec::new();
    for item in tracks.iter() {
        match item {
            GridTrackListItem::Track(track) => expanded.push(track.clone()),
            GridTrackListItem::Repeat { count, tracks } => {
                for _ in 0..*count {
                    expanded.extend_from_slice(tracks);
                }
            }
        }
    }
    expanded
}

/// Anonymous outer boxes for inline-only controls keep the element's item
/// inputs. Anonymous text items use the CSS initials.
pub(crate) fn item_source<'a, 'style_tree, 'dom>(
    child: &'a LayoutBox<'style_tree, 'dom>,
) -> &'a LayoutBox<'style_tree, 'dom> {
    match child.source {
        BoxSource::Anonymous {
            kind: AnonymousBoxKind::GridItem,
            ..
        } => {
            let [source] = child.children.as_slice() else {
                unreachable!("an anonymous grid item outer box wraps one principal box");
            };
            source
        }
        _ => child,
    }
}

pub(crate) fn computed(style: Option<&ComputedStyle>, property: PropertyId) -> GridValue {
    let value = style.map_or_else(
        || ComputedValue::from_initial(property),
        |style| style.get(property).value(),
    );
    let ComputedValue::AdvancedLayout(value) = value else {
        unreachable!("grid inputs come from advanced layout properties");
    };
    value
}

#[derive(Debug)]
pub(crate) struct GridLayout {
    pub columns: sizing::AxisLayout,
    pub rows: sizing::AxisLayout,
    pub items: Vec<GridItemLayout>,
}

#[derive(Debug)]
pub(crate) struct GridItemLayout {
    /// Width-independent text and replaced sizing inputs for this layout.
    pub intrinsic: IntrinsicSizes,
    pub contributions: [sizing::Contribution; 2],
    pub alignment: [ItemAlignment; 2],
    pub stretched: [bool; 2],
    pub inset: [f64; 2],
    /// Inline basis and border height of the natural block measurement.
    pub measured: Option<[f64; 2]>,
}
