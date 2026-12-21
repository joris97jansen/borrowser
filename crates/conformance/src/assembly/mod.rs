pub(crate) mod execute;
pub(crate) mod input;
mod loopback;
mod observe;
#[cfg(test)]
pub(crate) mod tests;

use crate::model::{
    Checks, Expectation, Expected, Fixture, FixtureInput, FixtureKind, HarnessError,
};
use input::{AssemblyInput, Embedded, Reply};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

pub(crate) const FAMILY: &str = "assembly/static-page";
pub(crate) const CHROMIUM_UNSUPPORTED: &str =
    "Resource-backed assembly has authored Borrowser expectations only";
pub(crate) const STORAGE: usize = 4 * 1024 * 1024;
const CASE_STORAGE: usize = 192 * 1024;
const SCENARIO_STORAGE: usize = 64 * 1024;
const EXECUTION: Duration = Duration::from_secs(4);
const CLEANUP: Duration = Duration::from_secs(2);
pub(crate) const INVOCATION: Duration = Duration::from_secs(75);
const MESSAGES: usize = 512;

#[derive(Debug)]
pub(crate) struct AssemblyFailure {
    pub primary: Option<HarnessError>,
    pub cleanup: Vec<HarnessError>,
    pub unresolved: bool,
    retirement: Option<execute::Cleanup>,
    terminals: Option<Box<execute::TerminalEvidence>>,
}
impl AssemblyFailure {
    pub(crate) fn detail(&self) -> String {
        let failures: Vec<_> = self
            .primary
            .iter()
            .chain(&self.cleanup)
            .map(|e| format!("{}: {}", e.code, e.detail))
            .collect();
        format!(
            "{}; retirement={:?}; terminal_evidence={}; unresolved={}",
            failures.join(" | "),
            self.retirement,
            self.terminals
                .as_deref()
                .map_or_else(|| "unavailable".into(), execute::TerminalEvidence::detail),
            self.unresolved
        )
    }
}
impl From<HarnessError> for AssemblyFailure {
    fn from(primary: HarnessError) -> Self {
        Self {
            primary: Some(primary),
            cleanup: vec![],
            unresolved: false,
            retirement: None,
            terminals: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExpectedAssembly {
    schema: String,
    semantic: observe::AssemblyFacts,
    schedules: Vec<Schedule>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Schedule {
    kind: ScheduleKind,
    http_routes: Vec<String>,
    network_terminal_order: Vec<String>,
    css_terminal_order: Vec<String>,
    pending_frame_rejected: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ScheduleKind {
    Single,
    FirstThenSecond,
    SecondThenFirst,
}

#[derive(Debug, Serialize)]
pub(crate) struct AssemblyExecution {
    schema: &'static str,
    panic_strategy: &'static str,
    semantic: observe::AssemblyFacts,
    scenarios: Vec<Scenario>,
}

#[derive(Debug, Serialize)]
struct Scenario {
    schedule: Schedule,
    cleanup: execute::Cleanup,
    snapshot: String,
}

pub(crate) fn error(code: &'static str, detail: impl Into<String>) -> HarnessError {
    HarnessError::new(code, detail)
}

pub(crate) fn check_bytes(
    id: &str,
    data: Embedded<&[u8]>,
    limit: usize,
) -> Result<(), HarnessError> {
    if !input::valid_source(id, data.source)
        || data.content.len() > limit
        || format!("{:x}", Sha256::digest(data.content)) != data.sha256
    {
        return Err(error(
            "assembly.source",
            "embedded source or digest mismatch",
        ));
    }
    Ok(())
}

pub(crate) fn check_text(id: &str, data: Embedded<&str>, limit: usize) -> Result<(), HarnessError> {
    check_bytes(
        id,
        Embedded {
            source: data.source,
            sha256: data.sha256,
            content: data.content.as_bytes(),
        },
        limit,
    )
}

fn invalid(detail: &'static str) -> HarnessError {
    error("assembly.fixture", detail)
}

pub(crate) fn expected(fixture: &Fixture) -> Result<ExpectedAssembly, HarnessError> {
    let FixtureInput::Assembly(input) = fixture.input else {
        return Err(invalid("assembly input required"));
    };
    let FixtureKind::Runnable {
        checks: Checks::Independent(check),
    } = fixture.kind
    else {
        return Err(invalid(
            "runnable independent assembly expectation required",
        ));
    };
    let Expected::Assembly(data) = check.expected else {
        return Err(invalid("assembly expectation required"));
    };
    if !matches!(check.disposition, Expectation::Match) {
        return Err(invalid("assembly expectations require match disposition"));
    }
    check_text(fixture.id.0, data, input::EXPECTATION)?;
    let value: ExpectedAssembly = serde_json::from_str(data.content)
        .map_err(|e| error("assembly.expectation", e.to_string()))?;
    let kinds = schedule_kinds(input);
    let mut routes: Vec<_> = input.routes.iter().map(|r| r.path).collect();
    routes.sort_unstable();
    if value.schema != "borrowser.static-page-assembly.expectation.v1"
        || value.schedules.len() != kinds.len()
        || value.schedules.iter().zip(kinds).any(|(s, kind)| {
            s.kind != *kind
                || s.pending_frame_rejected != (*kind != ScheduleKind::Single)
                || !s
                    .http_routes
                    .iter()
                    .map(String::as_str)
                    .eq(routes.iter().copied())
                || [&s.network_terminal_order, &s.css_terminal_order]
                    .iter()
                    .any(|order| {
                        order.len() > 2
                            || order.iter().enumerate().any(|(i, path)| {
                                !input.routes.iter().any(|r| {
                                    r.path == path && r.reply.purpose() == input::Purpose::Css
                                }) || order[..i].contains(path)
                            })
                    })
        })
    {
        return Err(invalid("inconsistent assembly expected schedules"));
    }
    if let Some((a, b)) = input.opposed_completion {
        for (schedule, order) in value.schedules.iter().zip([[a, b], [b, a]]) {
            if schedule.network_terminal_order != order || schedule.css_terminal_order != order {
                return Err(invalid(
                    "opposed schedule oracle lacks both terminal orders",
                ));
            }
        }
    }
    value.semantic.validate()?;
    Ok(value)
}

pub(crate) fn validate_fixture(fixture: &Fixture) -> Result<(), HarnessError> {
    let FixtureInput::Assembly(input) = fixture.input else {
        return Err(invalid("assembly input required"));
    };
    let id = fixture.id.0;
    if !input::IDS.contains(&id)
        || fixture.upstream.is_some()
        || fixture.requires_javascript
        || fixture.metadata_source != input.declaration.source
        || input.routes.is_empty()
        || input.routes.len() > input::ROUTES
    {
        return Err(invalid("invalid assembly identity or route count"));
    }
    check_text(id, input.declaration, input::DECLARATION)?;
    check_text(id, input.snapshot, input::SNAPSHOT)?;
    let mut total = 0;
    let mut html = 0;
    let mut redirects = 0;
    for (i, route) in input.routes.iter().enumerate() {
        if !input::wire_path(route.path) || input.routes[..i].iter().any(|r| r.path == route.path) {
            return Err(invalid("invalid or duplicate assembly route"));
        }
        if route.reply.purpose() == input::Purpose::Image {
            return Err(invalid("unexpected image route"));
        }
        html += usize::from(matches!(route.reply, Reply::Html(_)));
        if let Reply::Redirect { location, .. } = route.reply {
            redirects += 1;
            if !input::location(location) {
                return Err(invalid("unsafe redirect Location"));
            }
            let source =
                addressing::BrowserUrl::parse(&format!("http://127.0.0.1:49100{}", route.path))
                    .map_err(|_| invalid("invalid declared redirect source"))?;
            let target = source
                .url
                .resolve(location)
                .map_err(|_| invalid("invalid declared redirect target"))?;
            if !input.routes.iter().any(|r| {
                r.path == target.url.path()
                    && r.reply.body().is_some()
                    && r.reply.purpose() == route.reply.purpose()
            }) {
                return Err(invalid(
                    "redirect requires a declared terminal route of the same purpose",
                ));
            }
        }
        if let Some(body) = route.reply.body() {
            check_bytes(id, body, input::BODY)?;
            total += body.content.len();
        }
    }
    if html != 1
        || redirects > 1
        || total > input::BODY_TOTAL
        || !input
            .routes
            .iter()
            .any(|r| r.path == input.entry && r.reply.purpose() == input::Purpose::Html)
        || input::schedules(id) != input.opposed_completion.is_some()
        || input.opposed_completion.is_some_and(|(a, b)| {
            a == b
                || [a, b].iter().any(|path| {
                    !input.routes.iter().any(|r| {
                        r.path == *path
                            && matches!(
                                r.reply,
                                Reply::Css {
                                    status: input::CssStatus::Ok,
                                    ..
                                }
                            )
                    })
                })
        })
    {
        return Err(invalid(
            "invalid assembly entry, budget or opposed completion pair",
        ));
    }
    expected(fixture)?;
    Ok(())
}

fn schedule_kinds(input: AssemblyInput) -> &'static [ScheduleKind] {
    if input.opposed_completion.is_some() {
        &[ScheduleKind::FirstThenSecond, ScheduleKind::SecondThenFirst]
    } else {
        &[ScheduleKind::Single]
    }
}

pub(crate) fn run(
    input: AssemblyInput,
    invocation_deadline: Instant,
) -> Result<Box<AssemblyExecution>, AssemblyFailure> {
    let mut semantic = None;
    let mut scenarios = Vec::new();
    for &kind in schedule_kinds(input) {
        let gate = match (kind, input.opposed_completion) {
            (ScheduleKind::FirstThenSecond, Some((a, b))) => Some((a, b)),
            (ScheduleKind::SecondThenFirst, Some((a, b))) => Some((b, a)),
            _ => None,
        };
        let (facts, scenario) = execute::run(input, kind, gate, invocation_deadline)?;
        if let Some(previous) = &semantic {
            if !consistent(previous, &scenarios[0], &facts, &scenario) {
                return Err(error(
                    "assembly.determinism",
                    "opposed schedules produced different final evidence",
                )
                .into());
            }
        } else {
            semantic = Some(facts);
        }
        scenarios.push(scenario);
    }
    Ok(Box::new(AssemblyExecution {
        schema: "borrowser.static-page-assembly.observation.v1",
        panic_strategy: if cfg!(panic = "abort") {
            "abort"
        } else {
            "unwind"
        },
        semantic: semantic.ok_or_else(|| invalid("no assembly scenarios"))?,
        scenarios,
    }))
}

fn consistent(
    a: &observe::AssemblyFacts,
    first: &Scenario,
    b: &observe::AssemblyFacts,
    second: &Scenario,
) -> bool {
    a == b && first.snapshot == second.snapshot
}

pub(crate) fn evaluate(
    fixture: &Fixture,
    actual: &AssemblyExecution,
) -> Result<(ExpectedAssembly, Vec<&'static str>), HarnessError> {
    let expected = expected(fixture)?;
    let FixtureInput::Assembly(input) = fixture.input else {
        return Err(invalid("assembly input required"));
    };
    let mut differences = expected.semantic.differences(&actual.semantic);
    if !actual
        .scenarios
        .iter()
        .map(|s| &s.schedule)
        .eq(&expected.schedules)
    {
        differences.push("schedules");
    }
    if actual
        .scenarios
        .iter()
        .any(|s| s.snapshot != input.snapshot.content)
    {
        differences.push("debug_snapshot");
    }
    Ok((expected, differences))
}

pub(crate) fn storage(
    expected: &ExpectedAssembly,
    actual: &AssemblyExecution,
) -> Result<usize, HarnessError> {
    let mut buffer = crate::networking::bounds::Buffer::new(CASE_STORAGE);
    serde_json::to_writer(&mut buffer, &(expected, actual))
        .map_err(|_| error("assembly.storage", "case storage limit"))?;
    Ok(buffer.finish().len())
}

pub(crate) fn add_storage(total: &mut usize, bytes: usize) -> Result<(), HarnessError> {
    *total = total
        .checked_add(bytes)
        .filter(|n| *n <= STORAGE)
        .ok_or_else(|| error("assembly.storage", "invocation storage limit"))?;
    Ok(())
}

pub(crate) fn require_retirement(execution: &crate::model::Execution) -> Result<(), HarnessError> {
    if let crate::model::Execution::AssemblyError(failure) = execution
        && failure.unresolved
    {
        return Err(error("assembly.shutdown", failure.detail()));
    }
    Ok(())
}
