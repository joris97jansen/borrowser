use super::{MediaAxis, MediaComparison, MediaExpr, MediaFeature, MediaQueryList, MediaType};
use crate::syntax::CssInput;
use std::fmt::Write;

pub(super) fn snapshot(list: &MediaQueryList, _input: &CssInput) -> String {
    const MAX_SNAPSHOT_BYTES: usize = 64 * 1024;
    let mut out = String::new();
    writeln!(out, "version: 1").expect("string write");
    writeln!(
        out,
        "media-query-list @{}..{} incomplete={}",
        list.span.start, list.span.end, list.incomplete
    )
    .expect("string write");
    for (index, member) in list.members.iter().enumerate() {
        if out.len() >= MAX_SNAPSHOT_BYTES {
            out.push_str("truncated\n");
            return out;
        }
        write!(
            out,
            "member[{index}] @{}..{} ",
            member.span.start, member.span.end
        )
        .expect("string write");
        expr(&mut out, &member.expr);
        out.push('\n');
        if out.len() > MAX_SNAPSHOT_BYTES {
            out.truncate(MAX_SNAPSHOT_BYTES);
            out.push_str("\ntruncated\n");
            return out;
        }
    }
    for (index, diagnostic) in list.diagnostics.iter().enumerate() {
        if out.len() >= MAX_SNAPSHOT_BYTES {
            out.push_str("truncated\n");
            return out;
        }
        writeln!(
            out,
            "diagnostic[{index}] {:?} @{}..{}",
            diagnostic.kind, diagnostic.span.start, diagnostic.span.end
        )
        .expect("string write");
        if out.len() > MAX_SNAPSHOT_BYTES {
            out.truncate(MAX_SNAPSHOT_BYTES);
            out.push_str("\ntruncated\n");
            return out;
        }
    }
    writeln!(out, "diagnostics-emitted: {}", list.diagnostics_emitted).expect("string write");
    out
}

fn expr(out: &mut String, value: &MediaExpr) {
    match value {
        MediaExpr::Type(media_type) => match media_type {
            MediaType::All => out.push_str("all"),
            MediaType::Screen => out.push_str("screen"),
            MediaType::Print => out.push_str("print"),
            MediaType::Unrecognized(span) => {
                write!(out, "unrecognized-type@{}..{}", span.start, span.end)
                    .expect("string write");
            }
        },
        MediaExpr::Feature(feature) => feature_expr(out, feature),
        MediaExpr::Not(inner) => {
            out.push_str("not(");
            expr(out, inner);
            out.push(')');
        }
        MediaExpr::Only(inner) => {
            out.push_str("only(");
            expr(out, inner);
            out.push(')');
        }
        MediaExpr::And(terms) => {
            out.push_str("and(");
            for (index, term) in terms.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                expr(out, term);
            }
            out.push(')');
        }
        MediaExpr::Deferred(span) => {
            write!(out, "deferred@{}..{}", span.start, span.end).expect("string write");
        }
        MediaExpr::InvalidNotAll => out.push_str("invalid(not all)"),
    }
}

fn feature_expr(out: &mut String, feature: &MediaFeature) {
    match feature {
        MediaFeature::Dimension {
            axis,
            comparison,
            value,
        } => {
            out.push_str(match axis {
                MediaAxis::Width => "width",
                MediaAxis::Height => "height",
            });
            if let Some(comparison) = comparison {
                out.push_str(match comparison {
                    MediaComparison::Equal => "=",
                    MediaComparison::Minimum => ">=",
                    MediaComparison::Maximum => "<=",
                    MediaComparison::Less => "<",
                    MediaComparison::LessEqual => "<=",
                    MediaComparison::Greater => ">",
                    MediaComparison::GreaterEqual => ">=",
                });
            }
            if let Some(value) = value {
                write!(out, "{}px", value.value.value()).expect("string write");
            }
        }
        MediaFeature::WidthRange { lower, upper } => {
            write!(
                out,
                "width-range({}{}px..{}px{})",
                if lower.inclusive { "[" } else { "(" },
                lower.length.value.value(),
                upper.length.value.value(),
                if upper.inclusive { "]" } else { ")" }
            )
            .expect("string write");
        }
        MediaFeature::Orientation(value) => {
            write!(out, "orientation={value:?}").expect("string write");
        }
        MediaFeature::AspectRatio {
            numerator,
            denominator,
        } => {
            write!(
                out,
                "aspect-ratio={}/{}",
                numerator.value(),
                denominator.value()
            )
            .expect("string write");
        }
        MediaFeature::Resolution(Some(value)) => {
            write!(
                out,
                "resolution={}{}",
                value.value.value(),
                match value.unit {
                    super::MediaResolutionUnit::Dppx => "dppx",
                    super::MediaResolutionUnit::Dpi => "dpi",
                    super::MediaResolutionUnit::Dpcm => "dpcm",
                }
            )
            .expect("string write");
        }
        MediaFeature::Resolution(None) => out.push_str("resolution"),
        MediaFeature::Color(Some(value)) => {
            write!(out, "color={value}").expect("string write");
        }
        MediaFeature::Color(None) => out.push_str("color"),
        MediaFeature::Unsupported { name } => {
            write!(out, "unsupported-feature@{}..{}", name.start, name.end).expect("string write");
        }
        MediaFeature::Unknown { name } => {
            write!(out, "unknown-feature@{}..{}", name.start, name.end).expect("string write");
        }
    }
}
