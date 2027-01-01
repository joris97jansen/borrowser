use crate::{
    PropertyId,
    model::{ValueComponent, ValueToken},
    values::*,
};

use super::{
    core::{integer_value, keyword_value, number_value},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind as ErrorKind, error},
    grid::{parse_grid_areas, parse_grid_line, parse_grid_tracks},
    length::{parse_length, parse_length_percentage},
    value::{SpecifiedColor, SpecifiedLength, SpecifiedLengthPercentage},
};

pub type SpecifiedAdvancedLayoutValue = AdvancedLayoutValue<
    SpecifiedLength,
    SpecifiedLengthPercentage,
    CssNumberValue,
    SpecifiedColor,
    RuleWidth<SpecifiedLength>,
>;

pub(super) fn parse_advanced_layout(
    property: PropertyId,
    kind: AdvancedLayoutValueKind,
    components: &[&ValueComponent],
) -> Result<SpecifiedAdvancedLayoutValue, SpecifiedValueParseError> {
    use AdvancedLayoutValue as Value;
    use AdvancedLayoutValueKind as Kind;

    let invalid = || error(property, ErrorKind::UnsupportedComponent);
    let [first, ..] = components else {
        return Err(error(property, ErrorKind::EmptyValue));
    };
    let keyword = keyword_value(property, first)?;
    let name = keyword.as_ref().map_or("", CssKeywordValue::canonical);
    let value = match kind {
        Kind::GridTracks => Value::GridTracks(parse_grid_tracks(property, components)?),
        Kind::GridAreas => Value::GridAreas(parse_grid_areas(property, components)?),
        Kind::GridLine => Value::GridLine(parse_grid_line(property, components)?),
        Kind::GridAutoFlow => Value::GridAutoFlow(parse_grid_auto_flow(property, components)?),
        Kind::ItemAlignment => Value::ItemAlignment(parse_item_alignment(property, components)?),
        Kind::ContentAlignment => {
            Value::ContentAlignment(parse_content_alignment(property, components)?)
        }
        Kind::BorderSpacing => {
            let horizontal = advanced_length(property, first)?;
            let vertical = match components {
                [_] => horizontal.clone(),
                [_, second] => advanced_length(property, second)?,
                _ => return Err(invalid()),
            };
            Value::BorderSpacing([horizontal, vertical])
        }
        _ if components.len() != 1 => {
            return Err(error(property, ErrorKind::UnexpectedComponentCount));
        }
        Kind::FlexDirection => {
            Value::FlexDirection(FlexDirection::from_keyword(name).ok_or_else(invalid)?)
        }
        Kind::FlexWrap => Value::FlexWrap(FlexWrap::from_keyword(name).ok_or_else(invalid)?),
        Kind::FlexFactor => {
            let number = number_value(property, first)?.ok_or_else(invalid)?;
            validate_scalar(property, &number)?;
            Value::FlexFactor(number)
        }
        Kind::FlexBasis => Value::FlexBasis(match name {
            "auto" => FlexBasis::Auto,
            "content" => FlexBasis::Content,
            _ => match IntrinsicSizeKeyword::from_keyword(name) {
                Some(size) => FlexBasis::Intrinsic(size),
                None => FlexBasis::LengthPercentage(advanced_length_percentage(property, first)?),
            },
        }),
        Kind::Gap => Value::Gap(if name == "normal" {
            None
        } else {
            Some(advanced_length_percentage(property, first)?)
        }),
        Kind::Order => Value::Order(integer_value(property, first)?.ok_or_else(invalid)?.value()),
        Kind::TableLayout => {
            Value::TableLayout(TableLayout::from_keyword(name).ok_or_else(invalid)?)
        }
        Kind::BorderCollapse => {
            Value::BorderCollapse(BorderCollapse::from_keyword(name).ok_or_else(invalid)?)
        }
        Kind::CaptionSide => {
            Value::CaptionSide(CaptionSide::from_keyword(name).ok_or_else(invalid)?)
        }
        Kind::EmptyCells => Value::EmptyCells(EmptyCells::from_keyword(name).ok_or_else(invalid)?),
        Kind::ColumnCount => Value::ColumnCount(if name == "auto" {
            None
        } else {
            let count = integer_value(property, first)?.ok_or_else(invalid)?.value();
            if count <= 0 {
                return Err(error(property, ErrorKind::IntegerOutOfRange));
            }
            Some(count as u32)
        }),
        Kind::ColumnWidth => Value::ColumnWidth(if name == "auto" {
            None
        } else {
            Some(advanced_length(property, first)?)
        }),
        Kind::ColumnFill => Value::ColumnFill(ColumnFill::from_keyword(name).ok_or_else(invalid)?),
        Kind::ColumnRuleWidth => Value::ColumnRuleWidth(match LineWidth::from_keyword(name) {
            Some(keyword) => RuleWidth::Keyword(keyword),
            None => RuleWidth::Length(advanced_length(property, first)?),
        }),
        Kind::ColumnRuleStyle => {
            Value::ColumnRuleStyle(ColumnRuleStyle::from_keyword(name).ok_or_else(invalid)?)
        }
        Kind::ColumnRuleColor => Value::ColumnRuleColor(if name == "currentcolor" {
            RuleColor::CurrentColor
        } else {
            RuleColor::Color(super::color::parse_color(property, first)?)
        }),
    };
    Ok(value)
}

pub(super) fn validate_scalar(
    property: PropertyId,
    number: &CssNumberValue,
) -> Result<(), SpecifiedValueParseError> {
    let value = number.numeric_value();
    let negative_mantissa = value == 0.0
        && number.repr().starts_with('-')
        && number
            .repr()
            .bytes()
            .take_while(|b| !matches!(b, b'e' | b'E'))
            .any(|b| matches!(b, b'1'..=b'9'));
    if value < 0.0 || negative_mantissa || value > f64::from(f32::MAX) {
        return Err(error(property, ErrorKind::NumberOutOfRange));
    }
    Ok(())
}

fn advanced_length(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedLength, SpecifiedValueParseError> {
    let length = parse_length(property, component)?;
    validate_scalar(property, length.value().number_value())?;
    if length.value().unit() == CssLengthUnit::UnitlessZero
        && length
            .value()
            .number()
            .bytes()
            .take_while(|b| !matches!(b, b'e' | b'E'))
            .any(|b| matches!(b, b'1'..=b'9'))
    {
        return Err(error(property, ErrorKind::NonZeroUnitlessLength));
    }
    Ok(length)
}

pub(super) fn advanced_length_percentage(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedLengthPercentage, SpecifiedValueParseError> {
    if matches!(
        component,
        ValueComponent::Token(ValueToken::Percentage { .. })
    ) {
        let value = parse_length_percentage(property, component)?;
        if let CssLengthPercentageValue::Percentage(percentage) = value.value() {
            validate_scalar(property, percentage.number_value())?;
        }
        return Ok(value);
    }
    let length = advanced_length(property, component)?;
    Ok(SpecifiedLengthPercentage {
        value: CssLengthPercentageValue::Length(length.value),
    })
}

fn parse_grid_auto_flow(
    property: PropertyId,
    components: &[&ValueComponent],
) -> Result<GridAutoFlow, SpecifiedValueParseError> {
    let mut axis = None;
    let mut dense = false;
    for component in components {
        let keyword = keyword_value(property, component)?;
        match keyword.as_ref().map(CssKeywordValue::canonical) {
            Some("row") if axis.is_none() => axis = Some(GridAxis::Row),
            Some("column") if axis.is_none() => axis = Some(GridAxis::Column),
            Some("dense") if !dense => dense = true,
            _ => return Err(error(property, ErrorKind::UnsupportedComponent)),
        }
    }
    Ok(GridAutoFlow {
        axis: axis.unwrap_or(GridAxis::Row),
        dense,
    })
}

fn alignment_keywords(
    property: PropertyId,
    components: &[&ValueComponent],
) -> Result<(CssKeywordValue, Option<CssKeywordValue>), SpecifiedValueParseError> {
    let invalid = || error(property, ErrorKind::UnsupportedComponent);
    let (first, second) = match components {
        [first] => (*first, None),
        [first, second] => (*first, Some(*second)),
        _ => return Err(invalid()),
    };
    let first = keyword_value(property, first)?.ok_or_else(invalid)?;
    let second = second
        .map(|component| keyword_value(property, component)?.ok_or_else(invalid))
        .transpose()?;
    Ok((first, second))
}

fn baseline(first: &str, second: Option<&str>) -> Option<BaselineAlignment> {
    match (first, second) {
        ("baseline", None) | ("first", Some("baseline")) => Some(BaselineAlignment::First),
        ("last", Some("baseline")) => Some(BaselineAlignment::Last),
        _ => None,
    }
}

fn alignment_position(
    first: &str,
    second: Option<&str>,
) -> Option<(Option<OverflowAlignment>, AlignmentPosition)> {
    match second {
        Some(second) => Some((
            Some(OverflowAlignment::from_keyword(first)?),
            AlignmentPosition::from_keyword(second)?,
        )),
        None => Some((None, AlignmentPosition::from_keyword(first)?)),
    }
}

fn parse_item_alignment(
    property: PropertyId,
    components: &[&ValueComponent],
) -> Result<ItemAlignment, SpecifiedValueParseError> {
    let (first, second) = alignment_keywords(property, components)?;
    let first = first.canonical();
    let second = second.as_ref().map(CssKeywordValue::canonical);
    if second.is_none() {
        match first {
            "auto" if matches!(property, PropertyId::AlignSelf | PropertyId::JustifySelf) => {
                return Ok(ItemAlignment::Auto);
            }
            "normal" => return Ok(ItemAlignment::Normal),
            "stretch" => return Ok(ItemAlignment::Stretch),
            _ => {}
        }
    }
    if let Some(value) = baseline(first, second) {
        return Ok(ItemAlignment::Baseline(value));
    }
    if let Some((overflow, position)) = alignment_position(first, second)
        && (!matches!(position, AlignmentPosition::Left | AlignmentPosition::Right)
            || matches!(property, PropertyId::JustifyItems | PropertyId::JustifySelf))
    {
        return Ok(ItemAlignment::Position(overflow, position));
    }
    Err(error(property, ErrorKind::UnsupportedComponent))
}

fn parse_content_alignment(
    property: PropertyId,
    components: &[&ValueComponent],
) -> Result<ContentAlignment, SpecifiedValueParseError> {
    let (first, second) = alignment_keywords(property, components)?;
    let first = first.canonical();
    let second = second.as_ref().map(CssKeywordValue::canonical);
    if second.is_none() {
        if first == "normal" {
            return Ok(ContentAlignment::Normal);
        }
        if let Some(distribution) = AlignmentDistribution::from_keyword(first) {
            return Ok(ContentAlignment::Distribution(distribution));
        }
    }
    if property == PropertyId::AlignContent
        && let Some(value) = baseline(first, second)
    {
        return Ok(ContentAlignment::Baseline(value));
    }
    if let Some((overflow, position)) = alignment_position(first, second) {
        let supported = match position {
            AlignmentPosition::SelfStart | AlignmentPosition::SelfEnd => false,
            AlignmentPosition::Left | AlignmentPosition::Right => {
                property == PropertyId::JustifyContent
            }
            _ => true,
        };
        if supported {
            return Ok(ContentAlignment::Position(overflow, position));
        }
    }
    Err(error(property, ErrorKind::UnsupportedComponent))
}

impl SpecifiedAdvancedLayoutValue {
    pub(crate) fn write_specified_css_text<Out: std::fmt::Write>(
        &self,
        out: &mut Out,
    ) -> std::fmt::Result {
        self.write_css_text(
            out,
            |out, length| length.value().write_css_text(out),
            |out, value| value.value().write_css_text(out),
            |out, value| out.write_str(value.repr()),
            |out, value| value.write_css_text(out),
            |out, value| match value {
                RuleWidth::Keyword(keyword) => out.write_str(keyword.keyword()),
                RuleWidth::Length(length) => length.value().write_css_text(out),
            },
        )
    }

    /// Returns the first viewport length in grammar order for dependency tracking.
    pub(crate) fn viewport_length(&self) -> Option<&CssLengthValue> {
        fn length(value: &SpecifiedLength) -> Option<&CssLengthValue> {
            value.value().unit().is_viewport().then(|| value.value())
        }
        fn percentage(value: &SpecifiedLengthPercentage) -> Option<&CssLengthValue> {
            match value.value() {
                CssLengthPercentageValue::Length(value) if value.unit().is_viewport() => {
                    Some(value)
                }
                _ => None,
            }
        }
        fn breadth(value: &GridTrackBreadth<SpecifiedLengthPercentage>) -> Option<&CssLengthValue> {
            match value {
                GridTrackBreadth::LengthPercentage(value) => percentage(value),
                _ => None,
            }
        }
        fn maximum(
            value: &GridTrackMaximum<SpecifiedLengthPercentage, CssNumberValue>,
        ) -> Option<&CssLengthValue> {
            match value {
                GridTrackMaximum::Breadth(value) => breadth(value),
                GridTrackMaximum::Fraction(_) => None,
            }
        }

        match self {
            Self::Gap(Some(value)) | Self::FlexBasis(FlexBasis::LengthPercentage(value)) => {
                percentage(value)
            }
            Self::ColumnWidth(Some(value)) | Self::ColumnRuleWidth(RuleWidth::Length(value)) => {
                length(value)
            }
            Self::BorderSpacing(values) => values.iter().find_map(length),
            Self::GridTracks(GridTracks::List(tracks)) => tracks
                .iter()
                .flat_map(GridTrackListItem::pattern)
                .find_map(|track| match track {
                    GridTrack::Breadth(value) => maximum(value),
                    GridTrack::MinMax(min, max) => breadth(min).or_else(|| maximum(max)),
                    GridTrack::FitContent(value) => percentage(value),
                }),
            _ => None,
        }
    }
}
