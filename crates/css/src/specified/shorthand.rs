mod advanced_layout;
mod visual;

use crate::{
    model::{DeclarationValue, ValueComponent, ValueText, ValueToken},
    properties::{PropertyId, ShorthandId},
    values::CssWideKeyword,
};
use std::fmt::Write;

use super::{
    SpecifiedValueLimits,
    error::SpecifiedValueParseErrorKind,
    parse::{parse_specified_declaration_value, parse_specified_value},
};

const DEFAULT_EXPANSION_ORDER: u16 = 0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShorthandExpansion {
    shorthand: ShorthandId,
    longhands: Vec<ExpandedLonghandDeclaration>,
}

impl ShorthandExpansion {
    fn new(shorthand: ShorthandId, longhands: Vec<ExpandedLonghandDeclaration>) -> Self {
        Self {
            shorthand,
            longhands,
        }
    }

    pub fn shorthand(&self) -> ShorthandId {
        self.shorthand
    }

    pub fn longhands(&self) -> &[ExpandedLonghandDeclaration] {
        &self.longhands
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpandedLonghandDeclaration {
    property: PropertyId,
    value: DeclarationValue,
    expansion_order: u16,
}

impl ExpandedLonghandDeclaration {
    fn new(property: PropertyId, value: DeclarationValue, expansion_order: u16) -> Self {
        Self {
            property,
            value,
            expansion_order,
        }
    }

    pub fn property(&self) -> PropertyId {
        self.property
    }

    pub fn value(&self) -> &DeclarationValue {
        &self.value
    }

    pub fn expansion_order(&self) -> u16 {
        self.expansion_order
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShorthandExpansionError {
    shorthand: ShorthandId,
    kind: ShorthandExpansionErrorKind,
}

impl ShorthandExpansionError {
    pub(crate) fn new(shorthand: ShorthandId, kind: ShorthandExpansionErrorKind) -> Self {
        Self { shorthand, kind }
    }

    pub fn shorthand(&self) -> ShorthandId {
        self.shorthand
    }

    pub fn kind(&self) -> &ShorthandExpansionErrorKind {
        &self.kind
    }
}

impl std::fmt::Display for ShorthandExpansionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "shorthand '{}' value rejected: {}",
            self.shorthand.name(),
            self.kind.as_debug_label()
        )
    }
}

impl std::error::Error for ShorthandExpansionError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShorthandExpansionErrorKind {
    ViewportUnavailable(crate::values::ViewportUnavailable),
    ResourceLimitExceeded,
    EmptyValue,
    UnsupportedComponent,
    DuplicateComponent {
        property: PropertyId,
    },
    AmbiguousComponent,
    UnsupportedCssWideKeyword,
    LonghandValueRejected {
        property: PropertyId,
        kind: SpecifiedValueParseErrorKind,
    },
}

impl ShorthandExpansionErrorKind {
    pub fn as_debug_label(&self) -> &'static str {
        match self {
            Self::ViewportUnavailable(reason) => reason.label(),
            Self::ResourceLimitExceeded => "resource-limit-exceeded",
            Self::EmptyValue => "empty-value",
            Self::UnsupportedComponent => "unsupported-component",
            Self::DuplicateComponent { .. } => "duplicate-component",
            Self::AmbiguousComponent => "ambiguous-component",
            Self::UnsupportedCssWideKeyword => "unsupported-css-wide-keyword",
            Self::LonghandValueRejected { .. } => "longhand-value-rejected",
        }
    }
}

pub fn expand_shorthand_declaration(
    shorthand: ShorthandId,
    value: &DeclarationValue,
) -> Result<ShorthandExpansion, ShorthandExpansionError> {
    match shorthand {
        ShorthandId::Outline => expand_outline(value),
        ShorthandId::Inset => expand_inset(value),
        ShorthandId::PageBreakAfter
        | ShorthandId::PageBreakBefore
        | ShorthandId::PageBreakInside => expand_page_break_alias(shorthand, value),
        ShorthandId::Background
        | ShorthandId::Border
        | ShorthandId::BorderBottom
        | ShorthandId::BorderLeft
        | ShorthandId::BorderRight
        | ShorthandId::BorderTop
        | ShorthandId::BorderWidth
        | ShorthandId::BorderStyle
        | ShorthandId::BorderColor
        | ShorthandId::BorderRadius => visual::expand(shorthand, value),
        _ => advanced_layout::expand(shorthand, value),
    }
}

/// Deterministic debug snapshot for one supported shorthand expansion attempt.
///
/// This uses the real shorthand expansion path and then validates every emitted
/// longhand through the real property-aware specified-value parser.
pub fn shorthand_expansion_debug_snapshot(
    shorthand: ShorthandId,
    value: &DeclarationValue,
) -> String {
    let mut output = String::from("version: 1\nshorthand-expansion\n");
    writeln!(&mut output, "shorthand: {}", shorthand.name()).expect("write snapshot");

    let expansion = match expand_shorthand_declaration(shorthand, value) {
        Ok(expansion) => expansion,
        Err(error) => {
            writeln!(&mut output, "result: rejected").expect("write snapshot");
            append_shorthand_expansion_error(&mut output, &error);
            return output;
        }
    };

    writeln!(&mut output, "result: expanded").expect("write snapshot");
    writeln!(&mut output, "longhands: {}", expansion.longhands().len()).expect("write snapshot");
    for (index, longhand) in expansion.longhands().iter().enumerate() {
        writeln!(
            &mut output,
            "longhand[{index}]: {}",
            longhand.property().name()
        )
        .expect("write snapshot");
        writeln!(
            &mut output,
            "  expansion-order: {}",
            longhand.expansion_order()
        )
        .expect("write snapshot");

        match parse_specified_declaration_value(longhand.property(), longhand.value()) {
            Ok(specified) => {
                writeln!(&mut output, "  longhand-parse: accepted").expect("write snapshot");
                let specified_kind = specified
                    .property_value()
                    .map(|value| value.kind().as_debug_label())
                    .unwrap_or("css-wide-keyword");
                writeln!(&mut output, "  specified-kind: {specified_kind}")
                    .expect("write snapshot");
                writeln!(&mut output, "  specified: {}", specified.to_css_text())
                    .expect("write snapshot");
            }
            Err(error) => {
                writeln!(&mut output, "  longhand-parse: rejected").expect("write snapshot");
                writeln!(
                    &mut output,
                    "  specified-error: {}",
                    error.kind().as_debug_label()
                )
                .expect("write snapshot");
            }
        }
    }

    output
}

fn append_shorthand_expansion_error(output: &mut String, error: &ShorthandExpansionError) {
    writeln!(output, "error: {}", error.kind().as_debug_label()).expect("write snapshot");
    match error.kind() {
        ShorthandExpansionErrorKind::DuplicateComponent { property } => {
            writeln!(output, "error-property: {}", property.name()).expect("write snapshot");
        }
        ShorthandExpansionErrorKind::LonghandValueRejected { property, kind } => {
            writeln!(output, "error-property: {}", property.name()).expect("write snapshot");
            writeln!(output, "longhand-error: {}", kind.as_debug_label()).expect("write snapshot");
        }
        ShorthandExpansionErrorKind::ViewportUnavailable(_)
        | ShorthandExpansionErrorKind::ResourceLimitExceeded
        | ShorthandExpansionErrorKind::EmptyValue
        | ShorthandExpansionErrorKind::UnsupportedComponent
        | ShorthandExpansionErrorKind::AmbiguousComponent
        | ShorthandExpansionErrorKind::UnsupportedCssWideKeyword => {}
    }
}

fn expand_inset(value: &DeclarationValue) -> Result<ShorthandExpansion, ShorthandExpansionError> {
    let shorthand = ShorthandId::Inset;
    let components = non_trivia_components(shorthand, value)?;
    let sides = match *components.as_slice() {
        [top] => [top; 4],
        [top, right] => [top, right, top, right],
        [top, right, bottom] => [top, right, bottom, right],
        [top, right, bottom, left] => [top, right, bottom, left],
        _ => {
            return Err(ShorthandExpansionError::new(
                shorthand,
                ShorthandExpansionErrorKind::UnsupportedComponent,
            ));
        }
    };
    let css_wide = css_wide_shorthand_value(shorthand, &components)?;
    let mut expanded = Vec::with_capacity(sides.len());

    for (index, (&property, component)) in shorthand.longhands().iter().zip(sides).enumerate() {
        let value = if let Some(css_wide) = &css_wide {
            css_wide.clone()
        } else {
            let value = component_value(component);
            parse_specified_value(property, &value).map_err(|error| {
                ShorthandExpansionError::new(
                    shorthand,
                    ShorthandExpansionErrorKind::LonghandValueRejected {
                        property,
                        kind: error.kind(),
                    },
                )
            })?;
            value
        };
        expanded.push(ExpandedLonghandDeclaration::new(
            property,
            value,
            index as u16,
        ));
    }
    Ok(ShorthandExpansion::new(shorthand, expanded))
}

fn expand_page_break_alias(
    shorthand: ShorthandId,
    value: &DeclarationValue,
) -> Result<ShorthandExpansion, ShorthandExpansionError> {
    let unsupported = || {
        ShorthandExpansionError::new(shorthand, ShorthandExpansionErrorKind::UnsupportedComponent)
    };
    let components = non_trivia_components(shorthand, value)?;
    let expanded = if let Some(css_wide) = css_wide_shorthand_value(shorthand, &components)? {
        css_wide
    } else {
        let [component @ ValueComponent::Token(ValueToken::Ident { span, text })] =
            components.as_slice()
        else {
            return Err(unsupported());
        };
        let keyword = text.text.as_deref().ok_or_else(unsupported)?;
        match keyword.to_ascii_lowercase().as_str() {
            "auto" | "avoid" => component_value(component),
            "left" | "right" if shorthand != ShorthandId::PageBreakInside => {
                component_value(component)
            }
            "always" if shorthand != ShorthandId::PageBreakInside => ident_value(*span, "page"),
            _ => return Err(unsupported()),
        }
    };
    Ok(ShorthandExpansion::new(
        shorthand,
        vec![ExpandedLonghandDeclaration::new(
            shorthand.longhands()[0],
            expanded,
            DEFAULT_EXPANSION_ORDER,
        )],
    ))
}

fn expand_outline(value: &DeclarationValue) -> Result<ShorthandExpansion, ShorthandExpansionError> {
    let components = non_trivia_components(ShorthandId::Outline, value)?;
    if let Some(css_wide) = css_wide_shorthand_value(ShorthandId::Outline, &components)? {
        return Ok(outline_expansion(
            value,
            css_wide.clone(),
            css_wide.clone(),
            css_wide,
        ));
    }

    let mut outline = OutlineExpansionParts::default();
    for component in components {
        let slot = classify_outline_component(component)?;
        outline.record(slot, component_value(component))?;
    }

    Ok(outline_expansion(
        value,
        outline
            .color
            .unwrap_or_else(|| initial_reset_value(value.span())),
        outline
            .style
            .unwrap_or_else(|| initial_reset_value(value.span())),
        outline
            .width
            .unwrap_or_else(|| initial_reset_value(value.span())),
    ))
}

fn outline_expansion(
    value: &DeclarationValue,
    color: DeclarationValue,
    style: DeclarationValue,
    width: DeclarationValue,
) -> ShorthandExpansion {
    let _ = value;
    ShorthandExpansion::new(
        ShorthandId::Outline,
        vec![
            ExpandedLonghandDeclaration::new(
                PropertyId::OutlineColor,
                color,
                DEFAULT_EXPANSION_ORDER,
            ),
            ExpandedLonghandDeclaration::new(PropertyId::OutlineStyle, style, 1),
            ExpandedLonghandDeclaration::new(PropertyId::OutlineWidth, width, 2),
        ],
    )
}

#[derive(Default)]
struct OutlineExpansionParts {
    color: Option<DeclarationValue>,
    style: Option<DeclarationValue>,
    width: Option<DeclarationValue>,
}

impl OutlineExpansionParts {
    fn record(
        &mut self,
        slot: OutlineExpansionSlot,
        value: DeclarationValue,
    ) -> Result<(), ShorthandExpansionError> {
        let target = match slot {
            OutlineExpansionSlot::Color => &mut self.color,
            OutlineExpansionSlot::Style => &mut self.style,
            OutlineExpansionSlot::Width => &mut self.width,
        };
        if target.is_some() {
            return Err(ShorthandExpansionError::new(
                ShorthandId::Outline,
                ShorthandExpansionErrorKind::DuplicateComponent {
                    property: slot.property(),
                },
            ));
        }

        *target = Some(value);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutlineExpansionSlot {
    Color,
    Style,
    Width,
}

impl OutlineExpansionSlot {
    fn property(self) -> PropertyId {
        match self {
            Self::Color => PropertyId::OutlineColor,
            Self::Style => PropertyId::OutlineStyle,
            Self::Width => PropertyId::OutlineWidth,
        }
    }
}

fn classify_outline_component(
    component: &ValueComponent,
) -> Result<OutlineExpansionSlot, ShorthandExpansionError> {
    let candidates = [
        (OutlineExpansionSlot::Color, PropertyId::OutlineColor),
        (OutlineExpansionSlot::Style, PropertyId::OutlineStyle),
        (OutlineExpansionSlot::Width, PropertyId::OutlineWidth),
    ];
    let value = component_value(component);
    let mut matches = Vec::new();
    let mut errors = Vec::new();

    for (slot, property) in candidates {
        match parse_specified_value(property, &value) {
            Ok(_) => matches.push(slot),
            Err(error) => errors.push((property, error.kind())),
        }
    }

    match matches.as_slice() {
        [slot] => Ok(*slot),
        [] => Err(shorthand_component_error(component, &errors)),
        _ => Err(ShorthandExpansionError::new(
            ShorthandId::Outline,
            ShorthandExpansionErrorKind::AmbiguousComponent,
        )),
    }
}

fn shorthand_component_error(
    component: &ValueComponent,
    errors: &[(PropertyId, SpecifiedValueParseErrorKind)],
) -> ShorthandExpansionError {
    let preferred = match component {
        ValueComponent::Token(ValueToken::Hash { .. }) => PropertyId::OutlineColor,
        ValueComponent::Token(ValueToken::Dimension { .. } | ValueToken::Number { .. }) => {
            PropertyId::OutlineWidth
        }
        ValueComponent::Function(_) => PropertyId::OutlineColor,
        _ => {
            return ShorthandExpansionError::new(
                ShorthandId::Outline,
                ShorthandExpansionErrorKind::UnsupportedComponent,
            );
        }
    };

    if let Some((property, kind)) = errors
        .iter()
        .find(|(property, _)| *property == preferred)
        .copied()
    {
        return ShorthandExpansionError::new(
            ShorthandId::Outline,
            ShorthandExpansionErrorKind::LonghandValueRejected { property, kind },
        );
    }

    ShorthandExpansionError::new(
        ShorthandId::Outline,
        ShorthandExpansionErrorKind::UnsupportedComponent,
    )
}

fn non_trivia_components(
    shorthand: ShorthandId,
    value: &DeclarationValue,
) -> Result<Vec<&ValueComponent>, ShorthandExpansionError> {
    let limits = SpecifiedValueLimits::default();
    if value.components.len() > limits.max_components_per_value {
        return Err(ShorthandExpansionError::new(
            shorthand,
            ShorthandExpansionErrorKind::ResourceLimitExceeded,
        ));
    }

    let components = value
        .components
        .iter()
        .filter(|component| !is_trivia(component))
        .collect::<Vec<_>>();
    if components.is_empty() {
        return Err(ShorthandExpansionError::new(
            shorthand,
            ShorthandExpansionErrorKind::EmptyValue,
        ));
    }

    Ok(components)
}

fn css_wide_shorthand_value(
    shorthand: ShorthandId,
    components: &[&ValueComponent],
) -> Result<Option<DeclarationValue>, ShorthandExpansionError> {
    let [component] = components else {
        return Ok(None);
    };
    let property = shorthand.longhands()[0];
    let keyword = super::core::keyword_value(property, component).map_err(|error| {
        ShorthandExpansionError::new(
            shorthand,
            ShorthandExpansionErrorKind::LonghandValueRejected {
                property,
                kind: error.kind(),
            },
        )
    })?;
    let Some(keyword) = keyword
        .as_ref()
        .and_then(|keyword| CssWideKeyword::from_canonical(keyword.canonical()))
    else {
        return Ok(None);
    };

    if !keyword.is_supported_for_current_cascade() {
        return Err(ShorthandExpansionError::new(
            shorthand,
            ShorthandExpansionErrorKind::UnsupportedCssWideKeyword,
        ));
    }

    Ok(Some(DeclarationValue {
        span: component.span(),
        components: vec![(*component).clone()],
    }))
}

fn component_value(component: &ValueComponent) -> DeclarationValue {
    DeclarationValue {
        span: component.span(),
        components: vec![component.clone()],
    }
}

fn initial_reset_value(span: crate::syntax::CssSpan) -> DeclarationValue {
    ident_value(span, "initial")
}

fn ident_value(span: crate::syntax::CssSpan, keyword: &str) -> DeclarationValue {
    DeclarationValue {
        span,
        components: vec![ValueComponent::Token(ValueToken::Ident {
            span,
            text: ValueText {
                span: Some(span),
                text: Some(keyword.to_string()),
            },
        })],
    }
}

fn is_trivia(component: &ValueComponent) -> bool {
    matches!(
        component,
        ValueComponent::Token(ValueToken::Whitespace { .. } | ValueToken::Comment { .. })
    )
}
