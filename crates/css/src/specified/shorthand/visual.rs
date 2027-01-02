use crate::{
    model::ValueSymbol,
    specified::visual::{VisualParser, comma, slash},
    syntax::{CssNumericKind, CssSpan},
};

use super::*;

pub(super) fn expand(
    shorthand: ShorthandId,
    value: &DeclarationValue,
) -> Result<ShorthandExpansion, ShorthandExpansionError> {
    let components = non_trivia_components(shorthand, value)?;
    let span = value.span();
    let longhands = shorthand.longhands();
    let values = if let Some(value) = css_wide_shorthand_value(shorthand, &components)? {
        vec![value; longhands.len()]
    } else {
        match shorthand {
            ShorthandId::Background => background(shorthand, &components, span)?,
            ShorthandId::BorderRadius => radii(shorthand, &components, span)?,
            ShorthandId::BorderWidth | ShorthandId::BorderStyle | ShorthandId::BorderColor => {
                four_sides(shorthand, &components)?
                    .map(component_value)
                    .into()
            }
            _ => border(shorthand, &components, span)?,
        }
    };
    let mut expanded = Vec::with_capacity(longhands.len());
    for (index, (&property, value)) in longhands.iter().zip(values).enumerate() {
        parse_specified_declaration_value(property, &value)
            .map_err(|error| rejected(shorthand, property, error.kind()))?;
        expanded.push(ExpandedLonghandDeclaration::new(
            property,
            value,
            index as u16,
        ));
    }
    Ok(ShorthandExpansion::new(shorthand, expanded))
}

fn unsupported(shorthand: ShorthandId) -> ShorthandExpansionError {
    ShorthandExpansionError::new(shorthand, ShorthandExpansionErrorKind::UnsupportedComponent)
}

fn rejected(
    shorthand: ShorthandId,
    property: PropertyId,
    kind: SpecifiedValueParseErrorKind,
) -> ShorthandExpansionError {
    ShorthandExpansionError::new(
        shorthand,
        ShorthandExpansionErrorKind::LonghandValueRejected { property, kind },
    )
}

fn duplicate(shorthand: ShorthandId, property: PropertyId) -> ShorthandExpansionError {
    ShorthandExpansionError::new(
        shorthand,
        ShorthandExpansionErrorKind::DuplicateComponent { property },
    )
}

fn four_sides<'a>(
    shorthand: ShorthandId,
    components: &[&'a ValueComponent],
) -> Result<[&'a ValueComponent; 4], ShorthandExpansionError> {
    Ok(match *components {
        [top] => [top; 4],
        [top, right] => [top, right, top, right],
        [top, right, bottom] => [top, right, bottom, right],
        [top, right, bottom, left] => [top, right, bottom, left],
        _ => return Err(unsupported(shorthand)),
    })
}

fn radii(
    shorthand: ShorthandId,
    components: &[&ValueComponent],
    span: CssSpan,
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    let mut groups = components.splitn(2, |component| slash(component));
    let x = four_sides(
        shorthand,
        groups.next().expect("split always produces a group"),
    )?;
    let y = groups
        .next()
        .map(|group| four_sides(shorthand, group))
        .transpose()?
        .unwrap_or(x);
    Ok(x.into_iter()
        .zip(y)
        .map(|(x, y)| DeclarationValue {
            span,
            components: vec![x.clone(), y.clone()],
        })
        .collect())
}

fn border(
    shorthand: ShorthandId,
    components: &[&ValueComponent],
    span: CssSpan,
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    let slots = &shorthand.longhands()[..3];
    let mut values = [None, None, None];
    for component in components {
        let value = component_value(component);
        let Some(index) = slots
            .iter()
            .position(|property| parse_specified_value(*property, &value).is_ok())
        else {
            return Err(unsupported(shorthand));
        };
        if values[index].replace(value).is_some() {
            return Err(duplicate(shorthand, slots[index]));
        }
    }
    let values = values.map(|value| value.unwrap_or_else(|| initial_reset_value(span)));
    Ok(values
        .into_iter()
        .cycle()
        .take(shorthand.longhands().len())
        .collect())
}

fn background(
    shorthand: ShorthandId,
    components: &[&ValueComponent],
    span: CssSpan,
) -> Result<Vec<DeclarationValue>, ShorthandExpansionError> {
    use PropertyId::*;
    let mut groups = components.split(|component| comma(component)).peekable();
    let mut color = initial_reset_value(span);
    let [
        mut image,
        mut repeat,
        mut position,
        mut size,
        mut origin,
        mut clip,
        mut attachment,
    ] = std::array::from_fn::<_, 7, _>(|_| Vec::new());
    while let Some(mut layer) = groups.next() {
        if layer.is_empty() {
            return Err(unsupported(shorthand));
        }
        let mut selected_image = None;
        let mut selected_repeat = None;
        let mut selected_position = None;
        let mut selected_size = None;
        let mut selected_origin = None;
        let mut selected_clip = None;
        let mut selected_attachment = None;
        let mut selected_color = None;
        while let [first, ..] = layer {
            let parser = |property| VisualParser { property };
            let keyword = parser(BackgroundImage)
                .keyword(first)
                .map_err(|error| rejected(shorthand, BackgroundImage, error.kind()))?;
            let (property, target, count) = if keyword.as_deref() == Some("none")
                || matches!(
                    first,
                    ValueComponent::Function(_)
                        | ValueComponent::Token(ValueToken::Url { .. } | ValueToken::BadUrl { .. })
                ) {
                (BackgroundImage, &mut selected_image, 1)
            } else if parser(BackgroundRepeat).repeat(&layer[..1]).is_ok() {
                let count =
                    if layer.len() >= 2 && parser(BackgroundRepeat).repeat(&layer[..2]).is_ok() {
                        2
                    } else {
                        1
                    };
                (BackgroundRepeat, &mut selected_repeat, count)
            } else if parser(BackgroundOrigin).background_box(first).is_ok() {
                if selected_origin.is_none() {
                    (BackgroundOrigin, &mut selected_origin, 1)
                } else {
                    (BackgroundClip, &mut selected_clip, 1)
                }
            } else if parser(BackgroundAttachment).attachment(first).is_ok() {
                (BackgroundAttachment, &mut selected_attachment, 1)
            } else if parse_specified_value(BackgroundColor, &component_value(first)).is_ok() {
                if groups.peek().is_some() {
                    return Err(rejected(
                        shorthand,
                        BackgroundColor,
                        SpecifiedValueParseErrorKind::UnsupportedComponent,
                    ));
                }
                (BackgroundColor, &mut selected_color, 1)
            } else {
                let count = if layer.len() >= 2
                    && parser(BackgroundPosition).position(&layer[..2]).is_ok()
                {
                    2
                } else {
                    1
                };
                parser(BackgroundPosition)
                    .position(&layer[..count])
                    .map_err(|error| rejected(shorthand, BackgroundPosition, error.kind()))?;
                if selected_position.replace(&layer[..count]).is_some() {
                    return Err(duplicate(shorthand, BackgroundPosition));
                }
                layer = &layer[count..];
                if let [separator, rest @ ..] = layer
                    && slash(separator)
                {
                    if rest.is_empty() {
                        return Err(unsupported(shorthand));
                    }
                    let count =
                        if rest.len() >= 2 && parser(BackgroundSize).size(&rest[..2]).is_ok() {
                            2
                        } else {
                            1
                        };
                    parser(BackgroundSize)
                        .size(&rest[..count])
                        .map_err(|error| rejected(shorthand, BackgroundSize, error.kind()))?;
                    selected_size = Some(&rest[..count]);
                    layer = &rest[count..];
                }
                continue;
            };
            if target.replace(&layer[..count]).is_some() {
                return Err(duplicate(shorthand, property));
            }
            layer = &layer[count..];
        }
        if let Some([component]) = selected_color {
            color = component_value(component);
        }
        append_layer(&mut image, selected_image, BackgroundImage, span);
        append_layer(&mut repeat, selected_repeat, BackgroundRepeat, span);
        append_layer(&mut position, selected_position, BackgroundPosition, span);
        append_layer(&mut size, selected_size, BackgroundSize, span);
        append_layer(&mut origin, selected_origin, BackgroundOrigin, span);
        append_layer(
            &mut clip,
            selected_clip.or(selected_origin),
            BackgroundClip,
            span,
        );
        append_layer(
            &mut attachment,
            selected_attachment,
            BackgroundAttachment,
            span,
        );
    }
    Ok(std::iter::once(color)
        .chain(
            [image, repeat, position, size, origin, clip, attachment]
                .map(|components| DeclarationValue { span, components }),
        )
        .collect())
}

fn append_layer(
    output: &mut Vec<ValueComponent>,
    values: Option<&[&ValueComponent]>,
    property: PropertyId,
    span: CssSpan,
) {
    if !output.is_empty() {
        output.push(ValueComponent::Token(ValueToken::Symbol {
            span,
            kind: ValueSymbol::Comma,
        }));
    }
    if let Some(values) = values {
        output.extend(values.iter().map(|component| (*component).clone()));
    } else {
        let crate::InitialStyleValue::Visual(initial) = property.initial_value() else {
            unreachable!("background layer components have registered visual initials");
        };
        output.extend(
            initial
                .initial_text()
                .split_ascii_whitespace()
                .map(|value| {
                    let text = |value: &str| ValueText {
                        span: Some(span),
                        text: Some(value.into()),
                    };
                    ValueComponent::Token(if let Some(number) = value.strip_suffix('%') {
                        ValueToken::Percentage {
                            span,
                            kind: CssNumericKind::Integer,
                            text: text(number),
                        }
                    } else {
                        ValueToken::Ident {
                            span,
                            text: text(value),
                        }
                    })
                }),
        );
    }
}
