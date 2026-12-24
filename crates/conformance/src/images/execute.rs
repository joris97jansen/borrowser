use super::{
    Input, Result, invalid,
    observe::{self, Diagnostics, Facts, Uploads},
};
use crate::assembly::{
    AssemblyFailure,
    execute::{self, Cleanup, Owner, frame_input},
};
use browser::tab::ParsedDocumentPhase;
use std::{
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};

#[derive(serde::Serialize)]
pub(super) struct Evidence {
    pub facts: Facts,
    pub diagnostics: Diagnostics,
}

pub(super) fn run(
    input: Input,
    deadline: Instant,
) -> std::result::Result<(Evidence, Cleanup, Vec<String>, String), AssemblyFailure> {
    let held = input.gate.then(|| input.http.routes[1].path);
    execute::run_images(input.http, held, deadline, |owner, deadline| {
        drive(owner, input, held, deadline)
    })
}

fn drive(
    owner: &mut Owner,
    input: Input,
    mut held: Option<&str>,
    deadline: Instant,
) -> Result<(Evidence, String, bool)> {
    let ctx = egui::Context::default();
    ctx.set_zoom_factor(1.);
    if !owner
        .tab
        .as_mut()
        .is_some_and(|tab| tab.track_image_decoder())
    {
        return Err(invalid("decoder tracking unavailable"));
    }
    owner.navigate(input.http)?;
    let mut uploads = Uploads::default();
    let mut pending = (Vec::new(), String::new());
    let mut terminal = None;
    let mut admit_first_frame = !input.gate;
    loop {
        owner.route(input.http)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(invalid("image settlement deadline"));
        }
        let finished = owner.finished();
        let tab = owner
            .tab
            .as_mut()
            .ok_or_else(|| invalid("missing image tab"))?;
        let parsed = tab.observe_parsed_document();
        if matches!(
            parsed.phase(),
            ParsedDocumentPhase::Failed | ParsedDocumentPhase::InvalidEvidence
        ) {
            return Err(invalid("document publication failed"));
        }
        let witness = held.is_some_and(|path| owner.server.saw(path));
        if parsed.phase() == ParsedDocumentPhase::Parsed && (witness || finished) {
            let frame = tab
                .render_observed_frame(&ctx, frame_input())
                .map_err(|e| crate::assembly::error("images.frame", format!("{e:?}")))?;
            uploads.collect(frame.output())?;
            if witness {
                if finished || !frame.image_work_pending() {
                    return Err(invalid("missing pending image witness"));
                }
                pending = observe::pending(&frame, input)?;
                drop(frame);
                owner.check_frame_commands("pending image frame")?;
                owner.server.release();
                held = None;
                continue;
            }
            if held.is_some() {
                return Err(invalid("gate bypassed"));
            }
            if admit_first_frame {
                drop(frame);
                owner.route_image_frame_commands(input.http, true)?;
                admit_first_frame = false;
                // Re-read the ledger on the next iteration. The pre-frame
                // terminal decision predates any newly issued requests.
                continue;
            }
            if !frame.image_work_pending() {
                if terminal.is_some() {
                    use browser::rendering::RenderPhaseExecutionKind::MaterializedFromRetainedArtifacts as Reused;
                    let assembly = frame.assembly().map_err(|_| invalid("missing replay"))?;
                    let trace = assembly.render_trace();
                    if trace.layout.kind != Reused || trace.paint.kind != Reused {
                        return Err(invalid("retained replay required"));
                    }
                }
                let observed =
                    observe::read(&frame, input, owner.server.address, &uploads, &pending)?;
                if observed
                    != observe::read(&frame, input, owner.server.address, &uploads, &pending)?
                {
                    return Err(invalid("passive image read changed"));
                }
                drop(frame);
                owner.route_image_frame_commands(input.http, false)?;
                if Instant::now() >= deadline {
                    return Err(invalid("accepted image deadline"));
                }
                if let Some(first) = terminal {
                    if first != observed {
                        return Err(invalid("retained replay changed image evidence"));
                    }
                    let (facts, diagnostics) = observed;
                    let snapshot = facts.snapshot(&diagnostics)?;
                    return Ok((Evidence { facts, diagnostics }, snapshot, input.gate));
                }
                terminal = Some(observed);
                continue;
            }
            drop(frame);
            owner.route_image_frame_commands(input.http, false)?;
        }
        match owner
            .events
            .recv_timeout(remaining.min(Duration::from_millis(2)))
        {
            Ok(event) => owner.received(input.http, event)?,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(invalid("image producer disconnected"));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}
