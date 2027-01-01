//! AG fixtures that drive native commands against one live tab.
use std::fmt::Write as _;

use addressing::{BrowserUrl, ResourceKind as Purpose};
use browser::{
    Tab,
    form_controls::{ControlActivation, FormSubmissionHandoff, TextEditCommand},
    tab::FocusDirection,
};
use bus::CoreCommand;
use core_types::ResourceKind;
use serde::Deserialize;

use crate::{
    environment::{CONTENT_TYPE, URL},
    execute::{self, LoadedFixture},
    model::HarnessError,
    projection::dom,
};

pub(crate) const IDS: &[&str] = &["interaction/controls", "interaction/submission"];
pub(crate) const CHROMIUM_UNSUPPORTED: &str =
    "Native command fixtures use Borrowser's internal interaction and rendering observations";
const SNAPSHOT_LIMIT: usize = 64 * 1024;
const MAX_COMMANDS: usize = 12;
const MAX_ROWS: usize = 16;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Input {
    pub html: &'static [u8],
    pub commands: &'static str,
    pub response: Option<&'static [u8]>,
}

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    EditText { target: String, value: String },
    Activate { target: String },
    FocusNext,
    Submit { target: String, url: Option<String> },
}

fn error(detail: impl Into<String>) -> HarnessError {
    HarnessError::new("execution.interaction", detail)
}

impl Input {
    fn commands(self) -> Result<Vec<Command>, HarnessError> {
        let commands: Vec<Command> = serde_json::from_str(self.commands)
            .map_err(|error_details| error(error_details.to_string()))?;
        if commands.is_empty() || commands.len() > MAX_COMMANDS {
            return Err(error("invalid interaction command count"));
        }
        let replacements = commands
            .iter()
            .filter(|command| matches!(command, Command::Submit { url: Some(_), .. }))
            .count();
        if replacements != usize::from(self.response.is_some()) {
            return Err(error(
                "a submitted URL requires exactly one replacement response",
            ));
        }
        Ok(commands)
    }

    pub(crate) fn validate(self, expected: &str) -> Result<(), HarnessError> {
        self.commands()?;
        if expected.len() > SNAPSHOT_LIMIT || !expected.starts_with("native-interaction: 1\n") {
            return Err(error("invalid interaction snapshot"));
        }
        Ok(())
    }
}

fn control_state(tab: &Tab) -> Result<String, HarnessError> {
    let controls = tab.form_control_state_debug_snapshot(MAX_ROWS);
    let focus = tab.focus_debug_snapshot(MAX_ROWS);
    match (controls, focus) {
        (Some(controls), Some(focus)) => Ok(format!("{controls}\n{focus}")),
        _ => Err(error("committed control or focus state unavailable")),
    }
}

impl Command {
    fn target(&self) -> Option<&str> {
        match self {
            Self::EditText { target, .. }
            | Self::Activate { target }
            | Self::Submit { target, .. } => Some(target),
            Self::FocusNext => None,
        }
    }

    fn apply(
        &self,
        page: &mut LoadedFixture,
        node: Option<html::internal::Id>,
        snapshot: &mut String,
    ) -> Result<Option<Box<net::FetchRequest>>, HarnessError> {
        let node = || node.ok_or_else(|| error("command target unavailable"));
        let tab = &mut page.tab;
        match self {
            Self::FocusNext => {
                let changed = tab
                    .move_focus(FocusDirection::Forward)
                    .map_err(|e| error(format!("focus: {e:?}")))?;
                writeln!(snapshot, "command=focus-next changed={changed}").unwrap();
            }
            Self::EditText { value, .. } => {
                let node = node()?;
                let target = tab
                    .text_edit_target(node)
                    .ok_or_else(|| error("text target unavailable"))?;
                let changed = tab
                    .edit_text_control(target, TextEditCommand::Insert(value))
                    .map_err(|e| error(format!("text edit: {e:?}")))?;
                writeln!(
                    snapshot,
                    "command=edit-text node={} changed={changed}",
                    node.0
                )
                .unwrap();
            }
            Self::Activate { .. } => {
                let node = node()?;
                let target = tab
                    .control_activation_target(node)
                    .ok_or_else(|| error("activation target unavailable"))?;
                let result = tab.activate_control(target);
                if result != ControlActivation::StateChanged {
                    return Err(error("expected native control state change"));
                }
                writeln!(snapshot, "command=activate node={} changed=true", node.0).unwrap();
            }
            Self::Submit { url, .. } => return submit(page, node()?, url.as_deref(), snapshot),
        }
        Ok(None)
    }
}

fn submit(
    page: &mut LoadedFixture,
    node: html::internal::Id,
    expected_url: Option<&str>,
    snapshot: &mut String,
) -> Result<Option<Box<net::FetchRequest>>, HarnessError> {
    let target = page
        .tab
        .control_activation_target(node)
        .ok_or_else(|| error("submitter unavailable"))?;
    let ControlActivation::Submit(attempt) = page.tab.activate_control(target) else {
        return Err(error("expected native submit result"));
    };
    writeln!(
        snapshot,
        "command=submit node={}\n{}",
        node.0,
        attempt.debug_snapshot(MAX_ROWS)
    )
    .unwrap();
    let Some(expected_url) = expected_url else {
        return if attempt.handoff == FormSubmissionHandoff::PreparationRejected {
            Ok(None)
        } else {
            Err(error("expected a blocked form submission"))
        };
    };
    let FormSubmissionHandoff::Queued(id) = attempt.handoff else {
        return Err(error("expected a queued form submission"));
    };
    let Ok(CoreCommand::FetchStream {
        tab_id: 1,
        kind: ResourceKind::Html,
        stylesheet_slot_id: None,
        request,
    }) = page.commands.try_recv()
    else {
        return Err(error("queued submission has no document fetch"));
    };
    if request.request_id() != id
        || request.address().kind() != Purpose::FormAction
        || request.method() != net::RequestMethod::Get
        || request.original_url().as_str() != expected_url
        || request.initiator_url().map(BrowserUrl::as_str) != Some(URL)
        || request.requesting_origin()
            != request.initiator_url().map(BrowserUrl::url_origin).as_ref()
    {
        return Err(error("submitted request metadata differs from fixture"));
    }
    writeln!(
        snapshot,
        "fetch: purpose=FormAction method=Get url=matched initiator=matched"
    )
    .unwrap();
    Ok(Some(request))
}

fn record_transition(snapshot: &mut String, before: &str, after: &str) {
    if before == after {
        writeln!(snapshot, "controls and focus unchanged").unwrap();
    } else if before.lines().count() == after.lines().count() {
        for (before, after) in before.lines().zip(after.lines()).filter(|(l, r)| l != r) {
            writeln!(
                snapshot,
                "before: {}\nafter: {}",
                before.trim(),
                after.trim()
            )
            .unwrap();
        }
    } else {
        writeln!(snapshot, "before:\n{before}\nafter:\n{after}").unwrap();
    }
}

pub(crate) fn run(input: Input) -> Result<String, HarnessError> {
    let commands = input.commands()?;
    let mut page = execute::load_fixture(input.html)?;
    let (context, raw) = execute::fixture_frame_inputs();
    let mut snapshot = String::from("native-interaction: 1\n");
    for (index, command) in commands.iter().enumerate() {
        let frame = page
            .tab
            .render_observed_frame(&context, raw.clone())
            .map_err(|e| error(format!("before command frame: {e:?}")))?;
        let target = command
            .target()
            .map(|target| dom::target(frame.document(), target))
            .transpose()?
            .flatten()
            .map(|node| node.id());
        drop(frame);
        let before = control_state(&page.tab)?;
        let active = page.tab.active_document_request_id();
        let domain = page.tab.retained_identity_domain();
        writeln!(snapshot, "step={}", index + 1).unwrap();
        let request = command.apply(&mut page, target, &mut snapshot)?;
        record_transition(&mut snapshot, &before, &control_state(&page.tab)?);
        let plan = page.tab.pending_render_work_plan();
        writeln!(snapshot, "dirty: {:?}", plan.dirty_state.entries()).unwrap();
        writeln!(
            snapshot,
            "work: style={:?} layout={:?} paint={:?}",
            plan.restyle.decision, plan.relayout_execution, plan.repaint_execution
        )
        .unwrap();
        if let Some(request) = request {
            if page.tab.active_document_request_id() != active
                || page.tab.retained_identity_domain() != domain
            {
                return Err(error("pending form load replaced the active document"));
            }
            let response = execute::supplied_response(
                &request,
                ResourceKind::Html,
                Some(request.original_url().as_str().into()),
                CONTENT_TYPE,
            )?;
            let body = input
                .response
                .ok_or_else(|| error("missing replacement fixture"))?;
            execute::publish_document(
                &mut page.tab,
                body,
                response,
                request.request_id(),
                &page.events,
                |_| execute::forward_commands(&page.commands, &page.parser),
            )?;
            writeln!(
                snapshot,
                "replacement: request={active:?}->{:?} domain={domain}->{}",
                page.tab.active_document_request_id(),
                page.tab.retained_identity_domain()
            )
            .unwrap();
            writeln!(
                snapshot,
                "replacement controls:\n{}",
                control_state(&page.tab)?
            )
            .unwrap();
        }
        execute::forward_commands(&page.commands, &page.parser)?;
        let frame = page
            .tab
            .render_observed_frame(&context, raw.clone())
            .map_err(|e| error(format!("after command frame: {e:?}")))?;
        let trace = frame.render_trace();
        writeln!(
            snapshot,
            "frame: style={:?} layout={:?} paint={:?} repaint={:?}",
            trace.style.kind, trace.layout.kind, trace.paint.kind, trace.repaint_execution.scope
        )
        .unwrap();
        if snapshot.len() > SNAPSHOT_LIMIT {
            return Err(error("interaction snapshot budget exhausted"));
        }
    }
    Ok(snapshot)
}
