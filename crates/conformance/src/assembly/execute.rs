use super::{
    AssemblyFailure, CLEANUP, EXECUTION, MESSAGES, SCENARIO_STORAGE, Scenario, Schedule,
    ScheduleKind, error,
    input::{AssemblyInput, Purpose, Reply},
    loopback::Server,
    observe::{self, AssemblyFacts},
};
use addressing::{BrowserUrl, UrlHost};
use browser::tab::{FrameObservationError, ParsedDocumentPhase, Tab};
use bus::{CoreCommand, CoreEvent};
use core_types::{RequestId, ResourceKind, StylesheetSlotId, TabId};
use serde::Serialize;
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, crate::model::HarnessError>;

pub(super) fn join_owned<T>(
    handle: JoinHandle<T>,
    deadline: Instant,
    owner: &'static str,
) -> Result<T> {
    while !handle.is_finished() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(error(
                "assembly.cleanup",
                format!("{owner} completion unverified"),
            ));
        }
        thread::park_timeout(remaining.min(Duration::from_millis(1)));
    }
    handle
        .join()
        .map_err(|_| error("assembly.cleanup", format!("{owner} panicked")))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Identity {
    tab: TabId,
    generation: RequestId,
    slot: Option<StylesheetSlotId>,
}

struct Issued {
    id: Identity,
    kind: ResourceKind,
    path: &'static str,
    original: BrowserUrl,
    url: String,
    started: Option<net::NetworkResponseInfo>,
    delivered: usize,
    terminal: Option<NetworkTerminal>,
    redirects: Vec<String>,
    buffer: bool,
    done_sent: bool,
    abort_sent: bool,
    css_terminal: Option<CssTerminal>,
    css_decoded: bool,
}

#[derive(Clone, Copy, Debug)]
enum NetworkTerminal {
    Done {
        status: Option<u16>,
        body: net::BodyProgress,
    },
    Error {
        kind: net::NetworkErrorKind,
        status: Option<u16>,
        reached_hops: usize,
        body: Option<net::BodyProgress>,
    },
}

#[derive(Clone, Copy, Debug)]
enum CssTerminal {
    Done,
    Failed(bus::css_decode::CssRuntimeFailure),
}

#[derive(Clone, Debug)]
enum ParserTerminal {
    Done(bus::HtmlParseCompletion),
    Failed(&'static str),
}

impl ParserTerminal {
    fn from_result(
        result: &std::result::Result<bus::HtmlParseCompletion, bus::HtmlParseFailure>,
    ) -> Self {
        use bus::HtmlParseFailure::*;
        match result {
            Ok(done) => Self::Done(done.clone()),
            Err(failure) => Self::Failed(match failure {
                Initialization(_) => "initialization",
                Execution(_) => "execution",
                Finalization(_) => "finalization",
                DomHandleExhausted => "dom_handle_exhausted",
                PreSelectionBudgetExceeded => "pre_selection_budget_exceeded",
                DocumentModeUnavailable => "document_mode_unavailable",
                DocumentModeChanged { .. } => "document_mode_changed",
                InputClosed => "input_closed",
            }),
        }
    }

    fn detail(&self) -> String {
        match self {
            Self::Done(done) => format!("done({done:?})"),
            Self::Failed(stage) => format!("failed({stage})"),
        }
    }
}

// Debug uses issued route identities and typed outcomes. Never retain error
// text, arbitrary headers, body bytes or legacy URLs in failure reports.
#[derive(Debug)]
pub(super) struct TerminalEvidence {
    requests: Vec<RequestEvidence>,
    parser_started: bool,
    parser_done_sent: bool,
    parser_terminal: Option<ParserTerminal>,
}

#[derive(Debug)]
struct RequestEvidence {
    identity: Identity,
    kind: ResourceKind,
    path: &'static str,
    started_status: Option<u16>,
    network: Option<NetworkTerminal>,
    css_buffer_sent: bool,
    css_done_sent: bool,
    css_abort_sent: bool,
    css: Option<CssTerminal>,
}

impl TerminalEvidence {
    pub(super) fn detail(&self) -> String {
        let requests: Vec<_> = self.requests.iter().map(|r| {
            let network = match r.network {
                Some(NetworkTerminal::Done { status, body }) => format!("done({status:?}, {body:?})"),
                Some(NetworkTerminal::Error { kind, status, reached_hops, body }) =>
                    format!("failed({kind:?}, {status:?}, hops={reached_hops}, {body:?})"),
                None => "unobserved".into(),
            };
            let css = match r.css {
                Some(CssTerminal::Done) => "done".into(),
                Some(CssTerminal::Failed(failure)) => format!("failed({failure:?})"),
                None => "unobserved".into(),
            };
            format!(
                "{:?} {:?} {} start={:?} network={} css_buffer_sent={} css_done_sent={} css_abort_sent={} css={}",
                r.identity, r.kind, r.path, r.started_status, network,
                r.css_buffer_sent, r.css_done_sent, r.css_abort_sent, css
            )
        }).collect();
        format!(
            "requests=[{}] parser_started={} parser_done_sent={} parser_terminal={}",
            requests.join(" | "),
            self.parser_started,
            self.parser_done_sent,
            self.parser_terminal
                .as_ref()
                .map_or_else(|| "unobserved".into(), ParserTerminal::detail)
        )
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Cleanup {
    cancellations: usize,
    css_aborts: usize,
    #[serde(skip)]
    pub(super) browser_cancel_seen: bool,
    #[serde(skip)]
    browser_css_abort_seen: bool,
    dispatchers_joined: usize,
    event_channel_disconnected: bool,
    listener_refused: bool,
    server_and_connections_retired: bool,
}

struct Owner {
    tab: Option<Tab>,
    server: Server,
    commands: Receiver<CoreCommand>,
    frame_command: Option<CoreCommand>,
    events: Receiver<CoreEvent>,
    network: Option<Sender<CoreCommand>>,
    parser: Option<Sender<CoreCommand>>,
    css: Option<Sender<CoreCommand>>,
    joins: Vec<JoinHandle<()>>,
    issued: Vec<Issued>,
    network_order: Vec<String>,
    css_order: Vec<String>,
    parser_started: bool,
    parser_done_sent: bool,
    parser_terminal: Option<ParserTerminal>,
    commands_seen: usize,
    events_seen: usize,
}

pub(super) fn budget(counter: &mut usize) -> Result<()> {
    if *counter >= MESSAGES {
        return Err(error("assembly.budget", "command or event limit"));
    }
    *counter += 1;
    Ok(())
}

pub(super) fn owned_url(url: &BrowserUrl, address: SocketAddrV4) -> bool {
    url.scheme() == "http"
        && url.host() == Some(UrlHost::Ipv4(Ipv4Addr::LOCALHOST))
        && url.port() == Some(address.port())
        && url.username().is_empty()
        && url.password().is_none()
}

fn transport(detail: &'static str) -> crate::model::HarnessError {
    error("assembly.transport", detail)
}

fn send(sender: &Option<Sender<CoreCommand>>, command: CoreCommand) -> Result<()> {
    sender
        .as_ref()
        .ok_or_else(|| transport("retired command sender"))?
        .send(command)
        .map_err(|_| transport("dispatcher command receiver closed"))
}

fn validate_request(
    input: AssemblyInput,
    address: SocketAddrV4,
    kind: ResourceKind,
    slot: Option<StylesheetSlotId>,
    request: &net::FetchRequest,
) -> Result<&'static str> {
    CoreCommand::validate_fetch_stream(request, kind, slot)
        .map_err(|_| transport("invalid Bus fetch route"))?;
    let purpose = match kind {
        ResourceKind::Html => Purpose::Html,
        ResourceKind::Css => Purpose::Css,
        _ => return Err(transport("unexpected resource purpose")),
    };
    let url = request.current_url();
    if request.method() != net::RequestMethod::Get
        || url != request.original_url()
        || !owned_url(url, address)
        || url.query().is_some()
    {
        return Err(transport("unexpected issued target or method"));
    }
    input
        .routes
        .iter()
        .find(|r| r.path == url.path() && r.reply.purpose() == purpose)
        .map(|r| r.path)
        .ok_or_else(|| transport("undeclared issued route or purpose"))
}

impl Owner {
    fn index(&self, id: Identity) -> Result<usize> {
        self.issued.iter().position(|r| r.id == id).ok_or_else(|| {
            error(
                "assembly.transport",
                format!("unknown request identity: {id:?}"),
            )
        })
    }

    fn generation(&self, tab: TabId, generation: RequestId) -> Result<()> {
        self.index(Identity {
            tab,
            generation,
            slot: None,
        })
        .map(|_| ())
    }

    fn route(&mut self, input: AssemblyInput) -> Result<()> {
        while let Ok(command) = self.commands.try_recv() {
            self.route_command(input, command)?;
        }
        Ok(())
    }

    fn route_command(&mut self, input: AssemblyInput, command: CoreCommand) -> Result<()> {
        budget(&mut self.commands_seen)?;
        match &command {
            CoreCommand::FetchStream {
                tab_id,
                stylesheet_slot_id,
                kind,
                request,
            } => {
                let path = validate_request(
                    input,
                    self.server.address,
                    *kind,
                    *stylesheet_slot_id,
                    request,
                )?;
                let id = Identity {
                    tab: *tab_id,
                    generation: request.request_id(),
                    slot: *stylesheet_slot_id,
                };
                let tab = self.tab.as_ref().ok_or_else(|| transport("missing Tab"))?;
                if id.tab != tab.tab_id
                    || self.issued.len() >= 3
                    || self.issued.iter().any(|r| r.id == id || r.path == path)
                    || (*kind == ResourceKind::Html
                        && (!self.issued.is_empty() || path != input.entry))
                    || (*kind == ResourceKind::Css
                        && Some(id.generation) != tab.active_document_request_id())
                {
                    return Err(transport("incorrect fetch identity or dispatch count"));
                }
                let row = Issued {
                    id,
                    kind: *kind,
                    path,
                    original: request.original_url().clone(),
                    url: request
                        .legacy_issued_url(*kind)
                        .map_err(|_| transport("issued URL unavailable"))?,
                    started: None,
                    delivered: 0,
                    terminal: None,
                    redirects: vec![],
                    buffer: false,
                    done_sent: false,
                    abort_sent: false,
                    css_terminal: None,
                    css_decoded: false,
                };
                send(&self.network, command)?;
                self.issued.push(row);
            }
            CoreCommand::ParseHtmlStart { tab_id, request_id }
            | CoreCommand::ParseHtmlChunk {
                tab_id, request_id, ..
            }
            | CoreCommand::ParseHtmlDone { tab_id, request_id } => {
                self.generation(*tab_id, *request_id)?;
                let start = matches!(command, CoreCommand::ParseHtmlStart { .. });
                let done = matches!(command, CoreCommand::ParseHtmlDone { .. });
                if start == self.parser_started
                    || self.parser_done_sent
                    || self.parser_terminal.is_some()
                {
                    return Err(transport("unexpected parser command sequence"));
                }
                send(&self.parser, command)?;
                self.parser_started = true;
                self.parser_done_sent = done;
            }
            CoreCommand::CssChunk {
                tab_id,
                request_id,
                stylesheet_slot_id,
                url,
                bytes,
                ..
            } => {
                let i = self.index(Identity {
                    tab: *tab_id,
                    generation: *request_id,
                    slot: Some(*stylesheet_slot_id),
                })?;
                let row = &mut self.issued[i];
                if !matches!(row.terminal, Some(NetworkTerminal::Done { .. }))
                    || row.buffer
                    || row.css_terminal.is_some()
                    || row.url != *url
                    || bytes.len() > super::input::BODY
                {
                    return Err(transport("invalid CSS runtime buffer"));
                }
                send(&self.css, command)?;
                row.buffer = true;
            }
            CoreCommand::CssDone {
                tab_id,
                request_id,
                stylesheet_slot_id,
                url,
            } => {
                let i = self.index(Identity {
                    tab: *tab_id,
                    generation: *request_id,
                    slot: Some(*stylesheet_slot_id),
                })?;
                let row = &mut self.issued[i];
                if row.url != *url || !row.buffer || row.done_sent || row.abort_sent {
                    return Err(transport("unmatched CSS done command"));
                }
                send(&self.css, command)?;
                row.done_sent = true;
            }
            CoreCommand::CssAbort { .. } | CoreCommand::CancelRequest { .. } => {
                self.route_retirement(command, &mut 0, &mut 0)?;
            }
        }
        Ok(())
    }

    fn cancel(&self, id: Identity, count: &mut usize) -> Result<()> {
        let command = || CoreCommand::CancelRequest {
            tab_id: id.tab,
            request_id: id.generation,
        };
        let network = send(&self.network, command()).map(|()| *count += 1);
        let parser = send(&self.parser, command()).map(|()| *count += 1);
        network.and(parser)
    }

    fn abort(&mut self, i: usize, count: &mut usize) -> Result<()> {
        let row = &mut self.issued[i];
        if row.buffer && row.css_terminal.is_none() && !row.abort_sent {
            send(
                &self.css,
                CoreCommand::CssAbort {
                    tab_id: row.id.tab,
                    request_id: row.id.generation,
                    stylesheet_slot_id: row.id.slot.ok_or_else(|| transport("missing CSS slot"))?,
                    url: row.url.clone(),
                },
            )?;
            row.abort_sent = true;
            *count += 1;
        }
        Ok(())
    }

    fn route_retirement(
        &mut self,
        command: CoreCommand,
        cancellations: &mut usize,
        css_aborts: &mut usize,
    ) -> Result<()> {
        match command {
            CoreCommand::CancelRequest { tab_id, request_id } => {
                let id = Identity {
                    tab: tab_id,
                    generation: request_id,
                    slot: None,
                };
                self.index(id)?;
                self.cancel(id, cancellations)
            }
            CoreCommand::CssAbort {
                tab_id,
                request_id,
                stylesheet_slot_id,
                url,
            } => {
                let i = self.index(Identity {
                    tab: tab_id,
                    generation: request_id,
                    slot: Some(stylesheet_slot_id),
                })?;
                if self.issued[i].url != url {
                    return Err(transport("incorrect CSS abort provenance"));
                }
                self.abort(i, css_aborts)
            }
            command => Err(error(
                "assembly.transport",
                format!("unexpected command while retiring: {command:?}"),
            )),
        }
    }

    fn check_frame_commands(&mut self, stage: &'static str) -> Result<()> {
        // Preserve the message for identity-aware retirement. The Tab is the
        // only command producer. The caller handles the command before close.
        match self.commands.try_recv() {
            Ok(command) => {
                let failure = error(
                    "assembly.transport",
                    format!("{stage} emitted command: {command:?}"),
                );
                self.frame_command = Some(command);
                Err(failure)
            }
            Err(TryRecvError::Empty) => Ok(()),
            Err(TryRecvError::Disconnected) => {
                Err(transport("Tab command channel disconnected at frame"))
            }
        }
    }

    fn response_routes(
        &self,
        input: AssemblyInput,
        row: &Issued,
        response: &net::NetworkResponseInfo,
    ) -> Result<Vec<String>> {
        let purpose = if row.kind == ResourceKind::Html {
            Purpose::Html
        } else {
            Purpose::Css
        };
        let final_url = &response
            .response_url()
            .and_then(|u| u.as_ref().ok())
            .ok_or_else(|| transport("missing admitted response URL"))?
            .url;
        let resource = match purpose {
            Purpose::Html => addressing::ResourceKind::Document,
            Purpose::Css => addressing::ResourceKind::Stylesheet,
        };
        if response.resource_kind() != resource
            || response.original_url() != &row.original
            || response.redirect_chain().len() > 1
        {
            return Err(transport("response provenance mismatch"));
        }
        let mut current = &row.original;
        let mut paths = Vec::new();
        for hop in response.redirect_chain() {
            if hop.request_url() != current
                || hop.response_url() != current
                || !owned_url(hop.target_url(), self.server.address)
                || hop.target_url().query().is_some()
                || !input.routes.iter().any(|r| {
                    r.path == current.path()
                        && r.reply.purpose() == purpose
                        && matches!(r.reply, Reply::Redirect { .. })
                        && r.reply.status() == hop.status().code()
                })
            {
                return Err(transport("redirect lineage or purpose mismatch"));
            }
            paths.push(current.path().to_owned());
            current = hop.target_url();
        }
        if current != final_url
            || !owned_url(final_url, self.server.address)
            || !input.routes.iter().any(|r| {
                r.path == final_url.path()
                    && r.reply.purpose() == purpose
                    && r.reply.body().is_some()
                    && response.status_code() == Some(r.reply.status())
            })
        {
            return Err(transport("final response route mismatch"));
        }
        paths.push(final_url.path().to_owned());
        Ok(paths)
    }

    fn observe_event(&mut self, input: AssemblyInput, event: &CoreEvent) -> Result<()> {
        budget(&mut self.events_seen)?;
        match event {
            CoreEvent::NetworkStart {
                tab_id,
                request_id,
                stylesheet_slot_id,
                kind,
                response,
            }
            | CoreEvent::NetworkDone {
                tab_id,
                request_id,
                stylesheet_slot_id,
                kind,
                response,
                ..
            } => {
                let i = self.index(Identity {
                    tab: *tab_id,
                    generation: *request_id,
                    slot: *stylesheet_slot_id,
                })?;
                let row = &self.issued[i];
                if row.kind != *kind || row.terminal.is_some() {
                    return Err(error(
                        "assembly.transport",
                        format!(
                            "wrong or duplicate network terminal: {:?} {:?} {}",
                            row.id, row.kind, row.path
                        ),
                    ));
                }
                let paths = self.response_routes(input, row, response)?;
                if let CoreEvent::NetworkDone { body, .. } = event {
                    if row.started.as_ref() != Some(response)
                        || !body.matches_route(*kind)
                        || body.delivered_bytes() != row.delivered
                    {
                        return Err(transport(
                            "network terminal missing matching start or bounded body",
                        ));
                    }
                    if *kind == ResourceKind::Css {
                        self.network_order.push(row.path.to_owned());
                    }
                    self.issued[i].terminal = Some(NetworkTerminal::Done {
                        status: response.status_code(),
                        body: *body,
                    });
                    self.issued[i].redirects = paths;
                } else {
                    if row.started.is_some() {
                        return Err(error(
                            "assembly.transport",
                            format!(
                                "duplicate network start: {:?} {:?} {}",
                                row.id, row.kind, row.path
                            ),
                        ));
                    }
                    self.issued[i].started = Some(response.clone());
                }
            }
            CoreEvent::NetworkChunk {
                tab_id,
                request_id,
                stylesheet_slot_id,
                kind,
                url,
                bytes,
            } => {
                let i = self.index(Identity {
                    tab: *tab_id,
                    generation: *request_id,
                    slot: *stylesheet_slot_id,
                })?;
                let row = &mut self.issued[i];
                if row.kind != *kind
                    || row.url != *url
                    || row.started.is_none()
                    || row.terminal.is_some()
                    || bytes.len() > super::input::BODY - row.delivered
                {
                    return Err(transport("unexpected network body event"));
                }
                row.delivered += bytes.len();
            }
            CoreEvent::DomPatchUpdate {
                tab_id, request_id, ..
            } => {
                self.generation(*tab_id, *request_id)?;
            }
            CoreEvent::HtmlParseFinished {
                tab_id,
                request_id,
                result,
                ..
            } => {
                self.generation(*tab_id, *request_id)?;
                if !self.parser_started
                    || self.parser_terminal.is_some()
                    || (result.is_ok()
                        && (!self.parser_done_sent
                            || !matches!(
                                self.issued[0].terminal,
                                Some(NetworkTerminal::Done { .. })
                            )))
                {
                    return Err(error(
                        "assembly.transport",
                        format!("invalid parser terminal: tab={tab_id}, generation={request_id}"),
                    ));
                }
                self.parser_terminal = Some(ParserTerminal::from_result(result));
            }
            CoreEvent::CssDecodedBlock {
                tab_id,
                request_id,
                stylesheet_slot_id,
                url,
                ..
            }
            | CoreEvent::CssSheetDone {
                tab_id,
                request_id,
                stylesheet_slot_id,
                url,
            } => {
                let i = self.index(Identity {
                    tab: *tab_id,
                    generation: *request_id,
                    slot: Some(*stylesheet_slot_id),
                })?;
                let row = &mut self.issued[i];
                if !row.buffer || !row.done_sent || row.url != *url || row.css_terminal.is_some() {
                    return Err(error(
                        "assembly.transport",
                        format!(
                            "unmatched CSS runtime event: {:?} {:?} {}",
                            row.id, row.kind, row.path
                        ),
                    ));
                }
                if matches!(event, CoreEvent::CssSheetDone { .. }) {
                    if !row.css_decoded {
                        return Err(error(
                            "assembly.transport",
                            format!(
                                "CSS done before decoded block: {:?} {:?} {}",
                                row.id, row.kind, row.path
                            ),
                        ));
                    }
                    row.css_terminal = Some(CssTerminal::Done);
                    self.css_order.push(row.path.to_owned());
                } else if std::mem::replace(&mut row.css_decoded, true) {
                    return Err(error(
                        "assembly.transport",
                        format!(
                            "duplicate CSS decoded block: {:?} {:?} {}",
                            row.id, row.kind, row.path
                        ),
                    ));
                }
            }
            CoreEvent::NetworkError {
                tab_id,
                request_id,
                stylesheet_slot_id,
                kind,
                url,
                error_kind,
                response,
                body,
                ..
            } => {
                let i = self.index(Identity {
                    tab: *tab_id,
                    generation: *request_id,
                    slot: *stylesheet_slot_id,
                })?;
                let row = &mut self.issued[i];
                let resource = match row.kind {
                    ResourceKind::Html => addressing::ResourceKind::Document,
                    _ => addressing::ResourceKind::Stylesheet,
                };
                if row.kind != *kind
                    || row.url != *url
                    || row.terminal.is_some()
                    || row
                        .started
                        .as_ref()
                        .is_some_and(|start| Some(start) != response.as_ref())
                    || (body.is_some() && response.is_none())
                    || body.is_some_and(|b| {
                        !b.matches_route(*kind) || b.delivered_bytes() != row.delivered
                    })
                    || response.as_ref().is_some_and(|r| {
                        r.original_url() != &row.original
                            || r.resource_kind() != resource
                            || r.redirect_chain().len() > 1
                    })
                {
                    return Err(error(
                        "assembly.transport",
                        format!(
                            "unmatched network failure: {:?} {:?} {}",
                            row.id, row.kind, row.path
                        ),
                    ));
                }
                row.terminal = Some(NetworkTerminal::Error {
                    kind: *error_kind,
                    status: response
                        .as_ref()
                        .and_then(net::NetworkResponseInfo::status_code),
                    reached_hops: response.as_ref().map_or(0, |r| r.redirect_chain().len()),
                    body: *body,
                });
            }
            CoreEvent::CssRuntimeFailed {
                tab_id,
                request_id,
                stylesheet_slot_id,
                url,
                failure,
            } => {
                let i = self.index(Identity {
                    tab: *tab_id,
                    generation: *request_id,
                    slot: Some(*stylesheet_slot_id),
                })?;
                let row = &mut self.issued[i];
                if !row.buffer || row.url != *url || row.css_terminal.is_some() {
                    return Err(error(
                        "assembly.transport",
                        format!(
                            "unmatched CSS runtime failure: {:?} {:?} {}",
                            row.id, row.kind, row.path
                        ),
                    ));
                }
                row.css_terminal = Some(CssTerminal::Failed(*failure));
            }
        }
        Ok(())
    }

    fn received(&mut self, input: AssemblyInput, event: CoreEvent) -> Result<()> {
        self.observe_event(input, &event)?;
        let failed = matches!(
            event,
            CoreEvent::NetworkError { .. }
                | CoreEvent::CssRuntimeFailed { .. }
                | CoreEvent::HtmlParseFinished { result: Err(_), .. }
        );
        self.tab
            .as_mut()
            .ok_or_else(|| transport("Tab unavailable"))?
            .on_core_event(event)
            .map_err(|_| transport("Browser event publication failed"))?;
        if failed {
            return Err(transport("producer reported failure"));
        }
        Ok(())
    }

    fn finished(&self) -> bool {
        self.parser_terminal
            .as_ref()
            .is_some_and(|p| matches!(p, ParserTerminal::Done(_)))
            && self.issued.iter().all(|r| {
                matches!(r.terminal, Some(NetworkTerminal::Done { .. }))
                    && (!r.buffer || matches!(r.css_terminal, Some(CssTerminal::Done)))
            })
    }

    fn drive(
        &mut self,
        input: AssemblyInput,
        gate: Option<(&str, &str)>,
        deadline: Instant,
    ) -> Result<(AssemblyFacts, String, bool)> {
        self.drive_with_context(input, gate, deadline, &egui::Context::default())
    }

    fn drive_with_context(
        &mut self,
        input: AssemblyInput,
        gate: Option<(&str, &str)>,
        deadline: Instant,
        ctx: &egui::Context,
    ) -> Result<(AssemblyFacts, String, bool)> {
        self.navigate(input)?;
        self.drive_started(input, gate, deadline, ctx)
    }

    fn navigate(&mut self, input: AssemblyInput) -> Result<()> {
        self.tab
            .as_mut()
            .ok_or_else(|| transport("Tab unavailable"))?
            .navigate_to_new(format!("http://{}{}", self.server.address, input.entry))
            .map_err(|_| transport("fixture navigation rejected"))
    }

    fn drive_started(
        &mut self,
        input: AssemblyInput,
        gate: Option<(&str, &str)>,
        deadline: Instant,
        ctx: &egui::Context,
    ) -> Result<(AssemblyFacts, String, bool)> {
        ctx.set_zoom_factor(1.0);
        let mut pending = false;
        loop {
            self.route(input)?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(error("assembly.timeout", "execution deadline"));
            }
            let finished = self.finished();
            let tab = self
                .tab
                .as_mut()
                .ok_or_else(|| transport("Tab unavailable"))?;
            let parsed = tab.observe_parsed_document();
            if matches!(
                parsed.phase(),
                ParsedDocumentPhase::Failed | ParsedDocumentPhase::InvalidEvidence
            ) {
                return Err(transport("invalid active document"));
            }
            if self
                .parser_terminal
                .as_ref()
                .is_some_and(|p| matches!(p, ParserTerminal::Done(_)))
                && parsed.phase() == ParsedDocumentPhase::Parsed
                && parsed.request_id() == self.issued.first().map(|r| r.id.generation)
                && parsed.document().is_some()
            {
                if let Some((first, held)) = gate
                    && !pending
                    && self.server.saw(first)
                    && self.server.saw(held)
                    && self.network_order == [first]
                    && self.css_order == [first]
                    && self
                        .issued
                        .iter()
                        .any(|r| r.path == held && r.terminal.is_none())
                {
                    if !matches!(
                        tab.render_observed_frame(ctx, frame_input()),
                        Err(FrameObservationError::IncompleteDocument)
                    ) {
                        return Err(error(
                            "assembly.frame",
                            "pending dependency was not rejected",
                        ));
                    }
                    self.check_frame_commands("pending frame")?;
                    pending = true;
                    self.server.release();
                    continue;
                }
                if finished {
                    if gate.is_some() && !pending {
                        return Err(transport("missing causal pending witness"));
                    }
                    let input = frame_input();
                    let rect = input
                        .screen_rect
                        .ok_or_else(|| transport("fixture viewport unavailable"))?;
                    let frame = tab
                        .render_observed_frame(ctx, input)
                        .map_err(|e| error("assembly.frame", format!("{e:?}")))?;
                    let (facts, debug) = observe::read(
                        &frame,
                        self.server.address,
                        [f64::from(rect.width()), f64::from(rect.height())],
                    )?;
                    if Instant::now() >= deadline {
                        return Err(error(
                            "assembly.timeout",
                            "execution exceeded deadline in production call",
                        ));
                    }
                    drop(frame);
                    self.check_frame_commands("accepted frame")?;
                    return Ok((facts, debug, pending));
                }
            }
            match self
                .events
                .recv_timeout(remaining.min(Duration::from_millis(2)))
            {
                Ok(event) => self.received(input, event)?,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(transport("producer disconnected before accepted frame"));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn terminal_evidence(&self) -> TerminalEvidence {
        TerminalEvidence {
            requests: self
                .issued
                .iter()
                .map(|r| RequestEvidence {
                    identity: r.id,
                    kind: r.kind,
                    path: r.path,
                    started_status: r
                        .started
                        .as_ref()
                        .and_then(net::NetworkResponseInfo::status_code),
                    network: r.terminal,
                    css_buffer_sent: r.buffer,
                    css_done_sent: r.done_sent,
                    css_abort_sent: r.abort_sent,
                    css: r.css_terminal,
                })
                .collect(),
            parser_started: self.parser_started,
            parser_done_sent: self.parser_done_sent,
            parser_terminal: self.parser_terminal.clone(),
        }
    }

    fn close(
        &mut self,
        input: AssemblyInput,
        deadline: Instant,
        successful: bool,
    ) -> (Cleanup, Vec<String>, Vec<crate::model::HarnessError>, bool) {
        let mut cleanup = Cleanup {
            cancellations: 0,
            css_aborts: 0,
            browser_cancel_seen: false,
            browser_css_abort_seen: false,
            dispatchers_joined: 0,
            event_channel_disconnected: false,
            listener_refused: false,
            server_and_connections_retired: false,
        };
        let mut errors = Vec::new();
        let mut unresolved = false;
        // Drain queued Browser commands while senders still exist. Retirement
        // commands may proceed; all other commands are retained as failures.
        while let Some(command) = self
            .frame_command
            .take()
            .or_else(|| self.commands.try_recv().ok())
        {
            if let Err(e) = budget(&mut self.commands_seen) {
                errors.push(e);
                break;
            }
            let cancellation = matches!(command, CoreCommand::CancelRequest { .. });
            let css_abort = matches!(command, CoreCommand::CssAbort { .. });
            match self.route_retirement(
                command,
                &mut cleanup.cancellations,
                &mut cleanup.css_aborts,
            ) {
                Ok(()) => {
                    cleanup.browser_cancel_seen |= cancellation;
                    cleanup.browser_css_abort_seen |= css_abort;
                }
                Err(e) => errors.push(e),
            }
        }
        if cleanup.cancellations == 0
            && let Some(main) = self.issued.first()
            && let Err(e) = self.cancel(main.id, &mut cleanup.cancellations)
        {
            errors.push(e);
        }
        for i in 0..self.issued.len() {
            if let Err(e) = self.abort(i, &mut cleanup.css_aborts) {
                errors.push(e);
            }
        }
        self.server.stop();
        self.tab.take();
        self.network.take();
        self.parser.take();
        self.css.take();
        for handle in self.joins.drain(..) {
            match join_owned(handle, deadline, "dispatcher") {
                Ok(()) => cleanup.dispatchers_joined += 1,
                Err(e) => {
                    errors.push(e);
                    unresolved = true;
                }
            }
        }
        let (paths, problems, server_unresolved) = self.server.finish(deadline);
        cleanup.server_and_connections_retired = !server_unresolved;
        cleanup.listener_refused = !problems
            .iter()
            .any(|e| e.detail == "listener refusal unverified");
        errors.extend(problems);
        loop {
            match self
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(event) => {
                    let exhausted = self.events_seen >= MESSAGES;
                    if let Err(e) = self.observe_event(input, &event) {
                        errors.push(e);
                        if exhausted {
                            unresolved = true;
                            break;
                        }
                    }
                    if successful && !errors.iter().any(|e| e.code == "assembly.late-event") {
                        errors.push(error(
                            "assembly.late-event",
                            "event arrived after certified frame",
                        ));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    cleanup.event_channel_disconnected = true;
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {
                    errors.push(error(
                        "assembly.cleanup",
                        "event-channel closure unverified",
                    ));
                    unresolved = true;
                    break;
                }
            }
            if Instant::now() >= deadline {
                errors.push(error("assembly.cleanup", "event retirement deadline"));
                unresolved = true;
                break;
            }
        }
        if cleanup.event_channel_disconnected {
            if self.parser_done_sent && self.parser_terminal.is_none() {
                errors.push(transport(
                    "parser terminal unobserved after producer closure",
                ));
            }
            for row in &self.issued {
                let missing = if row.terminal.is_none() {
                    Some("network")
                } else if row.done_sent && row.css_terminal.is_none() {
                    Some("CSS")
                } else {
                    None
                };
                if let Some(producer) = missing {
                    errors.push(error(
                        "assembly.cleanup",
                        format!(
                            "{producer} terminal unobserved after producer closure: {:?} {:?} {}",
                            row.id, row.kind, row.path
                        ),
                    ));
                }
            }
        }
        (cleanup, paths, errors, unresolved || server_unresolved)
    }
}

fn frame_input() -> egui::RawInput {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(
                crate::environment::WIDTH as f32,
                crate::environment::HEIGHT as f32,
            ),
        )),
        time: Some(0.0),
        ..Default::default()
    };
    if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
        viewport.native_pixels_per_point = Some(1.0);
    }
    input
}

pub(super) fn run(
    input: AssemblyInput,
    kind: ScheduleKind,
    gate: Option<(&'static str, &'static str)>,
    invocation_deadline: Instant,
) -> std::result::Result<(AssemblyFacts, Scenario), AssemblyFailure> {
    run_with(
        input,
        kind,
        gate,
        invocation_deadline,
        |owner, _, deadline| owner.drive(input, gate, deadline),
    )
}

fn run_with(
    input: AssemblyInput,
    kind: ScheduleKind,
    gate: Option<(&'static str, &'static str)>,
    invocation_deadline: Instant,
    drive: impl FnOnce(&mut Owner, &Sender<CoreEvent>, Instant) -> Result<(AssemblyFacts, String, bool)>,
) -> std::result::Result<(AssemblyFacts, Scenario), AssemblyFailure> {
    let now = Instant::now();
    if invocation_deadline <= now + CLEANUP {
        return Err(error("assembly.timeout", "invocation deadline").into());
    }
    let deadline = (now + EXECUTION).min(invocation_deadline - CLEANUP);
    let cleanup_deadline = deadline + CLEANUP;
    let (commands_tx, commands) = mpsc::channel();
    let (net_tx, net_rx) = mpsc::channel();
    let (parse_tx, parse_rx) = mpsc::channel();
    let (css_tx, css_rx) = mpsc::channel();
    let (events_tx, events) = mpsc::channel();
    let mut owner = Owner {
        tab: None,
        server: Server::start(
            input.routes,
            gate.map(|(_, held)| held),
            deadline,
            cleanup_deadline,
        )?,
        commands,
        frame_command: None,
        events,
        network: Some(net_tx),
        parser: Some(parse_tx),
        css: Some(css_tx),
        joins: vec![],
        issued: vec![],
        network_order: vec![],
        css_order: vec![],
        parser_started: false,
        parser_done_sent: false,
        parser_terminal: None,
        commands_seen: 0,
        events_seen: 0,
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        owner.joins.push(runtime_net::start_net_runtime_joinable(
            net_rx,
            events_tx.clone(),
        ));
        owner
            .joins
            .push(runtime_parse::start_parse_runtime_joinable(
                parse_rx,
                events_tx.clone(),
            ));
        owner.joins.push(runtime_css::start_css_runtime_joinable(
            css_rx,
            events_tx.clone(),
        ));
        let mut tab = Tab::new(1);
        tab.set_bus_sender(commands_tx);
        owner.tab = Some(tab);
        drive(&mut owner, &events_tx, deadline)
    }))
    .unwrap_or_else(|_| Err(error("assembly.panic", "fixture owner unwound")));
    drop(events_tx);
    let close_deadline = (Instant::now() + CLEANUP).min(cleanup_deadline);
    let (cleanup, paths, failures, unresolved) = owner.close(input, close_deadline, result.is_ok());
    let (semantic, snapshot, pending_frame_rejected) = match result {
        Ok(value) if failures.is_empty() && !unresolved => value,
        result => {
            return Err(AssemblyFailure {
                primary: result.err(),
                cleanup: failures,
                unresolved,
                retirement: Some(cleanup),
                terminals: Some(Box::new(owner.terminal_evidence())),
            });
        }
    };
    let mut actual_paths: Vec<_> = owner
        .issued
        .iter()
        .flat_map(|r| r.redirects.iter().map(String::as_str))
        .collect();
    actual_paths.sort_unstable();
    if actual_paths != paths || paths.len() != input.routes.len() {
        return Err(AssemblyFailure {
            primary: Some(transport(
                "wire routes did not correspond to admitted response lineage",
            )),
            cleanup: vec![],
            unresolved: false,
            retirement: Some(cleanup),
            terminals: Some(Box::new(owner.terminal_evidence())),
        });
    }
    let scenario = Scenario {
        schedule: Schedule {
            kind,
            http_routes: paths,
            network_terminal_order: std::mem::take(&mut owner.network_order),
            css_terminal_order: std::mem::take(&mut owner.css_order),
            pending_frame_rejected,
        },
        cleanup,
        snapshot,
    };
    let mut buffer = crate::networking::bounds::Buffer::new(SCENARIO_STORAGE);
    if serde_json::to_writer(&mut buffer, &(&semantic, &scenario)).is_err() {
        return Err(AssemblyFailure {
            primary: Some(error(
                "assembly.budget",
                "execution observation storage limit",
            )),
            cleanup: vec![],
            unresolved: false,
            retirement: Some(scenario.cleanup),
            terminals: Some(Box::new(owner.terminal_evidence())),
        });
    }
    Ok((semantic, scenario))
}

#[cfg(test)]
pub(super) fn terminal_witness(input: AssemblyInput) {
    let failure = run_with(
        input,
        ScheduleKind::Single,
        None,
        Instant::now() + super::INVOCATION,
        |owner, _, deadline| {
            owner.navigate(input)?;
            owner.route(input)?;
            let event = next_event(owner, deadline);
            let CoreEvent::NetworkStart {
                tab_id,
                request_id,
                stylesheet_slot_id,
                kind,
                ref response,
            } = event
            else {
                panic!("expected actual production NetworkStart, observed {event:?}");
            };
            let terminal = |generation, response| CoreEvent::NetworkDone {
                tab_id,
                request_id: generation,
                stylesheet_slot_id,
                kind,
                response,
                body: net::BodyProgress::try_new(kind, 0).unwrap(),
            };
            let missing_start = owner
                .observe_event(input, &terminal(request_id, response.clone()))
                .unwrap_err();
            assert!(missing_start.detail.contains("missing matching start"));
            assert!(owner.issued[0].terminal.is_none());
            let wrong_generation = owner
                .observe_event(input, &terminal(request_id + 1, response.clone()))
                .unwrap_err();
            assert!(wrong_generation.detail.contains("unknown request identity"));
            owner.observe_event(input, &event)?;
            let duplicate_start = owner.observe_event(input, &event).unwrap_err();
            assert!(duplicate_start.detail.contains("duplicate network start"));
            assert!(owner.issued[0].terminal.is_none() && !owner.finished());
            let mut mismatched = terminal(request_id, response.clone());
            let CoreEvent::NetworkDone { body, .. } = &mut mismatched else {
                unreachable!()
            };
            *body = net::BodyProgress::try_new(kind, 1).unwrap();
            let progress = owner.observe_event(input, &mismatched).unwrap_err();
            assert!(progress.detail.contains("bounded body"));
            assert!(owner.issued[0].terminal.is_none());
            while owner.issued[0].terminal.is_none() {
                let event = next_event(owner, deadline);
                owner.observe_event(input, &event)?;
                if matches!(event, CoreEvent::NetworkDone { .. }) {
                    let duplicate = owner.observe_event(input, &event).unwrap_err();
                    assert!(duplicate.detail.contains("duplicate network terminal"));
                    println!(
                        "AJ10_TERMINALS controlled {:?} {:?} {:?} {:?}",
                        missing_start.detail,
                        wrong_generation.detail,
                        duplicate_start.detail,
                        duplicate.detail
                    );
                }
            }
            Err(transport("controlled validation witness"))
        },
    )
    .unwrap_err();
    assert!(
        failure.cleanup.is_empty() && !failure.unresolved,
        "{}",
        failure.detail()
    );
    assert!(matches!(
        failure.terminals.unwrap().requests[0].network,
        Some(NetworkTerminal::Done { .. })
    ));
}

#[cfg(test)]
fn next_event(owner: &Owner, deadline: Instant) -> CoreEvent {
    owner
        .events
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .expect("actual production worker event before deadline")
}

#[cfg(test)]
pub(super) fn discarded_frame_witness(input: AssemblyInput) {
    let failure = run_with(
        input,
        ScheduleKind::Single,
        None,
        Instant::now() + super::INVOCATION,
        |owner, _, deadline| {
            let ctx = egui::Context::default();
            ctx.on_end_pass(
                "AJ10 discard",
                std::sync::Arc::new(|ctx| ctx.request_discard("AJ10 witness")),
            );
            let result = owner.drive_with_context(input, None, deadline, &ctx);
            assert!(
                owner.finished(),
                "production workers must settle before discard"
            );
            result
        },
    )
    .unwrap_err();
    assert!(
        failure.cleanup.is_empty() && !failure.unresolved,
        "{}",
        failure.detail()
    );
    let primary = failure.primary.unwrap();
    assert_eq!(
        (primary.code, primary.detail.as_str()),
        ("assembly.frame", "Discarded")
    );
    println!("AJ10_NONACCEPTED {:?}: {:?}", primary.code, primary.detail);
}

#[cfg(test)]
pub(super) fn retirement_witness() {
    use std::sync::mpsc::sync_channel;
    let input = crate::fixtures::fixture("assembly/external-stylesheet");
    let crate::model::FixtureInput::Assembly(input) = input.input else {
        panic!()
    };
    let held = input
        .routes
        .iter()
        .find(|r| r.reply.purpose() == Purpose::Css)
        .unwrap()
        .path;
    let timeout = run_with(
        input,
        ScheduleKind::Single,
        Some((input.entry, held)),
        Instant::now() + super::INVOCATION,
        |owner, _, work_deadline| {
            owner.navigate(input)?;
            // First witness the actual request. The short deadline starts only
            // after the owned listener has recorded it and is holding its response.
            while !owner.server.saw(held) {
                owner.route(input)?;
                let remaining = work_deadline.saturating_duration_since(Instant::now());
                assert!(
                    remaining > Duration::from_millis(50),
                    "held request not reached within work budget"
                );
                match owner
                    .events
                    .recv_timeout(remaining.min(Duration::from_millis(2)))
                {
                    Ok(event) => owner.received(input, event)?,
                    Err(RecvTimeoutError::Timeout) => (),
                    Err(RecvTimeoutError::Disconnected) => {
                        panic!("workers retired before held request")
                    }
                }
            }
            let started = Instant::now();
            let deadline = started + Duration::from_millis(50);
            assert!(deadline < work_deadline);
            let result = owner.drive_started(input, None, deadline, &egui::Context::default());
            assert!(Instant::now() >= deadline);
            assert!(
                owner.server.saw(held),
                "an actual issued stylesheet reached the barrier"
            );
            assert!(
                owner
                    .issued
                    .iter()
                    .any(|r| r.path == held && r.terminal.is_none())
            );
            println!(
                "AJ10_TIMEOUT elapsed_ms={} outstanding={held}",
                started.elapsed().as_millis()
            );
            result
        },
    )
    .unwrap_err();
    assert_eq!(timeout.primary.as_ref().unwrap().code, "assembly.timeout");
    assert!(
        timeout.cleanup.is_empty() && !timeout.unresolved,
        "{}",
        timeout.detail()
    );
    let css = &timeout.terminals.as_ref().unwrap().requests[1];
    // Closing a blocked socket can produce an I/O failure or the worker can
    // observe the real cancellation flag, depending on its checkpoint.
    assert!(matches!(css.network, Some(NetworkTerminal::Error { .. })));
    assert!(css.css.is_none() && !css.css_done_sent);
    println!("AJ10_RETIREMENT {}", timeout.detail());

    for fault in ["assembly.transport", "assembly.panic"] {
        let failure = run_with(
            input,
            ScheduleKind::Single,
            None,
            Instant::now() + super::INVOCATION,
            |owner, _, deadline| {
                owner.navigate(input)?;
                loop {
                    while let Ok(command) = owner.commands.try_recv() {
                        let buffered = matches!(command, CoreCommand::CssChunk { .. });
                        owner.route_command(input, command)?;
                        if buffered {
                            // A real CSS buffer is outstanding. Verify fallback
                            // abort and refusal to dispatch the queued CssDone and
                            // the second navigation fetch.
                            if fault == "assembly.panic" {
                                std::panic::resume_unwind(Box::new("controlled unwind"));
                            }
                            owner.navigate(input)?;
                            return Err(transport("controlled error with outstanding CSS buffer"));
                        }
                    }
                    let event = next_event(owner, deadline);
                    owner.received(input, event)?;
                }
            },
        )
        .unwrap_err();
        assert_eq!(failure.primary.as_ref().unwrap().code, fault);
        assert!(
            failure.cleanup.iter().any(|e| e.detail.contains("CssDone")),
            "{}",
            failure.detail()
        );
        assert_eq!(
            failure
                .cleanup
                .iter()
                .any(|e| e.detail.contains("FetchStream")),
            fault == "assembly.transport"
        );
        assert!(!failure.unresolved, "{}", failure.detail());
        let retired = failure.retirement.as_ref().unwrap();
        assert_eq!(
            (
                retired.cancellations,
                retired.css_aborts,
                retired.dispatchers_joined
            ),
            (2, 1, 3)
        );
        assert!(
            retired.event_channel_disconnected
                && retired.listener_refused
                && retired.server_and_connections_retired
        );
        let css = &failure.terminals.as_ref().unwrap().requests[1];
        assert!(
            css.css_buffer_sent && css.css_abort_sent && !css.css_done_sent && css.css.is_none()
        );
        println!("AJ10_RETIREMENT {}", failure.detail());
    }

    for late in [false, true] {
        // Only the test perturbs bytes in the dispatched command. The real
        // CSS worker responds either in drive or during the close drain.
        let failure = run_with(
            input,
            ScheduleKind::Single,
            None,
            Instant::now() + super::INVOCATION,
            |owner, _, deadline| {
                owner.navigate(input)?;
                loop {
                    while let Ok(mut command) = owner.commands.try_recv() {
                        let mut malformed = false;
                        if let CoreCommand::CssChunk { bytes, .. } = &mut command {
                            bytes.clear();
                            malformed = true;
                        }
                        owner.route_command(input, command)?;
                        if malformed {
                            if late {
                                return Err(transport(
                                    "controlled failure before CSS runtime returned",
                                ));
                            }
                            // Preserve the queued CssDone. When Browser sees
                            // the worker's failure, it also emits an exact abort.
                            loop {
                                owner.received(input, next_event(owner, deadline))?;
                            }
                        }
                    }
                    owner.received(input, next_event(owner, deadline))?;
                }
            },
        )
        .unwrap_err();
        assert!(!failure.unresolved, "{}", failure.detail());
        let evidence = &failure.terminals.as_ref().unwrap().requests[1];
        assert!(matches!(
            evidence.css,
            Some(CssTerminal::Failed(
                bus::css_decode::CssRuntimeFailure::InputLength
            ))
        ));
        assert!(evidence.identity.slot.is_some());
        let retired = failure.retirement.as_ref().unwrap();
        assert_eq!(
            retired.browser_css_abort_seen,
            !late,
            "{}",
            failure.detail()
        );
        assert_eq!(retired.css_aborts, usize::from(late));
        assert!(retired.event_channel_disconnected);
        println!("AJ10_CSS_FAILURE during_close={late} {}", failure.detail());
    }

    let (release, waiting) = sync_channel(0);
    let (retired, confirmed) = mpsc::channel();
    let handle = thread::spawn(move || {
        waiting.recv_timeout(CLEANUP).unwrap();
        retired.send(()).unwrap();
    });
    let result = join_owned(handle, Instant::now(), "test held worker");
    assert!(result.unwrap_err().detail.contains("unverified"));
    release.send(()).unwrap();
    confirmed.recv_timeout(CLEANUP).unwrap();
}

#[cfg(test)]
pub(super) fn unresolved_witness(input: AssemblyInput) -> AssemblyFailure {
    let mut held = None;
    let failure = run_with(
        input,
        ScheduleKind::Single,
        None,
        Instant::now() + super::INVOCATION,
        |_, producer, _| {
            held = Some(producer.clone());
            Err(transport("controlled retained event sender"))
        },
    )
    .unwrap_err();
    drop(held.take().unwrap());
    assert!(failure.unresolved, "{}", failure.detail());
    let retirement = failure.retirement.as_ref().unwrap();
    assert_eq!(retirement.dispatchers_joined, 3);
    assert!(!retirement.event_channel_disconnected);
    assert!(retirement.listener_refused && retirement.server_and_connections_retired);
    failure
}
