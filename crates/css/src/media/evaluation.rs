use super::{
    MediaAxis, MediaComparison, MediaExpr, MediaFeature, MediaOrientation, MediaQueryList,
    MediaResolutionUnit, MediaType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaTarget {
    Screen,
    Print,
}

/// Applicable CSS dimensions and measured capabilities. Absence is distinct from zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaEnvironment {
    pub(crate) target: MediaTarget,
    pub(crate) size: Option<(f32, f32)>,
    pub(crate) resolution_dppx: Option<f32>,
    pub(crate) color_bits: Option<u16>,
}

// Construction excludes NaN and normalizes signed zero.
impl Eq for MediaEnvironment {}

impl MediaEnvironment {
    pub fn new(
        target: MediaTarget,
        size: Option<(f32, f32)>,
        resolution_dppx: Option<f32>,
        color_bits: Option<u16>,
    ) -> Option<Self> {
        if size.is_some_and(|(w, h)| !w.is_finite() || !h.is_finite() || w < 0.0 || h < 0.0)
            || resolution_dppx.is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            return None;
        }
        Some(Self {
            target,
            size: size.map(|(w, h)| (w.abs(), h.abs())),
            resolution_dppx,
            color_bits,
        })
    }
}

impl From<Option<MediaEnvironment>> for crate::values::ViewportBasis {
    fn from(facts: Option<MediaEnvironment>) -> Self {
        match facts {
            None => Self::Unestablished,
            Some(MediaEnvironment {
                target: MediaTarget::Print,
                size,
                ..
            }) => Self::Print {
                query_box: size.is_some(),
            },
            Some(MediaEnvironment {
                size: Some((w, h)), ..
            }) => Self::Screen {
                width_bits: w.to_bits(),
                height_bits: h.to_bits(),
            },
            Some(_) => Self::MissingScreenSize,
        }
    }
}

/// Inactive branches can become active even when the dependency index is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MediaCompatibility {
    #[default]
    Independent,
    ViewportEligibility(Option<crate::values::ViewportUnavailable>),
    Dependent(Option<MediaEnvironment>),
}

impl MediaCompatibility {
    pub(crate) fn accepts(self, facts: Option<MediaEnvironment>) -> bool {
        match self {
            Self::Independent => true,
            Self::ViewportEligibility(reason) => {
                crate::values::ViewportBasis::from(facts).unavailable() == reason
            }
            Self::Dependent(previous) => previous == facts,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaResult {
    True,
    False,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaReason {
    Unestablished,
    MissingSize,
    IndeterminateRatio,
    MissingResolution,
    MissingColor,
    UnrecognizedType,
    UnsupportedFeature,
    UnknownFeature,
    Deferred,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaEvaluation {
    pub result: MediaResult,
    pub reason: Option<MediaReason>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaEvaluationError {
    Incomplete,
    WorkLimit,
}

impl MediaEvaluation {
    fn known(value: bool) -> Self {
        Self {
            result: if value {
                MediaResult::True
            } else {
                MediaResult::False
            },
            reason: None,
        }
    }

    fn unknown(reason: MediaReason) -> Self {
        Self {
            result: MediaResult::Unknown,
            reason: Some(reason),
        }
    }

    pub fn matches(self) -> bool {
        self.result == MediaResult::True
    }
}

impl MediaQueryList {
    pub fn evaluate(
        &self,
        facts: Option<MediaEnvironment>,
    ) -> Result<MediaEvaluation, MediaEvaluationError> {
        let mut budget = 1_048_576;
        self.evaluate_bounded(facts, &mut budget, |_| {})
    }

    /// Evaluate this attribute against a budget shared by the caller's batch.
    pub fn evaluate_with_budget(
        &self,
        facts: Option<MediaEnvironment>,
        remaining: &mut usize,
    ) -> Result<MediaEvaluation, MediaEvaluationError> {
        self.evaluate_bounded(facts, remaining, |_| {})
    }

    pub(crate) fn evaluate_bounded(
        &self,
        facts: Option<MediaEnvironment>,
        remaining: &mut usize,
        mut record: impl FnMut(MediaEvaluation),
    ) -> Result<MediaEvaluation, MediaEvaluationError> {
        if self.incomplete {
            return Err(MediaEvaluationError::Incomplete);
        }
        let mut outcome = MediaEvaluation::known(self.members.is_empty());
        for member in &self.members {
            charge(remaining)?;
            let value = evaluate_expr(&member.expr, facts, remaining, 0)?;
            record(value);
            if value.matches() || outcome.result == MediaResult::False {
                outcome = value;
            }
        }
        Ok(if facts.is_none() {
            MediaEvaluation::unknown(MediaReason::Unestablished)
        } else {
            outcome
        })
    }
}

fn charge(remaining: &mut usize) -> Result<(), MediaEvaluationError> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or(MediaEvaluationError::WorkLimit)?;
    Ok(())
}

pub(super) fn evaluate_expr(
    expr: &MediaExpr,
    facts: Option<MediaEnvironment>,
    remaining: &mut usize,
    depth: usize,
) -> Result<MediaEvaluation, MediaEvaluationError> {
    charge(remaining)?;
    // Also bound manually constructed public expressions.
    if depth > 128 {
        return Err(MediaEvaluationError::WorkLimit);
    }
    let result = match expr {
        MediaExpr::Type(kind) => match (kind, facts) {
            (MediaType::Unrecognized(_), _) => MediaEvaluation {
                result: MediaResult::False,
                reason: Some(MediaReason::UnrecognizedType),
            },
            (_, None) => MediaEvaluation::unknown(MediaReason::Unestablished),
            (_, Some(env)) => MediaEvaluation::known(matches!(
                (kind, env.target),
                (MediaType::All, _)
                    | (MediaType::Screen, MediaTarget::Screen)
                    | (MediaType::Print, MediaTarget::Print)
            )),
        },
        MediaExpr::Feature(feature) => evaluate_feature(feature, facts),
        MediaExpr::Only(inner) => evaluate_expr(inner, facts, remaining, depth + 1)?,
        MediaExpr::Not(inner) => {
            let mut value = evaluate_expr(inner, facts, remaining, depth + 1)?;
            value.result = match value.result {
                MediaResult::True => MediaResult::False,
                MediaResult::False => MediaResult::True,
                MediaResult::Unknown => MediaResult::Unknown,
            };
            value
        }
        MediaExpr::And(terms) => {
            let mut value = MediaEvaluation::known(true);
            for term in terms {
                let item = evaluate_expr(term, facts, remaining, depth + 1)?;
                if item.result == MediaResult::False || value.matches() {
                    value.result = item.result;
                }
                value.reason = value.reason.or(item.reason);
            }
            value
        }
        MediaExpr::Deferred(_) => MediaEvaluation::unknown(MediaReason::Deferred),
        MediaExpr::InvalidNotAll => MediaEvaluation {
            result: MediaResult::False,
            reason: Some(MediaReason::Invalid),
        },
    };
    Ok(if facts.is_none() {
        MediaEvaluation::unknown(MediaReason::Unestablished)
    } else {
        result
    })
}

fn evaluate_feature(feature: &MediaFeature, facts: Option<MediaEnvironment>) -> MediaEvaluation {
    let Some(env) = facts else {
        return MediaEvaluation::unknown(MediaReason::Unestablished);
    };
    let matched = match *feature {
        MediaFeature::Unknown { .. } => {
            return MediaEvaluation::unknown(MediaReason::UnknownFeature);
        }
        MediaFeature::Unsupported { .. } => {
            return MediaEvaluation::unknown(MediaReason::UnsupportedFeature);
        }
        MediaFeature::Color(value) => {
            let Some(bits) = env.color_bits else {
                return MediaEvaluation::unknown(MediaReason::MissingColor);
            };
            value.map_or(bits != 0, |v| v == u32::from(bits))
        }
        MediaFeature::Resolution(value) => {
            let Some(dppx) = env.resolution_dppx.map(f64::from) else {
                return MediaEvaluation::unknown(MediaReason::MissingResolution);
            };
            value.is_none_or(|v| {
                v.value.value()
                    == match v.unit {
                        MediaResolutionUnit::Dppx => dppx,
                        MediaResolutionUnit::Dpi => dppx * 96.0,
                        MediaResolutionUnit::Dpcm => dppx * 96.0 / 2.54,
                    }
            })
        }
        _ => {
            let Some((w, h)) = env.size.map(|(w, h)| (f64::from(w), f64::from(h))) else {
                return MediaEvaluation::unknown(MediaReason::MissingSize);
            };
            match *feature {
                MediaFeature::Dimension {
                    axis,
                    comparison,
                    value,
                } => {
                    let actual = if axis == MediaAxis::Width { w } else { h };
                    match (comparison, value) {
                        (None, None) => actual != 0.0,
                        (Some(op), Some(length)) => {
                            let bound = length.value.value();
                            match op {
                                MediaComparison::Equal => actual == bound,
                                MediaComparison::Minimum | MediaComparison::GreaterEqual => {
                                    actual >= bound
                                }
                                MediaComparison::Maximum | MediaComparison::LessEqual => {
                                    actual <= bound
                                }
                                MediaComparison::Less => actual < bound,
                                MediaComparison::Greater => actual > bound,
                            }
                        }
                        _ => return MediaEvaluation::unknown(MediaReason::Invalid),
                    }
                }
                MediaFeature::WidthRange { lower, upper } => {
                    let lo = lower.length.value.value();
                    let hi = upper.length.value.value();
                    (w > lo || (lower.inclusive && w == lo))
                        && (w < hi || (upper.inclusive && w == hi))
                }
                MediaFeature::Orientation(orientation) => {
                    (h >= w) == (orientation == MediaOrientation::Portrait)
                }
                MediaFeature::AspectRatio {
                    numerator,
                    denominator,
                } => {
                    if w == 0.0 && h == 0.0 {
                        return MediaEvaluation::unknown(MediaReason::IndeterminateRatio);
                    }
                    if w == 0.0 {
                        numerator.value() == 0.0
                    } else {
                        h > 0.0 && w / h == numerator.value() / denominator.value()
                    }
                }
                _ => unreachable!("non-geometric features handled above"),
            }
        }
    };
    MediaEvaluation::known(matched)
}
