use super::{
    MediaAxis, MediaBound, MediaComparison, MediaDiagnostic, MediaDiagnosticKind, MediaExpr,
    MediaFeature, MediaLength, MediaNumber, MediaOrientation, MediaParse, MediaQueryList,
    MediaQueryMember, MediaResolution, MediaResolutionUnit, MediaType,
};
use crate::syntax::{
    self, CssBlockKind, CssComponentValue, CssInput, CssNumericKind, CssSpan, CssTokenKind,
    CssTokenText, ParseOptions, SyntaxLimits,
};

#[derive(Clone, Copy)]
enum ParseFailure {
    Malformed,
    InvalidValue,
    Deferred,
    Limit,
}

fn defer_unrepresented_shape<T>(failure: ParseFailure) -> Result<T, ParseFailure> {
    Err(match failure {
        ParseFailure::Malformed => ParseFailure::Deferred,
        other => other,
    })
}

const MAX_MEDIA_DEPTH: usize = 128;
const MAX_MEDIA_NODES: usize = 4096;

struct Parser<'a> {
    input: &'a CssInput,
    limits: &'a SyntaxLimits,
    collect_diagnostics: bool,
    diagnostics: Vec<MediaDiagnostic>,
    emitted: usize,
    nodes: usize,
    incomplete: bool,
}

/// Parse a standalone media query list. The returned input owns every AST span.
pub fn parse_media_query_list(source: &str) -> MediaParse {
    parse_media_query_list_with_options(source, &ParseOptions::stylesheet())
}

pub fn parse_media_query_list_with_options(source: &str, options: &ParseOptions) -> MediaParse {
    let syntax::StructuredMediaPreludeParse {
        input,
        values,
        diagnostics,
        stats,
    } = syntax::parse_media_prelude_structured(source, options);
    let span = input
        .span(0, input.len_bytes())
        .unwrap_or_else(|| input.zero_span());
    let mut list = parse_attached(
        &input,
        &values,
        options,
        stats.hit_limit || stats.had_invariant_violation,
        span,
    );
    list.diagnostics_emitted = list
        .diagnostics_emitted
        .saturating_add(stats.diagnostics_emitted);
    for diagnostic in diagnostics {
        let offset = diagnostic.byte_offset.min(input.len_bytes());
        let at = input
            .span(offset, offset)
            .unwrap_or_else(|| input.zero_span());
        let kind = if stats.hit_limit {
            MediaDiagnosticKind::LimitExceeded
        } else {
            MediaDiagnosticKind::Malformed
        };
        if list.diagnostics.len() < options.limits.max_diagnostics {
            list.diagnostics.push(MediaDiagnostic { kind, span: at });
        }
    }
    MediaParse { input, list }
}

/// Result of evaluating one HTML source-size list, in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceSize {
    pub css_px: Option<f64>,
    pub basis: SourceSizeBasis,
    pub skipped: SourceSizeSkips,
}

/// Bounded, redacted counts for rejected arms before the accepted size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SourceSizeSkips {
    pub malformed: u16,
    pub unsupported: u16,
    pub unknown_condition: u16,
    pub nonmatching_condition: u16,
    pub zero_length: u16,
    pub invalid_length: u16,
}

impl SourceSizeSkips {
    pub fn total(self) -> usize {
        [
            self.malformed,
            self.unsupported,
            self.unknown_condition,
            self.nonmatching_condition,
            self.zero_length,
            self.invalid_length,
        ]
        .into_iter()
        .map(usize::from)
        .sum()
    }
}

enum SourceSizeLengthError {
    Unsupported,
    Zero,
    Invalid,
}

fn count_skip(counter: &mut u16) {
    *counter = counter.saturating_add(1);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceSizeBasis {
    Arm(usize),
    ViewportDefault,
    UnavailableViewport,
    ZeroViewport,
}

pub fn evaluate_source_size(
    source: &str,
    facts: Option<super::MediaEnvironment>,
    remaining: &mut usize,
) -> Result<SourceSize, super::MediaEvaluationError> {
    use super::MediaEvaluationError::{Incomplete, WorkLimit};
    use crate::values::{CssLengthUnit, ViewportBasis};

    let options = ParseOptions::stylesheet();
    let syntax::StructuredMediaPreludeParse {
        input,
        values,
        stats,
        ..
    } = syntax::parse_media_prelude_structured(source, &options);
    if stats.hit_limit || stats.had_invariant_violation {
        return Err(Incomplete);
    }
    let viewport = ViewportBasis::from(facts);
    let mut parser = Parser {
        input: &input,
        limits: &options.limits,
        collect_diagnostics: false,
        diagnostics: Vec::new(),
        emitted: 0,
        nodes: 0,
        incomplete: false,
    };
    let mut winner = None;
    let mut skipped = SourceSizeSkips::default();
    for (index, arm) in values.split(is_comma).enumerate() {
        *remaining = remaining.checked_sub(1).ok_or(WorkLimit)?;
        if let Err(failure) = check_children(arm, 0) {
            if matches!(failure, ParseFailure::Limit) {
                return Err(Incomplete);
            }
            if winner.is_none() {
                count_skip(&mut skipped.malformed);
            }
            continue;
        }
        let components = significant(arm);
        let Some((length, condition)) = components.split_last() else {
            if !source.is_empty() && winner.is_none() {
                count_skip(&mut skipped.malformed);
            }
            continue;
        };
        let condition_failure = if condition.is_empty() {
            None
        } else {
            use super::MediaResult;
            match parser.parse_condition(condition, 0) {
                Ok(expr) => {
                    match super::evaluation::evaluate_expr(&expr, facts, remaining, 0)?.result {
                        MediaResult::True => None,
                        MediaResult::False => Some(&mut skipped.nonmatching_condition),
                        MediaResult::Unknown => Some(&mut skipped.unknown_condition),
                    }
                }
                Err(ParseFailure::Limit) => return Err(Incomplete),
                Err(ParseFailure::Deferred) => Some(&mut skipped.unsupported),
                Err(_) => Some(&mut skipped.malformed),
            }
        };
        if winner.is_some() {
            continue;
        }
        if let Some(counter) = condition_failure {
            count_skip(counter);
            continue;
        }
        match source_size_length(&input, length, viewport) {
            Ok(css_px) => winner = Some((index, css_px)),
            Err(SourceSizeLengthError::Unsupported) => count_skip(&mut skipped.unsupported),
            Err(SourceSizeLengthError::Zero) => count_skip(&mut skipped.zero_length),
            Err(SourceSizeLengthError::Invalid) => count_skip(&mut skipped.invalid_length),
        }
    }
    let (css_px, basis) = if let Some((index, css_px)) = winner {
        (Some(css_px), SourceSizeBasis::Arm(index))
    } else {
        match viewport.axis(CssLengthUnit::Vw) {
            Some(width) if width > 0.0 => {
                (Some(f64::from(width)), SourceSizeBasis::ViewportDefault)
            }
            Some(_) => (None, SourceSizeBasis::ZeroViewport),
            None => (None, SourceSizeBasis::UnavailableViewport),
        }
    };
    Ok(SourceSize {
        css_px,
        basis,
        skipped,
    })
}

fn source_size_length(
    input: &CssInput,
    value: &CssComponentValue,
    viewport: crate::values::ViewportBasis,
) -> Result<f64, SourceSizeLengthError> {
    use crate::values::CssLengthUnit::{Px, Vh, Vmax, Vmin, Vw};
    use SourceSizeLengthError::{Invalid, Unsupported, Zero};
    let CssComponentValue::PreservedToken(token) = value else {
        return Err(Unsupported);
    };
    let dimension = match &token.kind {
        CssTokenKind::Dimension(dimension) => dimension,
        CssTokenKind::Number(number)
            if resolve(input, &number.repr).and_then(|value| value.parse::<f64>().ok())
                == Some(0.0) =>
        {
            return Err(Zero);
        }
        _ => return Err(Unsupported),
    };
    let unit = match resolve(input, &dimension.unit)
        .ok_or(Invalid)?
        .to_ascii_lowercase()
        .as_str()
    {
        "px" => Px,
        "vw" => Vw,
        "vh" => Vh,
        "vmin" => Vmin,
        "vmax" => Vmax,
        _ => return Err(Unsupported),
    };
    let value = resolve(input, &dimension.number.repr)
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or(Invalid)?;
    if value == 0.0 {
        return Err(Zero);
    }
    let pixels = if unit == Px {
        value
    } else {
        value * (f64::from(viewport.axis(unit).ok_or(Unsupported)?) / 100.0)
    };
    if pixels == 0.0 {
        Err(Zero)
    } else if pixels.is_finite() {
        Ok(pixels)
    } else {
        Err(Invalid)
    }
}

pub(crate) fn parse_attached(
    input: &CssInput,
    values: &[CssComponentValue],
    options: &ParseOptions,
    incomplete: bool,
    span: CssSpan,
) -> MediaQueryList {
    let mut parser = Parser {
        input,
        limits: &options.limits,
        collect_diagnostics: options.collect_diagnostics,
        diagnostics: Vec::new(),
        emitted: 0,
        nodes: 0,
        incomplete,
    };
    let mut members = Vec::new();
    if values.is_empty() || trim(values).is_empty() {
        parser.record(MediaDiagnosticKind::EmptyList, span);
    } else {
        let mut start = 0;
        for index in 0..=values.len() {
            let comma = index < values.len() && is_comma(&values[index]);
            if !comma && index != values.len() {
                continue;
            }
            let part = trim(&values[start..index]);
            let member_span = slice_span(input, part).unwrap_or_else(|| {
                if comma {
                    value_span(&values[index])
                } else {
                    span
                }
            });
            let expr = if parser.incomplete {
                parser.record(MediaDiagnosticKind::LimitExceeded, member_span);
                MediaExpr::InvalidNotAll
            } else if part.is_empty() {
                parser.record(MediaDiagnosticKind::Malformed, member_span);
                MediaExpr::InvalidNotAll
            } else {
                match check_children(part, 0)
                    .and_then(|_| parser.parse_query(&significant(part), 0))
                {
                    Ok(expr) => expr,
                    Err(ParseFailure::Malformed | ParseFailure::InvalidValue) => {
                        parser.record(MediaDiagnosticKind::Malformed, member_span);
                        MediaExpr::InvalidNotAll
                    }
                    Err(ParseFailure::Deferred) => {
                        parser.record(MediaDiagnosticKind::Deferred, member_span);
                        MediaExpr::Deferred(member_span)
                    }
                    Err(ParseFailure::Limit) => {
                        parser.incomplete = true;
                        parser.record(MediaDiagnosticKind::LimitExceeded, member_span);
                        MediaExpr::InvalidNotAll
                    }
                }
            };
            if members.len()
                >= options
                    .limits
                    .max_component_values_per_container
                    .min(MAX_MEDIA_NODES)
            {
                parser.incomplete = true;
                parser.record(MediaDiagnosticKind::LimitExceeded, member_span);
                break;
            }
            members.push(MediaQueryMember {
                span: member_span,
                expr,
            });
            start = index + 1;
        }
    }
    MediaQueryList {
        span,
        members,
        diagnostics: parser.diagnostics,
        diagnostics_emitted: parser.emitted,
        incomplete: parser.incomplete,
    }
}

impl Parser<'_> {
    fn record(&mut self, kind: MediaDiagnosticKind, span: CssSpan) {
        self.emitted = self.emitted.saturating_add(1);
        if self.collect_diagnostics && self.diagnostics.len() < self.limits.max_diagnostics {
            self.diagnostics.push(MediaDiagnostic { kind, span });
        }
    }

    fn node(&mut self, depth: usize) -> Result<(), ParseFailure> {
        self.nodes = self.nodes.saturating_add(1);
        if depth >= self.limits.max_component_nesting_depth.min(MAX_MEDIA_DEPTH)
            || self.nodes
                > self
                    .limits
                    .max_component_values_per_container
                    .min(MAX_MEDIA_NODES)
        {
            Err(ParseFailure::Limit)
        } else {
            Ok(())
        }
    }

    fn parse_query(
        &mut self,
        values: &[&CssComponentValue],
        depth: usize,
    ) -> Result<MediaExpr, ParseFailure> {
        self.node(depth)?;
        if values.is_empty() {
            return Err(ParseFailure::Malformed);
        }
        if let Some(first) = ident(self.input, values[0]) {
            let modifier = first == "not" || first == "only";
            let type_index = usize::from(modifier);
            if let Some(media_type) = values.get(type_index).and_then(|v| ident(self.input, v)) {
                if matches!(media_type.as_str(), "not" | "only" | "and" | "or" | "layer") {
                    return Err(ParseFailure::Malformed);
                }
                let mut terms = vec![MediaExpr::Type(match media_type.as_str() {
                    "all" => MediaType::All,
                    "screen" => MediaType::Screen,
                    "print" => MediaType::Print,
                    _ => MediaType::Unrecognized(value_span(values[type_index])),
                })];
                let mut cursor = type_index + 1;
                let mut deferred = false;
                while cursor < values.len() {
                    if !is_ident(self.input, values[cursor], "and") {
                        return Err(ParseFailure::Malformed);
                    }
                    let term = values.get(cursor + 1).ok_or(ParseFailure::Malformed)?;
                    match self.parse_condition_term(term, depth + 1) {
                        Ok(term) => terms.push(term),
                        Err(ParseFailure::Deferred) => deferred = true,
                        Err(failure) => return Err(failure),
                    }
                    cursor += 2;
                }
                if deferred {
                    return Err(ParseFailure::Deferred);
                }
                let expr = if terms.len() == 1 {
                    terms.remove(0)
                } else {
                    MediaExpr::And(terms)
                };
                return Ok(if first == "not" {
                    MediaExpr::Not(Box::new(expr))
                } else if first == "only" {
                    MediaExpr::Only(Box::new(expr))
                } else {
                    expr
                });
            }
            return self.parse_condition(values, depth);
        }
        self.parse_condition_chain(values, depth + 1)
    }

    fn parse_condition(
        &mut self,
        values: &[&CssComponentValue],
        depth: usize,
    ) -> Result<MediaExpr, ParseFailure> {
        if let Some(first) = values.first().and_then(|value| ident(self.input, value)) {
            return match (first.as_str(), values) {
                ("not", [_, term]) => Ok(MediaExpr::Not(Box::new(
                    self.parse_condition_term(term, depth + 1)?,
                ))),
                _ => Err(ParseFailure::Malformed),
            };
        }
        self.parse_condition_chain(values, depth)
    }

    fn parse_condition_chain(
        &mut self,
        values: &[&CssComponentValue],
        depth: usize,
    ) -> Result<MediaExpr, ParseFailure> {
        self.node(depth)?;
        if values.is_empty() {
            return Err(ParseFailure::Malformed);
        }
        let mut terms = Vec::new();
        let mut operator = None;
        let mut deferred = false;
        for (index, value) in values.iter().enumerate() {
            if index % 2 == 0 {
                match self.parse_condition_term(value, depth + 1) {
                    Ok(term) => terms.push(term),
                    Err(ParseFailure::Deferred) => deferred = true,
                    Err(failure) => return Err(failure),
                }
                continue;
            }
            let is_or = if is_ident(self.input, value, "or") {
                true
            } else if is_ident(self.input, value, "and") {
                false
            } else {
                return Err(ParseFailure::Malformed);
            };
            if operator.is_some_and(|previous| previous != is_or) {
                return Err(ParseFailure::Malformed);
            }
            operator = Some(is_or);
        }
        if values.len().is_multiple_of(2) {
            return Err(ParseFailure::Malformed);
        }
        if deferred || operator == Some(true) {
            return Err(ParseFailure::Deferred);
        }
        Ok(if terms.len() == 1 {
            terms.remove(0)
        } else {
            MediaExpr::And(terms)
        })
    }

    fn parse_condition_term(
        &mut self,
        value: &CssComponentValue,
        depth: usize,
    ) -> Result<MediaExpr, ParseFailure> {
        self.node(depth)?;
        if let CssComponentValue::Function(function) = value {
            if !function.closed {
                return Err(ParseFailure::Malformed);
            }
            check_children(&function.value, 0)?;
            return Err(ParseFailure::Deferred);
        }
        let CssComponentValue::SimpleBlock(block) = value else {
            return Err(ParseFailure::Malformed);
        };
        if block.kind != CssBlockKind::Parenthesis || !block.closed {
            return Err(ParseFailure::Malformed);
        }
        check_children(&block.value, 0)?;
        let inner = significant(&block.value);
        if inner.is_empty() {
            // An empty parenthesized general-enclosed condition is valid.
            return Err(ParseFailure::Deferred);
        }
        if is_ident(self.input, inner[0], "not") {
            if inner.len() != 2 {
                return Err(ParseFailure::Deferred);
            }
            let term = self.parse_condition_term(inner[1], depth + 1);
            return Ok(MediaExpr::Not(Box::new(
                term.or_else(defer_unrepresented_shape)?,
            )));
        }
        if matches!(inner[0], CssComponentValue::SimpleBlock(_)) {
            return self
                .parse_condition_chain(&inner, depth + 1)
                .or_else(defer_unrepresented_shape);
        }
        self.parse_feature(&inner, &block.value)
            .or_else(defer_unrepresented_shape)
    }

    fn parse_feature(
        &mut self,
        inner: &[&CssComponentValue],
        values: &[CssComponentValue],
    ) -> Result<MediaExpr, ParseFailure> {
        if let Some(feature) = parse_width_range(self.input, inner, values)? {
            return Ok(MediaExpr::Feature(feature));
        }
        // Balanced unrepresented conditions are general-enclosed, including
        // those whose first token is not a feature name.
        let name = ident(self.input, inner[0]).ok_or(ParseFailure::Deferred)?;
        let name_span = value_span(inner[0]);
        let feature = if matches!(
            name.as_str(),
            "hover" | "pointer" | "update" | "scripting" | "dynamic-range" | "grid"
        ) || name.starts_with("prefers-")
        {
            if !valid_unknown_shape(inner) {
                return Err(ParseFailure::Malformed);
            }
            self.record(MediaDiagnosticKind::UnsupportedFeature, name_span);
            MediaFeature::Unsupported { name: name_span }
        } else {
            match name.as_str() {
                "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height" => {
                    let axis = if name.contains("width") {
                        MediaAxis::Width
                    } else {
                        MediaAxis::Height
                    };
                    let comparison = if name.starts_with("min-") {
                        Some(MediaComparison::Minimum)
                    } else if name.starts_with("max-") {
                        Some(MediaComparison::Maximum)
                    } else if inner.len() == 1 {
                        None
                    } else {
                        Some(MediaComparison::Equal)
                    };
                    let value = if inner.len() == 1 {
                        None
                    } else {
                        if is_colon(inner[1]) && inner.len() != 3 {
                            return Err(ParseFailure::Malformed);
                        }
                        if inner.len() != 3 || !is_colon(inner[1]) {
                            return Err(ParseFailure::Malformed);
                        }
                        Some(parse_length(self.input, inner[2])?)
                    };
                    if comparison.is_some() && value.is_none() {
                        return Err(ParseFailure::Malformed);
                    }
                    MediaFeature::Dimension {
                        axis,
                        comparison,
                        value,
                    }
                }
                "orientation" => {
                    if inner.len() == 1 {
                        return Err(ParseFailure::Deferred);
                    }
                    if inner.len() != 3 || !is_colon(inner[1]) {
                        return Err(ParseFailure::Malformed);
                    }
                    let value = match ident(self.input, inner[2]).as_deref() {
                        Some("portrait") => MediaOrientation::Portrait,
                        Some("landscape") => MediaOrientation::Landscape,
                        _ => return Err(ParseFailure::InvalidValue),
                    };
                    MediaFeature::Orientation(value)
                }
                "aspect-ratio" => {
                    if inner.len() == 1 {
                        return Err(ParseFailure::Deferred);
                    }
                    if inner.len() == 3 && is_colon(inner[1]) {
                        parse_number(self.input, inner[2])?;
                        return Err(ParseFailure::Deferred);
                    }
                    if inner.len() != 5 || !is_colon(inner[1]) || !is_delim(inner[3], '/') {
                        return Err(ParseFailure::Malformed);
                    }
                    let numerator = parse_number(self.input, inner[2])?;
                    let denominator = parse_number(self.input, inner[4])?;
                    if denominator.value() == 0.0 {
                        return Err(ParseFailure::Deferred);
                    }
                    MediaFeature::AspectRatio {
                        numerator,
                        denominator,
                    }
                }
                "resolution" => {
                    let value = if inner.len() == 1 {
                        None
                    } else {
                        if inner.len() != 3 || !is_colon(inner[1]) {
                            return Err(ParseFailure::Malformed);
                        }
                        if is_ident(self.input, inner[2], "infinite") {
                            return Err(ParseFailure::Deferred);
                        }
                        let CssComponentValue::PreservedToken(token) = inner[2] else {
                            return Err(ParseFailure::InvalidValue);
                        };
                        let CssTokenKind::Dimension(dimension) = &token.kind else {
                            return Err(ParseFailure::InvalidValue);
                        };
                        let unit_text = resolve(self.input, &dimension.unit)
                            .ok_or(ParseFailure::InvalidValue)?
                            .to_ascii_lowercase();
                        let unit = match unit_text.as_str() {
                            "dppx" => MediaResolutionUnit::Dppx,
                            "dpi" => MediaResolutionUnit::Dpi,
                            "dpcm" => MediaResolutionUnit::Dpcm,
                            _ => return Err(ParseFailure::InvalidValue),
                        };
                        let number_text = resolve(self.input, &dimension.number.repr)
                            .ok_or(ParseFailure::InvalidValue)?;
                        let number = parse_range_number(&number_text)?;
                        Some(MediaResolution {
                            value: number,
                            unit,
                        })
                    };
                    MediaFeature::Resolution(value)
                }
                "color" => {
                    let value = if inner.len() == 1 {
                        None
                    } else {
                        if inner.len() != 3 || !is_colon(inner[1]) {
                            return Err(ParseFailure::Malformed);
                        }
                        let CssComponentValue::PreservedToken(token) = inner[2] else {
                            return Err(ParseFailure::InvalidValue);
                        };
                        let CssTokenKind::Number(number) = &token.kind else {
                            return Err(ParseFailure::InvalidValue);
                        };
                        if number.kind != CssNumericKind::Integer {
                            return Err(ParseFailure::InvalidValue);
                        }
                        let repr =
                            resolve(self.input, &number.repr).ok_or(ParseFailure::InvalidValue)?;
                        let numeric = repr
                            .parse::<f64>()
                            .map_err(|_| ParseFailure::InvalidValue)?;
                        if !numeric.is_finite() {
                            return Err(ParseFailure::InvalidValue);
                        }
                        if numeric < 0.0 {
                            return Err(ParseFailure::Deferred);
                        }
                        // The token is an integer, but a valid bit depth can exceed
                        // the range of the typed subset. Keep it distinct from bad CSS.
                        match repr.parse::<u32>() {
                            Ok(bits) => Some(bits),
                            Err(_) if numeric == 0.0 => Some(0),
                            Err(_) => return Err(ParseFailure::Deferred),
                        }
                    };
                    MediaFeature::Color(value)
                }
                _ => {
                    if !valid_unknown_shape(inner) {
                        return Err(ParseFailure::Deferred);
                    }
                    self.record(MediaDiagnosticKind::UnknownFeature, name_span);
                    MediaFeature::Unknown { name: name_span }
                }
            }
        };
        Ok(MediaExpr::Feature(feature))
    }
}

fn valid_unknown_shape(inner: &[&CssComponentValue]) -> bool {
    inner.len() == 1 || (inner.len() >= 2 && is_colon(inner[1]))
}

fn parse_width_range(
    input: &CssInput,
    values: &[&CssComponentValue],
    all_values: &[CssComponentValue],
) -> Result<Option<MediaFeature>, ParseFailure> {
    let Some(width_index) = values
        .iter()
        .position(|value| is_ident(input, value, "width"))
    else {
        return Ok(None);
    };
    if width_index != 0 && ident(input, values[0]).is_some() {
        return Ok(None);
    }
    if values.len() < 3 || values.get(1).is_some_and(|value| is_colon(value)) {
        return Ok(None);
    }
    if width_index == 0 {
        let (direction, inclusive) = comparison_operator(&values[1..values.len() - 1], all_values)?;
        let length = parse_length(
            input,
            values.last().copied().ok_or(ParseFailure::Malformed)?,
        )?;
        let comparison = match (direction, inclusive) {
            ('=', false) => MediaComparison::Equal,
            ('<', false) => MediaComparison::Less,
            ('<', true) => MediaComparison::LessEqual,
            ('>', false) => MediaComparison::Greater,
            ('>', true) => MediaComparison::GreaterEqual,
            _ => return Err(ParseFailure::Deferred),
        };
        return Ok(Some(MediaFeature::Dimension {
            axis: MediaAxis::Width,
            comparison: Some(comparison),
            value: Some(length),
        }));
    }
    if width_index == values.len() - 1 {
        let (direction, inclusive) = comparison_operator(&values[1..width_index], all_values)?;
        let length = parse_length(input, values[0])?;
        let comparison = match (direction, inclusive) {
            ('=', false) => MediaComparison::Equal,
            ('<', false) => MediaComparison::Greater,
            ('<', true) => MediaComparison::GreaterEqual,
            ('>', false) => MediaComparison::Less,
            ('>', true) => MediaComparison::LessEqual,
            _ => return Err(ParseFailure::Malformed),
        };
        return Ok(Some(MediaFeature::Dimension {
            axis: MediaAxis::Width,
            comparison: Some(comparison),
            value: Some(length),
        }));
    }
    if width_index <= 1 || width_index >= values.len() - 2 {
        return Err(ParseFailure::Malformed);
    }
    let (left_direction, left_inclusive) =
        comparison_operator(&values[1..width_index], all_values)?;
    let (right_direction, right_inclusive) =
        comparison_operator(&values[width_index + 1..values.len() - 1], all_values)?;
    let left = parse_length(input, values[0]);
    let right = parse_length(input, values[values.len() - 1]);
    let (left, right) = match (left, right) {
        (Ok(left), Ok(right)) => (left, right),
        (Err(ParseFailure::InvalidValue), _) | (_, Err(ParseFailure::InvalidValue)) => {
            return Err(ParseFailure::InvalidValue);
        }
        _ => return Err(ParseFailure::Deferred),
    };
    let (lower, upper) = match (left_direction, right_direction) {
        ('<', '<') => (
            MediaBound {
                length: left,
                inclusive: left_inclusive,
            },
            MediaBound {
                length: right,
                inclusive: right_inclusive,
            },
        ),
        ('>', '>') => (
            MediaBound {
                length: right,
                inclusive: right_inclusive,
            },
            MediaBound {
                length: left,
                inclusive: left_inclusive,
            },
        ),
        _ => return Err(ParseFailure::Malformed),
    };
    Ok(Some(MediaFeature::WidthRange { lower, upper }))
}

fn comparison_operator(
    values: &[&CssComponentValue],
    all_values: &[CssComponentValue],
) -> Result<(char, bool), ParseFailure> {
    if values.is_empty() || values.len() > 2 {
        return Err(ParseFailure::Malformed);
    }
    let first = values[0];
    let direction = if is_delim(first, '<') {
        '<'
    } else if is_delim(first, '>') {
        '>'
    } else if is_delim(first, '=') && values.len() == 1 {
        '='
    } else {
        return Err(ParseFailure::Malformed);
    };
    let inclusive = values.len() == 2;
    if inclusive {
        if !is_delim(values[1], '=') {
            return Err(ParseFailure::Malformed);
        }
        let first_end = value_span(values[0]).end;
        let second_start = value_span(values[1]).start;
        // CSS comments are discarded between tokens. Whitespace tokens are not.
        if all_values.iter().any(|value| {
            matches!(value, CssComponentValue::PreservedToken(token)
                if matches!(token.kind, CssTokenKind::Whitespace)
                    && token.span.start >= first_end
                    && token.span.end <= second_start)
        }) {
            return Err(ParseFailure::Malformed);
        }
    }
    Ok((direction, inclusive))
}

fn parse_number(input: &CssInput, value: &CssComponentValue) -> Result<MediaNumber, ParseFailure> {
    let CssComponentValue::PreservedToken(token) = value else {
        return Err(ParseFailure::InvalidValue);
    };
    let CssTokenKind::Number(number) = &token.kind else {
        return Err(ParseFailure::InvalidValue);
    };
    resolve(input, &number.repr)
        .and_then(|s| MediaNumber::parse(&s))
        .ok_or(ParseFailure::InvalidValue)
}

fn parse_range_number(text: &str) -> Result<MediaNumber, ParseFailure> {
    if let Some(number) = MediaNumber::parse(text) {
        return Ok(number);
    }
    let value: f64 = text.parse().map_err(|_| ParseFailure::InvalidValue)?;
    if value.is_finite() && value < 0.0 {
        Err(ParseFailure::Deferred)
    } else {
        Err(ParseFailure::InvalidValue)
    }
}

fn parse_length(input: &CssInput, value: &CssComponentValue) -> Result<MediaLength, ParseFailure> {
    let CssComponentValue::PreservedToken(token) = value else {
        return Err(ParseFailure::Deferred);
    };
    match &token.kind {
        CssTokenKind::Dimension(dimension) => {
            let unit = resolve(input, &dimension.unit).ok_or(ParseFailure::InvalidValue)?;
            let is_px = unit.eq_ignore_ascii_case("px");
            if !is_px && !is_deferred_length_unit(&unit) {
                return Err(ParseFailure::InvalidValue);
            }
            let number_text =
                resolve(input, &dimension.number.repr).ok_or(ParseFailure::InvalidValue)?;
            let number = parse_range_number(&number_text)?;
            if !is_px {
                return Err(ParseFailure::Deferred);
            }
            Ok(MediaLength { value: number })
        }
        CssTokenKind::Number(_) => {
            let number = parse_number(input, value)?;
            if number.value() != 0.0 {
                return Err(ParseFailure::InvalidValue);
            }
            Ok(MediaLength { value: number })
        }
        _ => Err(ParseFailure::InvalidValue),
    }
}

fn is_deferred_length_unit(unit: &str) -> bool {
    let unit = unit.to_ascii_lowercase();
    matches!(
        unit.as_str(),
        // Absolute and font-relative CSS lengths beyond the typed px subset.
        "cm" | "mm" | "q" | "in" | "pc" | "pt"
            | "em" | "ex" | "cap" | "ch" | "ic" | "rem" | "rex" | "rcap" | "rch"
            | "ric" | "lh" | "rlh"
            // Viewport and container-relative lengths are valid syntax; their
            // environment-dependent resolution belongs to later AQ work.
            | "vw" | "vh" | "vi" | "vb" | "vmin" | "vmax"
            | "svw" | "svh" | "svi" | "svb" | "svmin" | "svmax"
            | "lvw" | "lvh" | "lvi" | "lvb" | "lvmin" | "lvmax"
            | "dvw" | "dvh" | "dvi" | "dvb" | "dvmin" | "dvmax"
            | "cqw" | "cqh" | "cqi" | "cqb" | "cqmin" | "cqmax"
    )
}

fn check_children(values: &[CssComponentValue], depth: usize) -> Result<(), ParseFailure> {
    if depth >= MAX_MEDIA_DEPTH {
        return Err(ParseFailure::Limit);
    }
    for value in values {
        match value {
            CssComponentValue::PreservedToken(token) => {
                if matches!(
                    token.kind,
                    CssTokenKind::BadString
                        | CssTokenKind::BadUrl
                        | CssTokenKind::RightParenthesis
                        | CssTokenKind::RightSquareBracket
                        | CssTokenKind::RightCurlyBracket
                ) {
                    return Err(ParseFailure::Malformed);
                }
            }
            CssComponentValue::SimpleBlock(block) => {
                if !block.closed {
                    return Err(ParseFailure::Malformed);
                }
                check_children(&block.value, depth + 1)?;
            }
            CssComponentValue::Function(function) => {
                if !function.closed {
                    return Err(ParseFailure::Malformed);
                }
                check_children(&function.value, depth + 1)?;
            }
        }
    }
    Ok(())
}

fn trim(mut values: &[CssComponentValue]) -> &[CssComponentValue] {
    while values.first().is_some_and(is_trivia) {
        values = &values[1..];
    }
    while values.last().is_some_and(is_trivia) {
        values = &values[..values.len() - 1];
    }
    values
}

fn significant(values: &[CssComponentValue]) -> Vec<&CssComponentValue> {
    values.iter().filter(|value| !is_trivia(value)).collect()
}

fn is_trivia(value: &CssComponentValue) -> bool {
    matches!(value, CssComponentValue::PreservedToken(token) if matches!(token.kind, CssTokenKind::Whitespace | CssTokenKind::Comment(_)))
}

fn value_span(value: &CssComponentValue) -> CssSpan {
    match value {
        CssComponentValue::PreservedToken(token) => token.span,
        CssComponentValue::SimpleBlock(block) => block.span,
        CssComponentValue::Function(function) => function.span,
    }
}

fn slice_span(input: &CssInput, values: &[CssComponentValue]) -> Option<CssSpan> {
    input.span(
        value_span(values.first()?).start,
        value_span(values.last()?).end,
    )
}

fn resolve(input: &CssInput, text: &CssTokenText) -> Option<String> {
    let raw = text.resolve(input)?;
    syntax::escape::decode(&raw, false)
}

fn ident(input: &CssInput, value: &CssComponentValue) -> Option<String> {
    let CssComponentValue::PreservedToken(token) = value else {
        return None;
    };
    let CssTokenKind::Ident(text) = &token.kind else {
        return None;
    };
    resolve(input, text).map(|name| name.to_ascii_lowercase())
}

fn is_ident(input: &CssInput, value: &CssComponentValue, expected: &str) -> bool {
    ident(input, value).as_deref() == Some(expected)
}

fn is_comma(value: &CssComponentValue) -> bool {
    matches!(value, CssComponentValue::PreservedToken(token) if matches!(token.kind, CssTokenKind::Comma))
}

fn is_colon(value: &CssComponentValue) -> bool {
    matches!(value, CssComponentValue::PreservedToken(token) if matches!(token.kind, CssTokenKind::Colon))
}

fn is_delim(value: &CssComponentValue, expected: char) -> bool {
    matches!(value, CssComponentValue::PreservedToken(token) if matches!(token.kind, CssTokenKind::Delim(c) if c == expected))
}
