use std::fmt::Write;

use css::values::FontFamily;

use super::{
    FontFace, FontMatchSource, FontProvider, FontRequest, FontSelection, select_with_trace,
};

/// Renders the face selection decision and attempted candidates in stable order.
/// This internal snapshot format is intended for regression tests.
pub fn font_selection_debug_snapshot(
    request: FontRequest<'_>,
    provider: &dyn FontProvider,
) -> String {
    let mut out = String::from("requested families:");
    for family in request.families {
        match family {
            FontFamily::Named(name) => write!(out, " {name:?}"),
            FontFamily::Generic(generic) => write!(out, " {}", generic.as_css_keyword()),
        }
        .unwrap();
    }
    writeln!(
        out,
        "\nrequested style={} weight={}",
        request.style.as_css_keyword(),
        request.weight.number()
    )
    .unwrap();

    let selection = select_with_trace(request, provider, |source, name, faces| {
        match source {
            FontMatchSource::RequestedFamily(index) => write!(out, "family[{index}]"),
            FontMatchSource::DefaultFamily => write!(out, "default family"),
        }
        .unwrap();
        match name {
            Some(name) => write!(out, " {name:?}"),
            None => write!(out, " (unmapped)"),
        }
        .unwrap();
        writeln!(out, " candidates={}", faces.len()).unwrap();

        let mut candidates: Vec<_> = faces.iter().collect();
        candidates.sort_unstable_by_key(|face| face.id);
        for face in candidates {
            out.push_str("  ");
            write_face(&mut out, face);
        }
    });

    match selection {
        FontSelection::Matched { face, source } => {
            out.push_str("selected ");
            write_face(&mut out, face);
            let family_reason = match source {
                FontMatchSource::RequestedFamily(0) => "first-requested",
                FontMatchSource::RequestedFamily(_) => "earlier-families-unavailable",
                FontMatchSource::DefaultFamily => "default-family",
            };
            writeln!(
                out,
                "fallback family={family_reason} style={} weight={}",
                face.style != request.style,
                face.weight != request.weight
            )
            .unwrap();
        }
        FontSelection::Unavailable => {
            out.push_str("selected none\nfallback family=no-available-face\n");
        }
    }
    out
}

fn write_face(out: &mut String, face: &FontFace) {
    writeln!(
        out,
        "id={} family={:?} style={} weight={}",
        face.id.0,
        face.family,
        face.style.as_css_keyword(),
        face.weight.number()
    )
    .unwrap();
}
