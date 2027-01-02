//! CSS visual values shared by specified-value parsing and computed style.

use std::{fmt, sync::Arc};

use crate::{StylesheetSourceId, specified::SpecifiedColor};

use super::{
    CssLengthPercentageValue, CssLengthValue, CssNumberScalar, Length, LengthPercentage, Percentage,
};

pub type SpecifiedVisualValue =
    VisualValue<CssLengthPercentageValue, CssLengthValue, Option<SpecifiedColor>>;
pub type ComputedVisualValue = VisualValue<LengthPercentage, Length, VisualColor>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VisualValue<L, A, C> {
    BackgroundImage(BackgroundList<CssImage<L, C>>),
    BackgroundRepeat(BackgroundList<[BackgroundRepeat; 2]>),
    BackgroundPosition(BackgroundList<[PositionComponent<L>; 2]>),
    BackgroundSize(BackgroundList<BackgroundSize<L>>),
    BackgroundOrigin(BackgroundList<BackgroundBox>),
    BackgroundClip(BackgroundList<BackgroundBox>),
    BackgroundAttachment(BackgroundList<BackgroundAttachment>),
    CornerRadius([L; 2]),
    BoxShadow(Option<Arc<[Shadow<A, C>]>>),
    TextShadow(Option<Arc<[Shadow<A, C>]>>),
    Opacity(CssNumberScalar),
    Transform(Option<Arc<[TransformFunction<L>]>>),
    TransformOrigin([PositionComponent<L>; 2]),
    Filter(Option<Arc<[FilterFunction<A>]>>),
}

/// One or more authored layers. Independent longhand lists keep their lengths
/// until the background image list determines which layers are used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackgroundList<T> {
    One(T),
    Many(Arc<[T]>),
}

impl<T> BackgroundList<T> {
    pub fn as_slice(&self) -> &[T] {
        match self {
            Self::One(value) => std::slice::from_ref(value),
            Self::Many(values) => values,
        }
    }

    pub(crate) fn from_nonempty(mut values: Vec<T>) -> Self {
        if values.len() == 1 {
            Self::One(values.pop().expect("one background layer"))
        } else {
            debug_assert!(!values.is_empty());
            Self::Many(values.into())
        }
    }

    pub(crate) fn try_map<U, E>(
        &self,
        mut map: impl FnMut(&T) -> Result<U, E>,
    ) -> Result<BackgroundList<U>, E> {
        match self {
            Self::One(value) => Ok(BackgroundList::One(map(value)?)),
            Self::Many(values) => Ok(BackgroundList::Many(
                values.iter().map(map).collect::<Result<_, _>>()?,
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualColor {
    CurrentColor,
    Rgba((u8, u8, u8, u8)),
}

impl VisualColor {
    pub fn resolve(self, element_color: (u8, u8, u8, u8)) -> (u8, u8, u8, u8) {
        match self {
            Self::CurrentColor => element_color,
            Self::Rgba(color) => color,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CssImage<L, C> {
    None,
    Url(VisualUrl),
    LinearGradient(Arc<LinearGradient<L, C>>),
}

/// Decoded CSS URL text. Runtime resolves it against the winning declaration's base.
#[derive(Clone, PartialEq, Eq)]
pub struct VisualUrl {
    pub(crate) text: Arc<str>,
    pub(crate) stylesheet: Option<StylesheetSourceId>,
}

impl VisualUrl {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The stylesheet source, when the URL came from a stylesheet winner.
    /// Inline style uses the document base.
    pub fn stylesheet(&self) -> Option<StylesheetSourceId> {
        self.stylesheet
    }
}

impl fmt::Debug for VisualUrl {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("VisualUrl")
            .field("stylesheet", &self.stylesheet)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinearGradient<L, C> {
    pub repeating: bool,
    pub direction: GradientDirection,
    pub stops: Box<[GradientStop<L, C>]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientDirection {
    Degrees(CssNumberScalar),
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GradientStop<L, C> {
    pub color: C,
    pub position: Option<L>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundRepeat {
    Repeat,
    NoRepeat,
    Space,
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundBox {
    Border,
    Padding,
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundAttachment {
    Scroll,
    Fixed,
    Local,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackgroundSize<L> {
    Explicit([Option<L>; 2]),
    Cover,
    Contain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionComponent<L> {
    Start,
    Center,
    End,
    LengthPercentage(L),
}

/// CSS-pixel lengths after computation. `spread` and `inset` are box-shadow only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shadow<L, C> {
    pub x: L,
    pub y: L,
    pub blur: Option<L>,
    pub spread: Option<L>,
    pub inset: bool,
    pub color: C,
}

/// Ordered 2D functions. Translation percentages remain relative to a box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransformFunction<L> {
    Matrix([CssNumberScalar; 6]),
    Translate([Option<L>; 2]),
    Scale([CssNumberScalar; 2]),
    Rotate(CssNumberScalar),
    Skew([CssNumberScalar; 2]),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterFunction<L> {
    Blur(Option<L>),
    Brightness(CssNumberScalar),
    Contrast(CssNumberScalar),
    Grayscale(CssNumberScalar),
    Opacity(CssNumberScalar),
}

macro_rules! visual_kinds {
    ($($kind:ident => $pattern:pat, $label:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum VisualValueKind { $($kind,)* }

        impl VisualValueKind {
            pub fn as_debug_label(self) -> &'static str {
                match self { $(Self::$kind => $label,)* }
            }
        }

        impl<L, A, C> VisualValue<L, A, C> {
            pub fn kind(&self) -> VisualValueKind {
                match self { $($pattern => VisualValueKind::$kind,)* }
            }
        }
    };
}

visual_kinds! {
    BackgroundImage => Self::BackgroundImage(_), "background-image-list";
    BackgroundRepeat => Self::BackgroundRepeat(_), "background-repeat-list";
    BackgroundPosition => Self::BackgroundPosition(_), "background-position-list";
    BackgroundSize => Self::BackgroundSize(_), "background-size-list";
    BackgroundOrigin => Self::BackgroundOrigin(_), "background-origin-list";
    BackgroundClip => Self::BackgroundClip(_), "background-clip-list";
    BackgroundAttachment => Self::BackgroundAttachment(_), "background-attachment-list";
    CornerRadius => Self::CornerRadius(_), "corner-radius";
    BoxShadow => Self::BoxShadow(_), "box-shadow-list";
    TextShadow => Self::TextShadow(_), "text-shadow-list";
    Opacity => Self::Opacity(_), "opacity";
    Transform => Self::Transform(_), "transform-list";
    TransformOrigin => Self::TransformOrigin(_), "transform-origin";
    Filter => Self::Filter(_), "filter-list";
}

impl VisualValueKind {
    pub(crate) fn initial_text(self) -> &'static str {
        match self {
            Self::BackgroundImage
            | Self::BoxShadow
            | Self::TextShadow
            | Self::Transform
            | Self::Filter => "none",
            Self::BackgroundRepeat => "repeat",
            Self::BackgroundPosition => "0% 0%",
            Self::BackgroundSize => "auto auto",
            Self::BackgroundOrigin => "padding-box",
            Self::BackgroundClip => "border-box",
            Self::BackgroundAttachment => "scroll",
            Self::CornerRadius => "0",
            Self::Opacity => "1",
            Self::TransformOrigin => "50% 50%",
        }
    }

    pub(crate) fn initial_value(self) -> ComputedVisualValue {
        use BackgroundList::One;
        use PositionComponent::LengthPercentage as At;
        match self {
            Self::BackgroundImage => VisualValue::BackgroundImage(One(CssImage::None)),
            Self::BackgroundRepeat => {
                VisualValue::BackgroundRepeat(One([BackgroundRepeat::Repeat; 2]))
            }
            Self::BackgroundPosition => VisualValue::BackgroundPosition(One([At(
                LengthPercentage::Percentage(Percentage(0.0)),
            ); 2])),
            Self::BackgroundSize => {
                VisualValue::BackgroundSize(One(BackgroundSize::Explicit([None, None])))
            }
            Self::BackgroundOrigin => VisualValue::BackgroundOrigin(One(BackgroundBox::Padding)),
            Self::BackgroundClip => VisualValue::BackgroundClip(One(BackgroundBox::Border)),
            Self::BackgroundAttachment => {
                VisualValue::BackgroundAttachment(One(BackgroundAttachment::Scroll))
            }
            Self::CornerRadius => {
                VisualValue::CornerRadius([LengthPercentage::Length(Length::Px(0.0)); 2])
            }
            Self::BoxShadow => VisualValue::BoxShadow(None),
            Self::TextShadow => VisualValue::TextShadow(None),
            Self::Opacity => VisualValue::Opacity(scalar(1.0)),
            Self::Transform => VisualValue::Transform(None),
            Self::TransformOrigin => {
                VisualValue::TransformOrigin([At(LengthPercentage::Percentage(Percentage(0.5))); 2])
            }
            Self::Filter => VisualValue::Filter(None),
        }
    }
}

pub(crate) fn scalar(value: f64) -> CssNumberScalar {
    CssNumberScalar::new(if value == 0.0 { 0.0 } else { value }).expect("finite visual scalar")
}

mod format;
