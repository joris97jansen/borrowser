use std::{collections::BTreeMap, sync::Arc};

use crate::{
    PropertyId,
    model::{ValueComponent, ValueSymbol, ValueToken},
    values::*,
};

use super::{
    advanced_layout::{advanced_length_percentage, validate_scalar},
    core::{decode_text, integer_value, keyword_value, number_value_from_parts},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind as ErrorKind, error},
    parse::is_trivia,
    value::SpecifiedLengthPercentage,
};

// Bound the normalized data, including tracks expanded by repeat().
const MAX_TRACKS: usize = 1024;

type SpecifiedTrack = GridTrack<SpecifiedLengthPercentage, CssNumberValue>;
type SpecifiedGridTracks = GridTracks<SpecifiedLengthPercentage, CssNumberValue>;

pub(super) fn parse_grid_tracks(
    property: PropertyId,
    components: &[&ValueComponent],
) -> Result<SpecifiedGridTracks, SpecifiedValueParseError> {
    let explicit = matches!(
        property,
        PropertyId::GridTemplateRows | PropertyId::GridTemplateColumns
    );
    if explicit
        && let [component] = components
        && keyword_value(property, component)?.is_some_and(|keyword| keyword.canonical() == "none")
    {
        return Ok(GridTracks::None);
    }

    let mut tracks = Vec::new();
    let mut expanded_count = 0;
    for component in components {
        if explicit
            && let ValueComponent::Function(function) = component
            && decode_text(property, &function.name, false)?.eq_ignore_ascii_case("repeat")
        {
            let arguments = function
                .components
                .iter()
                .filter(|component| !is_trivia(component))
                .collect::<Vec<_>>();
            let [count, comma, pattern @ ..] = arguments.as_slice() else {
                return Err(error(property, ErrorKind::UnsupportedFunction));
            };
            if !is_comma(comma) || pattern.is_empty() {
                return Err(error(property, ErrorKind::UnsupportedFunction));
            }
            let count = integer_value(property, count)?
                .filter(|value| value.value() > 0)
                .ok_or_else(|| error(property, ErrorKind::InvalidInteger))?
                .value() as usize;
            if count > (MAX_TRACKS - expanded_count) / pattern.len() {
                return Err(error(property, ErrorKind::ResourceLimitExceeded));
            }
            let pattern = pattern
                .iter()
                .map(|component| parse_track(property, component))
                .collect::<Result<Vec<_>, _>>()?;
            expanded_count += count * pattern.len();
            tracks.push(GridTrackListItem::Repeat {
                count,
                tracks: pattern.into(),
            });
        } else {
            if expanded_count == MAX_TRACKS {
                return Err(error(property, ErrorKind::ResourceLimitExceeded));
            }
            expanded_count += 1;
            tracks.push(GridTrackListItem::Track(parse_track(property, component)?));
        }
    }
    Ok(GridTracks::List(tracks.into()))
}

fn parse_track(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedTrack, SpecifiedValueParseError> {
    if let ValueComponent::Function(function) = component {
        let name = decode_text(property, &function.name, false)?;
        let arguments = function
            .components
            .iter()
            .filter(|component| !is_trivia(component))
            .collect::<Vec<_>>();
        return match arguments.as_slice() {
            [min, comma, max] if name.eq_ignore_ascii_case("minmax") && is_comma(comma) => Ok(
                GridTrack::MinMax(track_breadth(property, min)?, track_maximum(property, max)?),
            ),
            [limit] if name.eq_ignore_ascii_case("fit-content") => Ok(GridTrack::FitContent(
                advanced_length_percentage(property, limit)?,
            )),
            _ => Err(error(property, ErrorKind::UnsupportedFunction)),
        };
    }
    Ok(GridTrack::Breadth(track_maximum(property, component)?))
}

fn is_comma(component: &ValueComponent) -> bool {
    matches!(
        component,
        ValueComponent::Token(ValueToken::Symbol {
            kind: ValueSymbol::Comma,
            ..
        })
    )
}

fn track_maximum(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<GridTrackMaximum<SpecifiedLengthPercentage, CssNumberValue>, SpecifiedValueParseError> {
    if let ValueComponent::Token(ValueToken::Dimension {
        span,
        kind,
        number,
        unit,
    }) = component
        && decode_text(property, unit, false)?.eq_ignore_ascii_case("fr")
    {
        let number = number_value_from_parts(property, *span, *kind, number)?;
        validate_scalar(property, &number)?;
        return Ok(GridTrackMaximum::Fraction(number));
    }
    track_breadth(property, component).map(GridTrackMaximum::Breadth)
}

fn track_breadth(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<GridTrackBreadth<SpecifiedLengthPercentage>, SpecifiedValueParseError> {
    let keyword = keyword_value(property, component)?;
    Ok(match keyword.as_ref().map(CssKeywordValue::canonical) {
        Some("auto") => GridTrackBreadth::Auto,
        Some("min-content") => GridTrackBreadth::MinContent,
        Some("max-content") => GridTrackBreadth::MaxContent,
        _ => GridTrackBreadth::LengthPercentage(advanced_length_percentage(property, component)?),
    })
}

pub(super) fn parse_grid_line(
    property: PropertyId,
    components: &[&ValueComponent],
) -> Result<GridLine, SpecifiedValueParseError> {
    if let [component] = components
        && keyword_value(property, component)?.is_some_and(|keyword| keyword.canonical() == "auto")
    {
        return Ok(GridLine::Auto);
    }

    let invalid = || error(property, ErrorKind::UnsupportedComponent);
    let mut span = false;
    let mut index = None;
    let mut name = None;
    for (position, component) in components.iter().enumerate() {
        if let ValueComponent::Token(ValueToken::Ident { text, .. }) = component {
            let ident = decode_text(property, text, false)?;
            let keyword = ident.to_ascii_lowercase();
            if keyword == "span" && !span && (position == 0 || position + 1 == components.len()) {
                span = true;
            } else if name.is_none()
                && !ident.is_empty()
                && !matches!(keyword.as_str(), "auto" | "span" | "default")
                && CssWideKeyword::from_canonical(&keyword).is_none()
            {
                name = Some(Arc::from(ident));
            } else {
                return Err(invalid());
            }
        } else if index.is_none() {
            index = Some(
                integer_value(property, component)?
                    .ok_or_else(invalid)?
                    .value(),
            );
        } else {
            return Err(invalid());
        }
    }

    match (span, index, name) {
        (true, Some(count), name) if count > 0 => Ok(GridLine::Span {
            count: count as u32,
            name,
        }),
        (true, None, Some(name)) => Ok(GridLine::Span {
            count: 1,
            name: Some(name),
        }),
        (false, Some(index), name) if index != 0 => Ok(GridLine::Line { index, name }),
        (false, None, Some(name)) => Ok(GridLine::Named(name)),
        _ => Err(invalid()),
    }
}

pub(super) fn parse_grid_areas(
    property: PropertyId,
    components: &[&ValueComponent],
) -> Result<Option<GridAreas>, SpecifiedValueParseError> {
    if let [component] = components
        && keyword_value(property, component)?.is_some_and(|keyword| keyword.canonical() == "none")
    {
        return Ok(None);
    }

    let invalid = || error(property, ErrorKind::UnsupportedComponent);
    let limit = || error(property, ErrorKind::ResourceLimitExceeded);
    let mut areas = BTreeMap::<Arc<str>, (GridArea, usize)>::new();
    let mut columns = None;
    for (row, component) in components.iter().enumerate() {
        let ValueComponent::Token(ValueToken::String { text, .. }) = component else {
            return Err(invalid());
        };
        let decoded = decode_text(property, text, true)?;
        let mut rest = decoded.as_str();
        let mut column = 0;
        while !rest.is_empty() {
            let first = rest.chars().next().expect("nonempty row");
            if css_whitespace(first) {
                rest = rest.trim_start_matches(css_whitespace);
                continue;
            }
            let classifier: fn(char) -> bool = if first == '.' {
                |ch| ch == '.'
            } else if ident_code_point(first) {
                ident_code_point
            } else {
                return Err(invalid());
            };
            let end = rest.find(|ch| !classifier(ch)).unwrap_or(rest.len());
            if column >= MAX_GRID_AREA_CELLS / (row + 1) {
                return Err(limit());
            }
            if first != '.' {
                let name = &rest[..end];
                if let Some((area, count)) = areas.get_mut(name) {
                    area.rows.end = row + 1;
                    area.columns.start = area.columns.start.min(column);
                    area.columns.end = area.columns.end.max(column + 1);
                    *count += 1;
                } else {
                    let name: Arc<str> = Arc::from(name);
                    areas.insert(
                        Arc::clone(&name),
                        (
                            GridArea {
                                name,
                                rows: row..row + 1,
                                columns: column..column + 1,
                            },
                            1,
                        ),
                    );
                }
            }
            column += 1;
            rest = &rest[end..];
        }
        if column == 0 || columns.is_some_and(|width| width != column) {
            return Err(invalid());
        }
        columns = Some(column);
    }

    let mut rectangles = Vec::with_capacity(areas.len());
    for (area, count) in areas.into_values() {
        if area.rows.len() * area.columns.len() != count {
            return Err(invalid());
        }
        rectangles.push(area);
    }
    Ok(Some(GridAreas::new(
        components.len(),
        columns.ok_or_else(invalid)?,
        rectangles.into(),
    )))
}

fn css_whitespace(ch: char) -> bool {
    matches!(ch, '\t' | '\n' | '\x0c' | '\r' | ' ')
}

fn ident_code_point(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') || !ch.is_ascii()
}
