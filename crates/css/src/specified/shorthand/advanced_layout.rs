use crate::{
    PropertyId, ShorthandId,
    model::{DeclarationValue, ValueComponent, ValueToken},
    syntax::CssSpan,
    values::GridLine,
};

use super::{
    ExpandedLonghandDeclaration, ShorthandExpansion, ShorthandExpansionError,
    ShorthandExpansionErrorKind as ErrorKind, component_value, css_wide_shorthand_value,
    ident_value, initial_reset_value, non_trivia_components,
};
use crate::specified::{core::keyword_value, grid::parse_grid_line, parse_specified_value};

pub(super) fn expand(
    shorthand: ShorthandId,
    value: &DeclarationValue,
) -> Result<ShorthandExpansion, ShorthandExpansionError> {
    let components = non_trivia_components(shorthand, value)?;
    let longhands = shorthand.longhands();
    let values = if let Some(css_wide) = css_wide_shorthand_value(shorthand, &components)? {
        vec![css_wide; longhands.len()]
    } else {
        match shorthand {
            ShorthandId::FlexFlow | ShorthandId::ColumnRule => {
                unordered(shorthand, &components, value.span())?
            }
            ShorthandId::Columns => columns(shorthand, &components, value.span())?,
            ShorthandId::Gap
            | ShorthandId::GridGap
            | ShorthandId::GridRowGap
            | ShorthandId::GridColumnGap => {
                let values = match (longhands.len(), components.as_slice()) {
                    (1, [component]) => vec![component_value(component)],
                    (2, [both]) => vec![component_value(both); 2],
                    (2, [row, column]) => vec![component_value(row), component_value(column)],
                    _ => return Err(invalid(shorthand)),
                };
                validate(shorthand, values)?
            }
            ShorthandId::Flex => validate(shorthand, flex(&components, value.span())?)?,
            ShorthandId::GridRow | ShorthandId::GridColumn | ShorthandId::GridArea => {
                grid_placement(shorthand, value.span(), &components)?
            }
            _ => unreachable!("not an advanced layout shorthand"),
        }
    };

    let expanded = longhands
        .iter()
        .zip(values)
        .enumerate()
        .map(|(index, (&property, value))| {
            ExpandedLonghandDeclaration::new(property, value, index as u16)
        })
        .collect();
    Ok(ShorthandExpansion::new(shorthand, expanded))
}

fn invalid(shorthand: ShorthandId) -> ShorthandExpansionError {
    ShorthandExpansionError::new(shorthand, ErrorKind::UnsupportedComponent)
}

fn validate(
    shorthand: ShorthandId,
    values: Vec<DeclarationValue>,
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    for (&property, value) in shorthand.longhands().iter().zip(&values) {
        parse_specified_value(property, value).map_err(|error| {
            ShorthandExpansionError::new(
                shorthand,
                ErrorKind::LonghandValueRejected {
                    property,
                    kind: error.kind(),
                },
            )
        })?;
    }
    Ok(values)
}

fn unordered(
    shorthand: ShorthandId,
    components: &[&ValueComponent],
    span: CssSpan,
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    let longhands = shorthand.longhands();
    if components.len() > longhands.len() {
        return Err(invalid(shorthand));
    }
    let mut values = vec![None; longhands.len()];
    for component in components {
        assign(shorthand, &mut values, component_value(component))?;
    }
    Ok(reset_omitted(values, span))
}

fn assign(
    shorthand: ShorthandId,
    values: &mut [Option<DeclarationValue>],
    value: DeclarationValue,
) -> Result<(), ShorthandExpansionError> {
    for (&property, slot) in shorthand.longhands().iter().zip(values) {
        if parse_specified_value(property, &value).is_ok() {
            if slot.is_some() {
                return Err(ShorthandExpansionError::new(
                    shorthand,
                    ErrorKind::DuplicateComponent { property },
                ));
            }
            *slot = Some(value);
            return Ok(());
        }
    }
    Err(invalid(shorthand))
}

fn reset_omitted(values: Vec<Option<DeclarationValue>>, span: CssSpan) -> Vec<DeclarationValue> {
    values
        .into_iter()
        .map(|value| value.unwrap_or_else(|| initial_reset_value(span)))
        .collect()
}

fn columns(
    shorthand: ShorthandId,
    components: &[&ValueComponent],
    span: CssSpan,
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    if components.len() > 2 {
        return Err(invalid(shorthand));
    }
    let mut values = vec![None; 2];
    for component in components {
        let auto = keyword_value(PropertyId::ColumnWidth, component)
            .map_err(|_| invalid(shorthand))?
            .is_some_and(|keyword| keyword.canonical() == "auto");
        if !auto {
            // Prefer a count for a positive integer and width for a length or zero.
            assign(shorthand, &mut values, component_value(component))?;
        }
    }
    Ok(reset_omitted(values, span))
}

fn flex(
    components: &[&ValueComponent],
    span: CssSpan,
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    let shorthand = ShorthandId::Flex;
    if components.len() > 3 {
        return Err(invalid(shorthand));
    }
    if let [component] = components
        && let Some(keyword) =
            keyword_value(PropertyId::FlexBasis, component).map_err(|_| invalid(shorthand))?
    {
        match keyword.canonical() {
            "none" => {
                return Ok(vec![
                    literal(span, "0"),
                    literal(span, "0"),
                    literal(span, "auto"),
                ]);
            }
            "auto" => {
                return Ok(vec![
                    literal(span, "1"),
                    literal(span, "1"),
                    literal(span, "auto"),
                ]);
            }
            _ => {}
        }
    }

    // The pair of factors is contiguous. A number is a factor unless both
    // factors have already been consumed, in which case only zero can be a basis.
    let numeric = |component: &&ValueComponent| {
        matches!(component, ValueComponent::Token(ValueToken::Number { .. }))
    };
    let (factors, basis) = if numeric(&components[0]) {
        let factor_count = components
            .iter()
            .copied()
            .take(2)
            .take_while(numeric)
            .count();
        let (factors, rest) = components.split_at(factor_count);
        match rest {
            [] => (factors, None),
            [basis] => (factors, Some(*basis)),
            _ => return Err(invalid(shorthand)),
        }
    } else {
        let (basis, factors) = components.split_first().expect("nonempty shorthand");
        (factors, Some(*basis))
    };

    let grow = factors.first().map_or_else(
        || literal(span, "1"),
        |component| component_value(component),
    );
    let shrink = factors.get(1).map_or_else(
        || literal(span, "1"),
        |component| component_value(component),
    );
    let basis = basis.map_or_else(|| literal(span, "0px"), component_value);
    Ok(vec![grow, shrink, basis])
}

fn literal(span: CssSpan, text: &str) -> DeclarationValue {
    use crate::{model::ValueText, syntax::CssNumericKind};
    let text_value = |text: &str| ValueText {
        span: Some(span),
        text: Some(text.into()),
    };
    let kind = CssNumericKind::Integer;
    let token = match text {
        "0px" => ValueToken::Dimension {
            span,
            kind,
            number: text_value("0"),
            unit: text_value("px"),
        },
        "0" | "1" => ValueToken::Number {
            span,
            kind,
            text: text_value(text),
        },
        _ => return ident_value(span, text),
    };
    DeclarationValue {
        span,
        components: vec![ValueComponent::Token(token)],
    }
}

fn grid_placement(
    shorthand: ShorthandId,
    span: CssSpan,
    components: &[&ValueComponent],
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    let properties = shorthand.longhands();
    let slash = |component: &&ValueComponent| {
        matches!(
            component,
            ValueComponent::Token(ValueToken::Delim { value: '/', .. })
        )
    };
    let mut groups = components.split(slash);
    let mut values = Vec::with_capacity(properties.len());
    let mut named = Vec::with_capacity(properties.len());
    for (index, &property) in properties.iter().enumerate() {
        if let Some(group) = groups.next() {
            let line = parse_grid_line(property, group).map_err(|error| {
                ShorthandExpansionError::new(
                    shorthand,
                    ErrorKind::LonghandValueRejected {
                        property,
                        kind: error.kind(),
                    },
                )
            })?;
            named.push(matches!(line, GridLine::Named(_)));
            values.push(DeclarationValue {
                span,
                components: group.iter().map(|component| (*component).clone()).collect(),
            });
        } else {
            let start = if shorthand == ShorthandId::GridArea && index == 3 {
                1
            } else {
                0
            };
            named.push(named[start]);
            values.push(if named[start] {
                values[start].clone()
            } else {
                initial_reset_value(span)
            });
        }
    }
    if groups.next().is_some() {
        return Err(invalid(shorthand));
    }
    Ok(values)
}
