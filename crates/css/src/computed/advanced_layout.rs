use crate::{PropertyId, SpecifiedAdvancedLayoutValue, SpecifiedLengthPercentage, values::*};

use super::{
    normalize::{normalize_color, normalize_length, normalize_length_percentage},
    value::ComputedValueNormalizationError,
};

pub(super) fn normalize_advanced_layout(
    property: PropertyId,
    specified: &SpecifiedAdvancedLayoutValue,
    basis: ViewportBasis,
) -> Result<ComputedAdvancedLayoutValue, ComputedValueNormalizationError> {
    use AdvancedLayoutValue as Value;

    let length = |value| normalize_length(property, value, basis);
    let percentage =
        |value: &SpecifiedLengthPercentage| normalize_length_percentage(property, value, basis);
    let number = |value: &CssNumberValue| {
        let number = value.numeric_value() as f32;
        if number == 0.0 { 0.0 } else { number }
    };
    let breadth = |value: &GridTrackBreadth<SpecifiedLengthPercentage>| {
        Ok(match value {
            GridTrackBreadth::Auto => GridTrackBreadth::Auto,
            GridTrackBreadth::MinContent => GridTrackBreadth::MinContent,
            GridTrackBreadth::MaxContent => GridTrackBreadth::MaxContent,
            GridTrackBreadth::LengthPercentage(value) => {
                GridTrackBreadth::LengthPercentage(percentage(value)?)
            }
        })
    };
    let maximum = |value: &GridTrackMaximum<SpecifiedLengthPercentage, CssNumberValue>| {
        Ok(match value {
            GridTrackMaximum::Breadth(value) => GridTrackMaximum::Breadth(breadth(value)?),
            GridTrackMaximum::Fraction(value) => GridTrackMaximum::Fraction(number(value)),
        })
    };

    Ok(match specified {
        Value::FlexDirection(value) => Value::FlexDirection(*value),
        Value::FlexWrap(value) => Value::FlexWrap(*value),
        Value::FlexFactor(value) => Value::FlexFactor(number(value)),
        Value::FlexBasis(value) => Value::FlexBasis(match value {
            FlexBasis::Auto => FlexBasis::Auto,
            FlexBasis::Content => FlexBasis::Content,
            FlexBasis::Intrinsic(value) => FlexBasis::Intrinsic(*value),
            FlexBasis::LengthPercentage(value) => FlexBasis::LengthPercentage(percentage(value)?),
        }),
        Value::ItemAlignment(value) => Value::ItemAlignment(*value),
        Value::ContentAlignment(value) => Value::ContentAlignment(*value),
        Value::Gap(value) => Value::Gap(value.as_ref().map(percentage).transpose()?),
        Value::Order(value) => Value::Order(*value),
        Value::GridTracks(GridTracks::None) => Value::GridTracks(GridTracks::None),
        Value::GridTracks(GridTracks::List(tracks)) => {
            let track = |value: &GridTrack<SpecifiedLengthPercentage, CssNumberValue>|
                -> Result<_, ComputedValueNormalizationError> {
                Ok(match value {
                    GridTrack::Breadth(value) => GridTrack::Breadth(maximum(value)?),
                    GridTrack::MinMax(min, max) => GridTrack::MinMax(breadth(min)?, maximum(max)?),
                    GridTrack::FitContent(value) => GridTrack::FitContent(percentage(value)?),
                })
            };
            let tracks = tracks
                .iter()
                .map(|item| {
                    Ok(match item {
                        GridTrackListItem::Track(value) => GridTrackListItem::Track(track(value)?),
                        GridTrackListItem::Repeat { count, tracks } => GridTrackListItem::Repeat {
                            count: *count,
                            tracks: tracks.iter().map(&track).collect::<Result<_, _>>()?,
                        },
                    })
                })
                .collect::<Result<_, ComputedValueNormalizationError>>()?;
            Value::GridTracks(GridTracks::List(tracks))
        }
        Value::GridAreas(value) => Value::GridAreas(value.clone()),
        Value::GridAutoFlow(value) => Value::GridAutoFlow(*value),
        Value::GridLine(value) => Value::GridLine(value.clone()),
        Value::TableLayout(value) => Value::TableLayout(*value),
        Value::BorderCollapse(value) => Value::BorderCollapse(*value),
        Value::BorderSpacing([horizontal, vertical]) => {
            Value::BorderSpacing([length(horizontal)?, length(vertical)?])
        }
        Value::CaptionSide(value) => Value::CaptionSide(*value),
        Value::EmptyCells(value) => Value::EmptyCells(*value),
        Value::ColumnCount(value) => Value::ColumnCount(*value),
        Value::ColumnWidth(value) => Value::ColumnWidth(value.as_ref().map(length).transpose()?),
        Value::ColumnFill(value) => Value::ColumnFill(*value),
        Value::ColumnRuleWidth(value) => Value::ColumnRuleWidth(match value {
            RuleWidth::Keyword(keyword) => keyword.computed(),
            RuleWidth::Length(value) => length(value)?,
        }),
        Value::ColumnRuleStyle(value) => Value::ColumnRuleStyle(*value),
        Value::ColumnRuleColor(RuleColor::Color(value)) => {
            Value::ColumnRuleColor(RuleColor::Color(normalize_color(value)))
        }
        Value::ColumnRuleColor(RuleColor::CurrentColor) => {
            Value::ColumnRuleColor(RuleColor::CurrentColor)
        }
    })
}
