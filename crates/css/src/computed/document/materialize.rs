//! Single-element computed-style materialization.

use crate::{
    Length, PropertyId, PropertyInheritance,
    cascade::{
        CascadeDeclarationSource, CssWideResolvedSource, ResolvedStyle, ResolvedValueSource,
    },
    property_registry,
};

use super::{
    super::{builder::ComputedStyleBuilder, style::ComputedStyle, value::ComputedValue},
    error::ComputedStyleResolutionError,
};

/// Materializes the structured cascade handoff into a total computed style.
///
/// Rejected invalid declarations do not appear in `ResolvedStyle` winners.
/// Fallback is therefore applied by the cascade source carried in each entry:
/// another valid winner, inheritance, or the property's initial/default value.
pub fn compute_style_from_resolved_style(
    resolved_style: &ResolvedStyle,
    parent_style: Option<&ComputedStyle>,
) -> Result<ComputedStyle, ComputedStyleResolutionError> {
    compute_with_basis(resolved_style, parent_style, Default::default())
}

pub(super) fn compute_with_basis(
    resolved_style: &ResolvedStyle,
    parent_style: Option<&ComputedStyle>,
    basis: crate::values::ViewportBasis,
) -> Result<ComputedStyle, ComputedStyleResolutionError> {
    let mut builder = ComputedStyleBuilder::new();
    for property in property_registry().ids() {
        let entry = resolved_style
            .get(property)
            .ok_or(ComputedStyleResolutionError::MissingResolvedProperty { property })?;
        let source = entry.source();
        // The registry materializes font-size before line-height, whose
        // percentages use that element's computed font size.
        let font_size = (property == PropertyId::LineHeight).then(|| builder.computed_font_size());
        let value =
            computed_value_from_resolved_source(property, source, parent_style, basis, font_size)?;
        if source_depends_on_viewport(
            property,
            source,
            parent_style,
            property == PropertyId::LineHeight && builder.depends_on_viewport(PropertyId::FontSize),
        ) {
            builder.mark_viewport(property);
        }
        let value = if property == PropertyId::Display && resolved_style.no_ui_audio {
            ComputedValue::Display(crate::Display::None)
        } else {
            value
        };
        builder
            .record(property, value)
            .map_err(ComputedStyleResolutionError::Build)?;
    }

    let mut style = builder
        .build()
        .map_err(ComputedStyleResolutionError::Build)?;
    style.compute_box_placement(parent_style, resolved_style.is_document_element);
    style.image_ratio = resolved_style.image_dimensions.ratio();
    style.image_hint_axes = [PropertyId::Width, PropertyId::Height].map(|property| {
        resolved_style.get(property).is_some_and(|entry| {
            matches!(entry.source(), ResolvedValueSource::ImageDimensionHint(_))
        })
    });
    Ok(style)
}

fn source_depends_on_viewport(
    property: PropertyId,
    source: &ResolvedValueSource,
    parent_style: Option<&ComputedStyle>,
    font_size_depends_on_viewport: bool,
) -> bool {
    match source {
        ResolvedValueSource::Winner(winner) => {
            winner.value.viewport_length().is_some()
                || (font_size_depends_on_viewport
                    && winner
                        .value
                        .parsed()
                        .is_some_and(|value| value.value().uses_element_font_size()))
        }
        ResolvedValueSource::Inherited
        | ResolvedValueSource::CssWideKeyword(CssWideResolvedSource::Inherited { .. }) => {
            parent_style.is_some_and(|parent| parent.depends_on_viewport(property))
        }
        _ => false,
    }
}

fn computed_value_from_resolved_source(
    property: PropertyId,
    source: &ResolvedValueSource,
    parent_style: Option<&ComputedStyle>,
    basis: crate::values::ViewportBasis,
    font_size: Option<Length>,
) -> Result<ComputedValue, ComputedStyleResolutionError> {
    match source {
        ResolvedValueSource::ImageDimensionHint(px) => {
            Ok(ComputedValue::LengthPercentageOrAuto(Some(
                crate::LengthPercentage::Length(crate::Length::Px(*px as f32)),
            )))
        }
        ResolvedValueSource::Winner(winner) => {
            let specified = winner
                .value
                .parsed()
                .ok_or(ComputedStyleResolutionError::WinnerMissingSpecifiedValue { property })?;
            if specified.property() != property {
                return Err(ComputedStyleResolutionError::WinnerPropertyMismatch {
                    property,
                    value_property: specified.property(),
                });
            }

            let stylesheet = match winner.source {
                CascadeDeclarationSource::Stylesheet(source) => Some(source.source_id()),
                CascadeDeclarationSource::InlineStyle(_) => None,
            };
            let value =
                ComputedValue::from_specified_with_context(specified, basis, font_size, stylesheet)
                    .map_err(ComputedStyleResolutionError::Normalization)?;
            if property == PropertyId::Color && value == ComputedValue::CurrentColor {
                Ok(parent_style.map_or_else(
                    || ComputedValue::from_initial(property),
                    |parent| ComputedValue::Color(parent.color()),
                ))
            } else {
                Ok(value)
            }
        }
        ResolvedValueSource::Inherited => {
            if property.metadata().inheritance != PropertyInheritance::Inherited {
                return Err(
                    ComputedStyleResolutionError::NonInheritedPropertyMarkedInherited { property },
                );
            }

            let parent = parent_style
                .ok_or(ComputedStyleResolutionError::MissingInheritedParent { property })?;
            Ok(parent.get(property).into_value())
        }
        ResolvedValueSource::Initial(initial) => {
            let expected = property.initial_value();
            if *initial != expected {
                return Err(ComputedStyleResolutionError::InitialValueMismatch {
                    property,
                    expected,
                    actual: *initial,
                });
            }

            Ok(ComputedValue::from_initial(property))
        }
        ResolvedValueSource::CssWideKeyword(source) => {
            computed_value_from_resolved_css_wide_source(property, source, parent_style)
        }
    }
}

fn computed_value_from_resolved_css_wide_source(
    property: PropertyId,
    source: &CssWideResolvedSource,
    parent_style: Option<&ComputedStyle>,
) -> Result<ComputedValue, ComputedStyleResolutionError> {
    match source {
        CssWideResolvedSource::Initial { initial, .. } => {
            let expected = property.initial_value();
            if *initial != expected {
                return Err(ComputedStyleResolutionError::InitialValueMismatch {
                    property,
                    expected,
                    actual: *initial,
                });
            }

            Ok(ComputedValue::from_initial(property))
        }
        CssWideResolvedSource::Inherited { .. } => {
            let parent = parent_style
                .ok_or(ComputedStyleResolutionError::MissingInheritedParent { property })?;
            Ok(parent.get(property).into_value())
        }
    }
}
