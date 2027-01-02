//! Property-aware parsed specified values for supported CSS properties.
//!
//! This module sits between the model-layer `DeclarationValue` syntax tree and
//! computed values. It validates authored values against the supported
//! property registry and produces typed specified values without performing
//! inheritance, initial/default fallback, layout-dependent resolution, or
//! computed-value normalization.

mod advanced_layout;
mod border;
pub use border::{BorderWidthKeyword, SpecifiedBorderWidth};
mod color;
mod core;
mod css_wide;
mod display;
mod error;
mod grid;
mod length;
mod outline;
mod overflow;
mod parse;
mod placement;
mod position;
mod shorthand;
mod text_decoration;
pub use text_decoration::SpecifiedTextDecorationThickness;
mod typography;
mod value;
mod visual;
mod z_index;

pub use advanced_layout::SpecifiedAdvancedLayoutValue;
pub use error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind};
pub use parse::{
    SpecifiedValueLimits, parse_specified_declaration_value,
    parse_specified_declaration_value_with_limits, parse_specified_value,
    parse_specified_value_with_limits,
};
pub use shorthand::{
    ExpandedLonghandDeclaration, ShorthandExpansion, ShorthandExpansionError,
    ShorthandExpansionErrorKind, expand_shorthand_declaration, shorthand_expansion_debug_snapshot,
};
pub use typography::{SpecifiedFontWeight, SpecifiedLineHeight};
pub use value::{
    SpecifiedBorderStyle, SpecifiedBorderStyleKeyword, SpecifiedColor, SpecifiedColorKeyword,
    SpecifiedColorSyntax, SpecifiedDeclarationValue, SpecifiedDisplay, SpecifiedDisplayKeyword,
    SpecifiedHexColor, SpecifiedLength, SpecifiedLengthPercentage, SpecifiedLengthPercentageOrAuto,
    SpecifiedLengthPercentageOrNone, SpecifiedLengthUnit, SpecifiedOutlineStyle,
    SpecifiedOutlineStyleKeyword, SpecifiedOverflow, SpecifiedOverflowKeyword, SpecifiedPercentage,
    SpecifiedPosition, SpecifiedPositionKeyword, SpecifiedPropertyValue, SpecifiedValue,
    SpecifiedZIndex, SpecifiedZIndexValue,
};

#[cfg(test)]
mod tests;
