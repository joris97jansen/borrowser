mod advanced_layout;
pub use advanced_layout::*;

mod typography;

pub use typography::{
    FontFamily, FontFamilyList, FontStyle, FontWeight, GenericFontFamily, LineHeight, OverflowWrap,
    TextAlign, TextTransform, VerticalAlign, WhiteSpace, WordBreak,
};

use crate::syntax::{CssNumericKind, CssSpan};

/// CSS identifier or keyword value after model-layer token extraction.
///
/// This is a reusable CSS-owned primitive. It is not a syntax token and it is
/// not a computed value. Property parsers decide whether the canonical keyword
/// is supported for a specific property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssKeywordValue {
    span: CssSpan,
    canonical: String,
}

impl CssKeywordValue {
    pub fn new(span: CssSpan, canonical: String) -> Self {
        Self { span, canonical }
    }

    pub fn span(&self) -> CssSpan {
        self.span
    }

    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    pub fn to_css_text(&self) -> &str {
        &self.canonical
    }
}

/// CSS-wide keyword recognized before property-specific value parsing.
///
/// These keywords are declaration-level CSS semantics. They are not ordinary
/// property-specific keyword values and must be resolved by cascade/defaulting
/// code after winner selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CssWideKeyword {
    Initial,
    Inherit,
    Unset,
    Revert,
    RevertLayer,
}

impl CssWideKeyword {
    pub fn from_canonical(keyword: &str) -> Option<Self> {
        match keyword {
            "initial" => Some(Self::Initial),
            "inherit" => Some(Self::Inherit),
            "unset" => Some(Self::Unset),
            "revert" => Some(Self::Revert),
            "revert-layer" => Some(Self::RevertLayer),
            _ => None,
        }
    }

    pub fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::Inherit => "inherit",
            Self::Unset => "unset",
            Self::Revert => "revert",
            Self::RevertLayer => "revert-layer",
        }
    }

    pub fn is_supported_for_current_cascade(self) -> bool {
        matches!(self, Self::Initial | Self::Inherit | Self::Unset)
    }
}

/// One recognized CSS-wide keyword with its authored span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CssWideKeywordValue {
    span: CssSpan,
    keyword: CssWideKeyword,
}

impl CssWideKeywordValue {
    pub fn new(span: CssSpan, keyword: CssWideKeyword) -> Self {
        Self { span, keyword }
    }

    pub fn span(self) -> CssSpan {
        self.span
    }

    pub fn keyword(self) -> CssWideKeyword {
        self.keyword
    }

    pub fn to_css_text(self) -> &'static str {
        self.keyword.as_css_keyword()
    }
}

/// Finite CSS number scalar.
///
/// The authored number representation remains separate from this scalar so
/// specified-value debug output can preserve deterministic CSS text while
/// computed-value normalization consumes validated numeric data.
#[derive(Clone, Copy, Debug)]
pub struct CssNumberScalar(f64);

impl CssNumberScalar {
    pub fn new(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self(value))
    }

    pub fn get(self) -> f64 {
        self.0
    }
}

impl PartialEq for CssNumberScalar {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for CssNumberScalar {}

/// CSS numeric token value after model-layer token extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssNumberValue {
    span: CssSpan,
    repr: String,
    numeric_value: CssNumberScalar,
    kind: CssNumericKind,
}

impl CssNumberValue {
    pub fn new(
        span: CssSpan,
        repr: String,
        numeric_value: CssNumberScalar,
        kind: CssNumericKind,
    ) -> Self {
        Self {
            span,
            repr,
            numeric_value,
            kind,
        }
    }

    pub fn span(&self) -> CssSpan {
        self.span
    }

    pub fn repr(&self) -> &str {
        &self.repr
    }

    pub fn numeric_value(&self) -> f64 {
        self.numeric_value.get()
    }

    pub fn kind(&self) -> CssNumericKind {
        self.kind
    }

    pub fn to_css_text(&self) -> &str {
        &self.repr
    }
}

/// CSS integer primitive after property-level integer range validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssIntegerValue {
    number: CssNumberValue,
    value: i32,
}

impl CssIntegerValue {
    pub fn new(number: CssNumberValue, value: i32) -> Self {
        Self { number, value }
    }

    pub fn span(&self) -> CssSpan {
        self.number.span()
    }

    pub fn number(&self) -> &CssNumberValue {
        &self.number
    }

    pub fn value(&self) -> i32 {
        self.value
    }

    pub fn to_css_text(&self) -> &str {
        self.number.to_css_text()
    }
}

/// CSS length unit in the current supported core value subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CssLengthUnit {
    Px,
    UnitlessZero,
    Vw,
    Vh,
    Vmin,
    Vmax,
}

impl CssLengthUnit {
    pub(crate) fn suffix(self) -> &'static str {
        match self {
            Self::Px => "px",
            Self::UnitlessZero => "",
            Self::Vw => "vw",
            Self::Vh => "vh",
            Self::Vmin => "vmin",
            Self::Vmax => "vmax",
        }
    }

    pub(crate) fn is_viewport(self) -> bool {
        !matches!(self, Self::Px | Self::UnitlessZero)
    }
}

/// A validated screen size, or the precise reason a viewport length cannot participate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ViewportBasis {
    #[default]
    Unestablished,
    MissingScreenSize,
    Print {
        query_box: bool,
    },
    Screen {
        width_bits: u32,
        height_bits: u32,
    },
}

impl ViewportBasis {
    pub(crate) fn axis(self, unit: CssLengthUnit) -> Option<f32> {
        let Self::Screen {
            width_bits,
            height_bits,
        } = self
        else {
            return None;
        };
        let (w, h) = (f32::from_bits(width_bits), f32::from_bits(height_bits));
        match unit {
            CssLengthUnit::Vw => Some(w),
            CssLengthUnit::Vh => Some(h),
            CssLengthUnit::Vmin => Some(w.min(h)),
            CssLengthUnit::Vmax => Some(w.max(h)),
            _ => None,
        }
    }

    pub(crate) fn unavailable(self) -> Option<ViewportUnavailable> {
        match self {
            Self::Unestablished => Some(ViewportUnavailable::Unestablished),
            Self::MissingScreenSize => Some(ViewportUnavailable::MissingScreenSize),
            Self::Print { query_box } => Some(ViewportUnavailable::Print { query_box }),
            Self::Screen { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportUnavailable {
    Unestablished,
    MissingScreenSize,
    Print { query_box: bool },
}

impl ViewportUnavailable {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Unestablished => "viewport-unestablished",
            Self::MissingScreenSize => "viewport-screen-size-unavailable",
            Self::Print { query_box: false } => "viewport-print-page-area-unavailable",
            Self::Print { query_box: true } => "viewport-print-query-box-only",
        }
    }
}

/// CSS length primitive after unit and scalar validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssLengthValue {
    number: CssNumberValue,
    unit: CssLengthUnit,
}

impl CssLengthValue {
    pub fn new(number: CssNumberValue, unit: CssLengthUnit) -> Self {
        Self { number, unit }
    }

    pub fn span(&self) -> CssSpan {
        self.number.span()
    }

    pub fn number(&self) -> &str {
        self.number.repr()
    }

    pub fn numeric_value(&self) -> f64 {
        self.number.numeric_value()
    }

    pub fn number_value(&self) -> &CssNumberValue {
        &self.number
    }

    pub fn unit(&self) -> CssLengthUnit {
        self.unit
    }

    pub(crate) fn write_css_text(&self, out: &mut impl std::fmt::Write) -> std::fmt::Result {
        out.write_str(self.number())?;
        out.write_str(self.unit().suffix())
    }

    pub fn to_css_text(&self) -> String {
        format!("{}{}", self.number.repr(), self.unit.suffix())
    }
}

/// CSS percentage primitive represented by its authored percent scalar.
///
/// `50%` stores numeric value `50.0` here. Computed values convert this to the
/// runtime `Percentage` fraction only during computed-value normalization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssPercentageValue {
    number: CssNumberValue,
}

impl CssPercentageValue {
    pub fn new(number: CssNumberValue) -> Self {
        Self { number }
    }

    pub fn span(&self) -> CssSpan {
        self.number.span()
    }

    pub fn number(&self) -> &str {
        self.number.repr()
    }

    pub fn numeric_value(&self) -> f64 {
        self.number.numeric_value()
    }

    pub fn number_value(&self) -> &CssNumberValue {
        &self.number
    }

    pub fn to_css_text(&self) -> String {
        format!("{}%", self.number.repr())
    }
}

/// CSS `<length-percentage>` primitive for currently supported sizing inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CssLengthPercentageValue {
    Length(CssLengthValue),
    Percentage(CssPercentageValue),
}

impl CssLengthPercentageValue {
    pub fn span(&self) -> CssSpan {
        match self {
            Self::Length(length) => length.span(),
            Self::Percentage(percentage) => percentage.span(),
        }
    }

    pub(crate) fn write_css_text(&self, out: &mut impl std::fmt::Write) -> std::fmt::Result {
        match self {
            Self::Length(length) => length.write_css_text(out),
            Self::Percentage(percentage) => {
                out.write_str(percentage.number())?;
                out.write_char('%')
            }
        }
    }

    pub fn to_css_text(&self) -> String {
        match self {
            Self::Length(length) => length.to_css_text(),
            Self::Percentage(percentage) => percentage.to_css_text(),
        }
    }
}

/// Supported color keyword subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CssColorKeyword {
    Black,
    Blue,
    Cyan,
    Gray,
    Green,
    Magenta,
    Maroon,
    Navy,
    Olive,
    Purple,
    Red,
    Silver,
    Teal,
    Transparent,
    White,
    Yellow,
}

impl CssColorKeyword {
    pub fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::Blue => "blue",
            Self::Cyan => "cyan",
            Self::Gray => "gray",
            Self::Green => "green",
            Self::Magenta => "magenta",
            Self::Maroon => "maroon",
            Self::Navy => "navy",
            Self::Olive => "olive",
            Self::Purple => "purple",
            Self::Red => "red",
            Self::Silver => "silver",
            Self::Teal => "teal",
            Self::Transparent => "transparent",
            Self::White => "white",
            Self::Yellow => "yellow",
        }
    }
}

/// Supported hex color primitive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssHexColor {
    digits: String,
    rgba: (u8, u8, u8, u8),
}

impl CssHexColor {
    pub fn new(digits: String, rgba: (u8, u8, u8, u8)) -> Self {
        Self { digits, rgba }
    }

    pub fn digits(&self) -> &str {
        &self.digits
    }

    pub fn rgba(&self) -> (u8, u8, u8, u8) {
        self.rgba
    }
}

/// Supported color syntaxes in Borrowser's current CSS value subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CssColorSyntax {
    Keyword(CssColorKeyword),
    Hex(CssHexColor),
}

/// CSS color primitive after current-subset validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssColorValue {
    span: CssSpan,
    syntax: CssColorSyntax,
}

impl CssColorValue {
    pub fn new(span: CssSpan, syntax: CssColorSyntax) -> Self {
        Self { span, syntax }
    }

    pub fn span(&self) -> CssSpan {
        self.span
    }

    pub fn syntax(&self) -> &CssColorSyntax {
        &self.syntax
    }

    pub(crate) fn write_css_text(&self, out: &mut impl std::fmt::Write) -> std::fmt::Result {
        match self.syntax() {
            CssColorSyntax::Keyword(keyword) => out.write_str(keyword.as_css_keyword()),
            CssColorSyntax::Hex(hex) => {
                out.write_char('#')?;
                out.write_str(hex.digits())
            }
        }
    }

    pub fn to_css_text(&self) -> String {
        match &self.syntax {
            CssColorSyntax::Keyword(keyword) => keyword.as_css_keyword().to_string(),
            CssColorSyntax::Hex(hex) => format!("#{}", hex.digits()),
        }
    }
}

/// CSS URL primitive wrapper.
///
/// This is only an authored value wrapper. It performs no URL resolution, base
/// URL handling, origin handling, fetch integration, image loading, or network
/// behavior.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssUrlValue {
    span: CssSpan,
    value: String,
}

impl CssUrlValue {
    pub fn new(span: CssSpan, value: String) -> Self {
        Self { span, value }
    }

    pub fn span(&self) -> CssSpan {
        self.span
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

/// CSS string primitive wrapper after model-layer token extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssStringValue {
    span: CssSpan,
    value: String,
}

impl CssStringValue {
    pub fn new(span: CssSpan, value: String) -> Self {
        Self { span, value }
    }

    pub fn span(&self) -> CssSpan {
        self.span
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

/// CSS function primitive wrapper for future property grammars.
///
/// AD2 current-property parsers reject functions deterministically before
/// constructing accepted specified values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssFunctionValue {
    span: CssSpan,
    name: String,
}

impl CssFunctionValue {
    pub fn new(span: CssSpan, name: String) -> Self {
        Self { span, name }
    }

    pub fn span(&self) -> CssSpan {
        self.span
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

/// CSS Length value, currently only supports `px`,
/// but keep this extensible for `em`, `rem`, `pt`, etc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Px(f32),
}

/// CSS percentage value represented as a fraction.
///
/// `1.0` is 100%, `0.5` is 50%. Sign/range validity is property-specific and
/// enforced before a percentage reaches computed style.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Percentage(f32);

impl Percentage {
    pub fn from_fraction(value: f32) -> Option<Self> {
        if value.is_finite() {
            Some(Self(if value == 0.0 { 0.0 } else { value }))
        } else {
            None
        }
    }

    pub fn from_percent(value: f32) -> Option<Self> {
        Self::from_fraction(value / 100.0)
    }

    pub fn fraction(self) -> f32 {
        self.0
    }

    pub fn percent(self) -> f32 {
        self.0 * 100.0
    }
}

/// CSS `<length-percentage>` computed value.
///
/// Percentages remain unresolved at computed-value time. Layout resolves them
/// against the appropriate containing-size basis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LengthPercentage {
    Length(Length),
    Percentage(Percentage),
}

/// CSS display value in the supported keyword subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    Block,
    Inline,
    InlineBlock,
    ListItem,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Table,
    InlineTable,
    TableRowGroup,
    TableHeaderGroup,
    TableFooterGroup,
    TableRow,
    TableColumnGroup,
    TableColumn,
    TableCell,
    TableCaption,
    None,
}
impl Display {
    pub fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Inline => "inline",
            Self::InlineBlock => "inline-block",
            Self::ListItem => "list-item",
            Self::Flex => "flex",
            Self::InlineFlex => "inline-flex",
            Self::Grid => "grid",
            Self::InlineGrid => "inline-grid",
            Self::Table => "table",
            Self::InlineTable => "inline-table",
            Self::TableRowGroup => "table-row-group",
            Self::TableHeaderGroup => "table-header-group",
            Self::TableFooterGroup => "table-footer-group",
            Self::TableRow => "table-row",
            Self::TableColumnGroup => "table-column-group",
            Self::TableColumn => "table-column",
            Self::TableCell => "table-cell",
            Self::TableCaption => "table-caption",
            Self::None => "none",
        }
    }

    pub(crate) fn from_keyword(keyword: &str) -> Option<Self> {
        match keyword {
            "block" => Some(Self::Block),
            "inline" => Some(Self::Inline),
            "inline-block" => Some(Self::InlineBlock),
            "list-item" => Some(Self::ListItem),
            "flex" => Some(Self::Flex),
            "inline-flex" => Some(Self::InlineFlex),
            "grid" => Some(Self::Grid),
            "inline-grid" => Some(Self::InlineGrid),
            "table" => Some(Self::Table),
            "inline-table" => Some(Self::InlineTable),
            "table-row-group" => Some(Self::TableRowGroup),
            "table-header-group" => Some(Self::TableHeaderGroup),
            "table-footer-group" => Some(Self::TableFooterGroup),
            "table-row" => Some(Self::TableRow),
            "table-column-group" => Some(Self::TableColumnGroup),
            "table-column" => Some(Self::TableColumn),
            "table-cell" => Some(Self::TableCell),
            "table-caption" => Some(Self::TableCaption),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// CSS physical border style for the current supported subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderStyle {
    None,
    Hidden,
    Dotted,
    Dashed,
    Solid,
    Double,
    Groove,
    Ridge,
    Inset,
    Outset,
}

impl BorderStyle {
    pub fn as_css_keyword(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Hidden => "hidden",
            Self::Dotted => "dotted",
            Self::Dashed => "dashed",
            Self::Solid => "solid",
            Self::Double => "double",
            Self::Groove => "groove",
            Self::Ridge => "ridge",
            Self::Inset => "inset",
            Self::Outset => "outset",
        }
    }

    pub(crate) fn from_css_keyword(keyword: &str) -> Option<Self> {
        Some(match keyword {
            "none" => Self::None,
            "hidden" => Self::Hidden,
            "dotted" => Self::Dotted,
            "dashed" => Self::Dashed,
            "solid" => Self::Solid,
            "double" => Self::Double,
            "groove" => Self::Groove,
            "ridge" => Self::Ridge,
            "inset" => Self::Inset,
            "outset" => Self::Outset,
            _ => return None,
        })
    }

    pub fn has_width(self) -> bool {
        !matches!(self, Self::None | Self::Hidden)
    }
}

/// CSS outline style for the current supported rectangular outline subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineStyle {
    None,
    Solid,
}

/// CSS `text-decoration-line` value for the current supported text decoration subset.
mod text_decoration;
pub use text_decoration::{
    TextDecorationColor, TextDecorationLine, TextDecorationLines, TextDecorationStyle,
    TextDecorationThickness, TextUnderlinePosition,
};

/// CSS `overflow` keyword for the current supported single-axis shorthand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
    Clip,
    Scroll,
    Auto,
}

/// CSS `position` keyword for the current positioning foundation subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

/// CSS `float` value for the supported physical sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    None,
    Left,
    Right,
}

impl Float {
    pub(crate) fn as_css_keyword(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// CSS `clear` value for the supported physical sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear {
    None,
    Left,
    Right,
    Both,
}

impl Clear {
    pub(crate) fn as_css_keyword(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Left => "left",
            Self::Right => "right",
            Self::Both => "both",
        }
    }
}

/// CSS `break-before` and `break-after` values for the supported fragmentation types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakBetween {
    Auto,
    Avoid,
    AvoidPage,
    Page,
    Left,
    Right,
    Recto,
    Verso,
    AvoidColumn,
    Column,
}

impl BreakBetween {
    pub(crate) fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Avoid => "avoid",
            Self::AvoidPage => "avoid-page",
            Self::Page => "page",
            Self::Left => "left",
            Self::Right => "right",
            Self::Recto => "recto",
            Self::Verso => "verso",
            Self::AvoidColumn => "avoid-column",
            Self::Column => "column",
        }
    }
}

/// CSS `break-inside` value. Only avoidance and automatic breaking apply inside a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakInside {
    Auto,
    Avoid,
    AvoidPage,
    AvoidColumn,
}

impl BreakInside {
    pub(crate) fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Avoid => "avoid",
            Self::AvoidPage => "avoid-page",
            Self::AvoidColumn => "avoid-column",
        }
    }
}

/// CSS `z-index` value for the current stacking subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZIndex {
    Auto,
    Integer(i32),
}

pub fn parse_color(value: &str) -> Option<(u8, u8, u8, u8)> {
    let s = value.trim().to_ascii_lowercase();
    // HEX
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
            return Some((r, g, b, 255));
        } else if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some((r, g, b, 255));
        }
    }

    let named = match s.as_str() {
        "black" => (0, 0, 0, 255),
        "blue" => (0, 0, 255, 255),
        "cyan" => (0, 255, 255, 255),
        "gray" | "grey" => (128, 128, 128, 255),
        "green" => (0, 128, 0, 255),
        "magenta" => (255, 0, 255, 255),
        "maroon" => (128, 0, 0, 255),
        "navy" => (0, 0, 128, 255),
        "olive" => (128, 128, 0, 255),
        "purple" => (128, 0, 128, 255),
        "red" => (255, 0, 0, 255),
        "silver" => (192, 192, 192, 255),
        "teal" => (0, 128, 128, 255),
        "white" => (255, 255, 255, 255),
        "yellow" => (255, 255, 0, 255),
        _ => return None,
    };
    Some(named)
}

/// Environment-free legacy helper for positive px font sizes. Declaration
/// parsing and viewport resolution live in specified and computed style.
pub fn parse_length(value: &str) -> Option<Length> {
    let v = value.trim();

    // Only support `<number>px` for now.
    if let Some(px_str) = v.strip_suffix("px") {
        let num = px_str.trim().parse::<f32>().ok()?;
        if num.is_finite() && num > 0.0 {
            return Some(Length::Px(num));
        }
    }
    // Future: em/rem/%/pt/etc
    None
}

/// Parse a `display` value into a Display enum.
/// We keep this strict and only support a small subset for now.
pub fn parse_display(value: &str) -> Option<Display> {
    Display::from_keyword(&value.trim().to_ascii_lowercase())
}

/// A losing declaration only depends on admission. A winner also needs the exact axes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ViewportBinding {
    #[default]
    Independent,
    Eligibility(Option<ViewportUnavailable>),
    Exact(ViewportBasis),
}

impl ViewportBinding {
    pub(crate) fn accepts(self, basis: ViewportBasis) -> bool {
        match self {
            Self::Independent => true,
            Self::Eligibility(reason) => reason == basis.unavailable(),
            Self::Exact(previous) => previous == basis,
        }
    }

    pub(crate) fn basis(self) -> ViewportBasis {
        match self {
            Self::Exact(basis) => basis,
            _ => ViewportBasis::Unestablished,
        }
    }
}

pub mod visual;
