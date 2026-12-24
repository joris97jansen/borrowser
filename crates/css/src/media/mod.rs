//! CSS-owned media queries and evaluation against supplied rendering facts.

mod evaluation;
pub(crate) use evaluation::MediaCompatibility;
pub use evaluation::{
    MediaEnvironment, MediaEvaluation, MediaEvaluationError, MediaReason, MediaResult, MediaTarget,
};

pub(crate) mod parser;
mod serialize;

#[cfg(test)]
mod tests;

use crate::syntax::{CssInput, CssSpan};

pub use parser::{
    SourceSize, SourceSizeBasis, SourceSizeSkips, evaluate_source_size, parse_media_query_list,
    parse_media_query_list_with_options,
};

/// A finite, nonnegative CSS media number. The bits preserve `Eq` for the AST.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaNumber(u64);

impl MediaNumber {
    fn parse(text: &str) -> Option<Self> {
        let value: f64 = text.parse().ok()?;
        (value.is_finite() && value >= 0.0)
            .then(|| Self(if value == 0.0 { 0 } else { value.to_bits() }))
    }

    pub fn value(self) -> f64 {
        f64::from_bits(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaLength {
    pub value: MediaNumber,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaAxis {
    Width,
    Height,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaComparison {
    Equal,
    Minimum,
    Maximum,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaBound {
    pub length: MediaLength,
    pub inclusive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaOrientation {
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaResolutionUnit {
    Dppx,
    Dpi,
    Dpcm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaResolution {
    pub value: MediaNumber,
    pub unit: MediaResolutionUnit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaType {
    All,
    Screen,
    Print,
    Unrecognized(CssSpan),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaFeature {
    Dimension {
        axis: MediaAxis,
        comparison: Option<MediaComparison>,
        value: Option<MediaLength>,
    },
    WidthRange {
        lower: MediaBound,
        upper: MediaBound,
    },
    Orientation(MediaOrientation),
    AspectRatio {
        numerator: MediaNumber,
        denominator: MediaNumber,
    },
    Resolution(Option<MediaResolution>),
    Color(Option<u32>),
    Unsupported {
        name: CssSpan,
    },
    Unknown {
        name: CssSpan,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaExpr {
    Type(MediaType),
    Feature(MediaFeature),
    Not(Box<Self>),
    Only(Box<Self>),
    And(Vec<Self>),
    /// Valid syntax outside the AQ3 subset; evaluation must not activate it.
    Deferred(CssSpan),
    /// A malformed list member recovers as the always-false `not all` query.
    InvalidNotAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaQueryMember {
    pub span: CssSpan,
    pub expr: MediaExpr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaDiagnosticKind {
    EmptyList,
    Malformed,
    UnsupportedFeature,
    UnknownFeature,
    Deferred,
    LimitExceeded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaDiagnostic {
    pub kind: MediaDiagnosticKind,
    pub span: CssSpan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaQueryList {
    pub span: CssSpan,
    pub members: Vec<MediaQueryMember>,
    pub diagnostics: Vec<MediaDiagnostic>,
    pub diagnostics_emitted: usize,
    pub incomplete: bool,
}

impl MediaQueryList {
    pub fn to_debug_snapshot(&self, input: &CssInput) -> String {
        serialize::snapshot(self, input)
    }
}

#[derive(Clone, Debug)]
pub struct MediaParse {
    pub input: CssInput,
    pub list: MediaQueryList,
}

impl MediaParse {
    pub fn to_debug_snapshot(&self) -> String {
        self.list.to_debug_snapshot(&self.input)
    }
}
