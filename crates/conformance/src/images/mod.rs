//! AK10 owns fixture policy. Browser owns all image decisions.
mod execute;
pub(crate) mod input;
mod observe;
#[cfg(test)]
pub(crate) mod tests;

use crate::{
    assembly::{
        self, AssemblyFailure,
        execute::Cleanup,
        input::{self as http, AssemblyInput, Purpose, Reply},
    },
    model::{Checks, Expectation, Expected, Fixture, FixtureInput, FixtureKind, HarnessError},
    networking::bounds,
};
use serde::Serialize;
use std::time::Instant;

pub(crate) const FAMILY: &str = "images/static-media";
pub(crate) const CHROMIUM_UNSUPPORTED: &str =
    "Resource-backed images have authored Borrowser expectations only";
type Result<T> = std::result::Result<T, HarnessError>;
fn invalid(detail: &'static str) -> HarnessError {
    assembly::error("images.evidence", detail)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Input {
    pub http: AssemblyInput,
    pub targets: &'static [&'static str],
    pub gate: bool,
}

pub(crate) use observe::Facts as ExpectedImages;

#[derive(Debug, Serialize)]
pub(crate) struct Execution {
    schema: &'static str,
    semantic: ExpectedImages,
    diagnostics: observe::Diagnostics,
    http_routes: Vec<String>,
    cleanup: Cleanup,
    snapshot: String,
}

fn expected(fixture: &Fixture) -> Result<ExpectedImages> {
    let FixtureKind::Runnable {
        checks: Checks::Independent(check),
    } = fixture.kind
    else {
        return Err(invalid("missing image checks"));
    };
    let Expected::Images(data) = check.expected else {
        return Err(invalid("missing images expectation"));
    };
    if !matches!(check.disposition, Expectation::Match)
        || data.source != format!("fixtures/{}/page.expected.json", fixture.id.0)
    {
        return Err(invalid("invalid expectation identity"));
    }
    assembly::check_text(fixture.id.0, data, http::EXPECTATION)?;
    serde_json::from_str(data.content).map_err(|_| invalid("malformed image expectation"))
}

pub(crate) fn validate_fixture(fixture: &Fixture) -> Result<()> {
    let FixtureInput::Images(input) = fixture.input else {
        return Err(invalid("image input required"));
    };
    let id = fixture.id.0;
    let case = input.http;
    if !input::IDS.contains(&id)
        || fixture.upstream.is_some()
        || fixture.requires_javascript
        || case.opposed_completion.is_some()
        || case.declaration.source != fixture.metadata_source
        || fixture.metadata_source != format!("fixtures/{id}/page.fixture.json")
        || case.snapshot.source != format!("fixtures/{id}/page.images.snap")
        || !(2..=http::ROUTES).contains(&case.routes.len())
        || !(1..=8).contains(&input.targets.len())
        || input
            .targets
            .iter()
            .enumerate()
            .any(|(i, t)| !http::fragment(t) || input.targets[..i].contains(t))
        || input.gate != (id == "images/simple-png")
    {
        return Err(invalid("invalid image identity or targets"));
    }
    assembly::check_text(id, case.declaration, input::DECLARATION)?;
    assembly::check_text(id, case.snapshot, input::SNAPSHOT)?;
    // Cross-check the generated immutable byte arrays against their hashed source.
    #[derive(serde::Deserialize)]
    struct Declaration {
        id: String,
        images: input::Images,
    }
    let Declaration {
        id: declared,
        images: spec,
    } = serde_json::from_str(case.declaration.content).map_err(|_| invalid("image metadata"))?;
    if declared != id
        || spec.version != 1
        || spec.entry != case.entry
        || spec.html != "page.html"
        || spec.snapshot != "page.images.snap"
        || spec.gate != input.gate
        || !spec
            .targets
            .iter()
            .map(String::as_str)
            .eq(input.targets.iter().copied())
        || spec.routes.len() != case.routes.len() - 1
    {
        return Err(invalid("image declaration mismatch"));
    }
    for (declared, route) in spec.routes.iter().zip(&case.routes[1..]) {
        let agrees = match (declared, route.reply) {
            (
                input::ImageRoute::Body {
                    path,
                    status,
                    mime,
                    bytes,
                    short,
                },
                Reply::Image {
                    mime: content_type,
                    bytes: payload,
                    short: truncated,
                    ..
                },
            ) => {
                path == route.path
                    && *status == route.reply.status()
                    && mime == content_type
                    && bytes.as_slice() == payload
                    && *short == truncated
            }
            (
                input::ImageRoute::Redirect {
                    path,
                    status,
                    location,
                },
                Reply::Redirect {
                    location: target, ..
                },
            ) => path == route.path && *status == route.reply.status() && location == target,
            _ => false,
        };
        if !agrees {
            return Err(invalid("image route mismatch"));
        }
    }
    let mut total = 0usize;
    let mut redirects = 0;
    let mut short_count = 0;
    for (i, r) in case.routes.iter().enumerate() {
        if !http::wire_path(r.path) || case.routes[..i].iter().any(|s| s.path == r.path) {
            return Err(invalid("invalid route"));
        }
        let len = match r.reply {
            Reply::Html(body)
                if i == 0
                    && r.path == case.entry
                    && body.source == format!("fixtures/{id}/page.html") =>
            {
                assembly::check_bytes(id, body, http::BODY)?;
                body.content.len()
            }
            Reply::Redirect {
                purpose: Purpose::Image,
                location,
                ..
            } if i > 0 && http::location(location) => {
                redirects += 1;
                let source =
                    addressing::BrowserUrl::parse(&format!("http://127.0.0.1:49100{}", r.path))
                        .map_err(|_| invalid("redirect source"))?;
                let target = source
                    .url
                    .resolve(location)
                    .map_err(|_| invalid("redirect target"))?;
                if !case.routes.iter().any(|r| {
                    r.path == target.url.path()
                        && matches!(r.reply, Reply::Image { short: false, .. })
                }) {
                    return Err(invalid("redirect outside image routes"));
                }
                0
            }
            Reply::Image {
                status: 200 | 404,
                mime,
                bytes,
                short,
            } if i > 0
                && matches!(mime, "image/png" | "image/gif" | "image/jpeg")
                && (1..=http::BODY).contains(&bytes.len())
                && (!short || r.reply.status() == 200) =>
            {
                short_count += usize::from(short);
                bytes.len()
            }
            _ => return Err(invalid("unsafe or inconsistent image route")),
        };
        total = total
            .checked_add(len)
            .filter(|n| *n <= http::BODY_TOTAL)
            .ok_or_else(|| invalid("image body budget"))?;
    }
    if redirects != usize::from(id == "images/base-redirect")
        || short_count != usize::from(id == "images/fetch-failure")
        || case.routes.len() - redirects > 3
    {
        return Err(invalid("route count"));
    }
    let snap = case.snapshot.content;
    if !snap.starts_with("images v1\n")
        || !snap.ends_with('\n')
        || !snap
            .lines()
            .filter_map(|line| line.strip_prefix("## "))
            .eq(input::SECTIONS.iter().copied())
    {
        return Err(invalid("incomplete image golden"));
    }
    expected(fixture)?.validate(input)
}

pub(crate) fn run(
    input: Input,
    deadline: Instant,
) -> std::result::Result<Box<Execution>, AssemblyFailure> {
    let (evidence, cleanup, http_routes, snapshot) = execute::run(input, deadline)?;
    let actual = Execution {
        schema: "borrowser.images.v1",
        semantic: evidence.facts,
        diagnostics: evidence.diagnostics,
        http_routes,
        cleanup,
        snapshot,
    };
    bounds::json(&actual, 128 * 1024).map_err(|_| invalid("image execution budget"))?;
    Ok(Box::new(actual))
}

pub(crate) fn evaluate(
    fixture: &Fixture,
    actual: &Execution,
) -> Result<(ExpectedImages, Vec<&'static str>)> {
    let FixtureInput::Images(input) = fixture.input else {
        return Err(invalid("wrong expectation family"));
    };
    actual.semantic.validate(input)?;
    let expected = expected(fixture)?;
    let mut differences = Vec::new();
    if actual.semantic != expected {
        differences.push("semantic");
    }
    if actual.snapshot != input.http.snapshot.content {
        differences.push("debug_snapshot");
    }
    Ok((expected, differences))
}
pub(crate) fn storage(expected: &ExpectedImages, actual: &Execution) -> Result<usize> {
    bounds::json(&(expected, actual), 192 * 1024)
        .map(|v| v.len())
        .map_err(|_| invalid("image evidence budget"))
}
