//! AJ9 acceptance through the real fetch, parse, CSS and retained frame path.
#[cfg(feature = "conformance-observation")]
use super::super::FrameObservationError;
use super::super::Tab;
#[cfg(feature = "conformance-observation")]
use bus::CoreCommand;
use bus::CoreEvent;
#[cfg(feature = "conformance-observation")]
use core_types::ResourceKind;
#[cfg(feature = "conformance-observation")]
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[test]
fn aj9_default_document_and_stylesheet_settlement_gate() {
    let tab = Tab::new(1);
    assert!(matches!(
        tab.static_input_settlement(),
        Ok(super::super::load_observation::StaticInputSettlement::Idle)
    ));
    let settled = completed_document("<!doctype html><p id=target>ready</p>");
    assert_eq!(
        settled.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::SettledInputsOnly
    );
    let pending = completed_document(
        "<!doctype html><link rel=stylesheet href=x.css><p id=target>pending</p>",
    );
    assert_eq!(pending.page.stylesheet_slot_count(), 1);
    assert_eq!(
        pending.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::Pending
    );
}

#[test]
fn aj9_default_render_completion_is_current_and_fallible() {
    let mut tab = completed_document(
        "<!doctype html><div id=target style='width:40px;height:12px;background-color:#123456'></div>",
    );
    let context = egui::Context::default();
    context.begin_pass(frame_input());
    assert_eq!(
        tab.ui_content(&context).unwrap(),
        super::super::PageFrameStatus::Rendered
    );
    let output = context.end_pass();
    assert!(!output.platform_output.requested_discard());
    let layout = tab
        .page
        .retained_layout_artifact()
        .expect("actual layout")
        .key();
    assert!(tab.page.retained_paint_artifact().is_some());
    let paint_recomputes = tab
        .page
        .render_pipeline_debug_snapshot()
        .paint_artifacts
        .stats
        .recompute_count;
    context.begin_pass(frame_input());
    assert_eq!(
        tab.ui_content(&context).unwrap(),
        super::super::PageFrameStatus::Rendered
    );
    let _ = context.end_pass();
    assert_eq!(tab.page.retained_layout_artifact().unwrap().key(), layout);
    assert!(tab.page.retained_paint_artifact().is_some());
    assert_eq!(
        tab.page
            .render_pipeline_debug_snapshot()
            .paint_artifacts
            .stats
            .recompute_count,
        paint_recomputes
    );
}

#[test]
fn aj9_default_nonreplacing_navigation_preserves_active_result() {
    let mut tab = completed_document("<!doctype html><p id=target>x</p>");
    let context = egui::Context::default();
    context.begin_pass(frame_input());
    assert_eq!(
        tab.ui_content(&context).unwrap(),
        super::super::PageFrameStatus::Rendered
    );
    let _ = context.end_pass();
    let old = tab.active_document_request_id();
    assert!(old.is_some());
    let old_handle = tab.dom_handle;
    let old_layout = tab.page.retained_layout_artifact().unwrap().key();
    let (sender, _commands) = std::sync::mpsc::channel();
    tab.set_bus_sender(sender);
    tab.navigate_to_new("https://example.test/next".into())
        .expect("nonreplacing navigation submitted");
    assert_eq!(tab.active_document_request_id(), old);
    assert_eq!(tab.dom_handle, old_handle);
    assert_eq!(
        tab.page.retained_layout_artifact().unwrap().key(),
        old_layout
    );
    assert!(
        tab.page.dom.is_some(),
        "pending navigation retains the active page"
    );
}

#[test]
fn aj9_default_failure_retirement_invalidates_result() {
    let mut tab = completed_document("<!doctype html><p>x</p>");
    let context = egui::Context::default();
    context.begin_pass(frame_input());
    assert_eq!(
        tab.ui_content(&context).unwrap(),
        super::super::PageFrameStatus::Rendered
    );
    let _ = context.end_pass();
    assert!(tab.page.retained_layout_artifact().is_some());
    assert!(tab.page.retained_paint_artifact().is_some());
    tab.fail_document(super::super::state::DocumentLoadFailure::ParserCommandDeliveryUnavailable);
    assert_eq!(
        tab.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::Failed
    );
    tab.page.reset_for_navigation();
    assert!(tab.page.dom.is_none());
    assert!(tab.page.retained_layout_artifact().is_none());
    assert!(tab.page.retained_paint_artifact().is_none());
}

#[cfg(feature = "conformance-observation")]
fn response(status: u16, kind: &str, body: &[u8], location: Option<&str>) -> Vec<u8> {
    let mut wire = format!("HTTP/1.1 {status} Fixture\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len()).into_bytes();
    if let Some(location) = location {
        wire.extend_from_slice(format!("Location: {location}\r\n").as_bytes());
    }
    wire.extend_from_slice(b"\r\n");
    wire.extend_from_slice(body);
    wire
}

#[cfg(feature = "conformance-observation")]
pub(super) struct Loopback {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    gate: Arc<(Mutex<bool>, Condvar)>,
    partition_gate: Arc<(Mutex<bool>, Condvar)>,
    thread: Option<JoinHandle<Result<Vec<String>, String>>>,
}

#[cfg(feature = "conformance-observation")]
impl Loopback {
    pub(super) fn new(
        routes: BTreeMap<String, Vec<u8>>,
        held: Option<&'static str>,
        partitioned: bool,
        deadline: Instant,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("owned loopback listener");
        listener.set_nonblocking(true).expect("bounded acceptor");
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let gate = Arc::new((Mutex::new(held.is_none()), Condvar::new()));
        let partition_gate = Arc::new((Mutex::new(!partitioned), Condvar::new()));
        let stopped = stop.clone();
        let released = gate.clone();
        let partition_release = partition_gate.clone();
        let thread = thread::spawn(move || {
            let mut workers: Vec<JoinHandle<Result<String, String>>> = Vec::new();
            let mut failure = None;
            loop {
                let (socket, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if stopped.load(Ordering::Acquire) {
                            break;
                        }
                        thread::park_timeout(Duration::from_millis(10));
                        continue;
                    }
                    Err(error) => {
                        failure = Some(error.to_string());
                        break;
                    }
                };
                if stopped.load(Ordering::Acquire) {
                    break;
                }
                if workers.len() >= 16 {
                    failure = Some("connection limit".into());
                    break;
                }
                let route = routes.clone();
                let gate = released.clone();
                let partition_gate = partition_release.clone();
                workers.push(thread::spawn(move || {
                    handle_connection(socket, route, held, gate, partitioned, partition_gate)
                }));
            }
            let mut paths = Vec::new();
            for worker in workers {
                match join_owned(worker, deadline, "connection") {
                    Ok(Ok(path)) => paths.push(path),
                    Ok(Err(error)) => {
                        failure.get_or_insert(error);
                    }
                    Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
            failure.map_or(Ok(paths), Err)
        });
        Self {
            address,
            stop,
            gate,
            partition_gate,
            thread: Some(thread),
        }
    }
    pub(super) fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }
    fn release(&self) {
        let (lock, condvar) = &*self.gate;
        *lock.lock().expect("gate mutex") = true;
        condvar.notify_all();
    }
    fn release_partition(&self) {
        let (lock, condvar) = &*self.partition_gate;
        *lock.lock().expect("partition mutex") = true;
        condvar.notify_all();
    }
    fn finish(&mut self, deadline: Instant) -> Result<Vec<String>, String> {
        self.release();
        self.release_partition();
        self.stop.store(true, Ordering::Release);
        let thread = self.thread.take().ok_or("already joined")?;
        thread.thread().unpark();
        let paths = join_owned(thread, deadline, "server")??;
        match TcpStream::connect_timeout(&self.address, Duration::from_millis(100)) {
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {}
            Ok(_) => return Err("listener remained open".into()),
            Err(error) => return Err(format!("listener closure unverified: {error}")),
        }
        Ok(paths)
    }
}

#[cfg(feature = "conformance-observation")]
impl Drop for Loopback {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.finish(Instant::now() + Duration::from_secs(15));
        }
    }
}

#[cfg(feature = "conformance-observation")]
fn join_owned<T>(join: JoinHandle<T>, deadline: Instant, owner: &str) -> Result<T, String> {
    while !join.is_finished() {
        if Instant::now() >= deadline {
            return Err(format!("{owner} join deadline"));
        }
        thread::park_timeout(Duration::from_millis(10));
    }
    join.join().map_err(|_| format!("{owner} panic"))
}

#[cfg(feature = "conformance-observation")]
fn handle_connection(
    mut socket: TcpStream,
    routes: BTreeMap<String, Vec<u8>>,
    held: Option<&'static str>,
    gate: Arc<(Mutex<bool>, Condvar)>,
    partitioned: bool,
    partition_gate: Arc<(Mutex<bool>, Condvar)>,
) -> Result<String, String> {
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    socket
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(socket.try_clone().map_err(|e| e.to_string())?).take(8192);
    let mut line = String::new();
    let mut bytes = reader.read_line(&mut line).map_err(|e| e.to_string())?;
    if bytes == 0 {
        return Err("empty request".into());
    }
    let path = line
        .split_whitespace()
        .nth(1)
        .ok_or("missing path")?
        .to_owned();
    loop {
        line.clear();
        let read = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        bytes = bytes.checked_add(read).ok_or("header count overflow")?;
        if read == 0 || bytes > 8192 {
            return Err("header bound".into());
        }
        if line == "\r\n" {
            break;
        }
    }
    let payload = routes
        .get(&path)
        .ok_or_else(|| format!("unexpected path: {path}"))?;
    if held == Some(path.as_str()) {
        let (lock, condvar) = &*gate;
        let open = lock.lock().map_err(|_| "gate poisoned")?;
        let (open, timeout) = condvar
            .wait_timeout_while(open, Duration::from_secs(10), |open| !*open)
            .map_err(|_| "gate poisoned")?;
        if timeout.timed_out() && !*open {
            return Err("held response deadline".into());
        }
    }
    if partitioned && path == "/doc" {
        let header_end = payload
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
            .ok_or("response header terminator")?
            + 4;
        let split = header_end + (payload.len() - header_end) / 2;
        socket
            .write_all(&payload[..split])
            .map_err(|e| e.to_string())?;
        let (lock, condvar) = &*partition_gate;
        let open = lock.lock().map_err(|_| "partition gate poisoned")?;
        let (open, timeout) = condvar
            .wait_timeout_while(open, Duration::from_secs(10), |open| !*open)
            .map_err(|_| "partition gate poisoned")?;
        if timeout.timed_out() && !*open {
            return Err("partition response deadline".into());
        }
        socket
            .write_all(&payload[split..])
            .map_err(|e| e.to_string())?;
    } else {
        socket.write_all(payload).map_err(|e| e.to_string())?;
    }
    Ok(path)
}

#[cfg(feature = "conformance-observation")]
pub(super) struct Workers {
    pub(super) tab: Option<Tab>,
    commands: mpsc::Receiver<CoreCommand>,
    network: Option<mpsc::Sender<CoreCommand>>,
    parser: Option<mpsc::Sender<CoreCommand>>,
    css: Option<mpsc::Sender<CoreCommand>>,
    pub(super) events: mpsc::Receiver<CoreEvent>,
    joins: Vec<JoinHandle<()>>,
    server: Loopback,
}

#[cfg(feature = "conformance-observation")]
#[derive(Default)]
struct CleanupCommands {
    cancels: Vec<(core_types::TabId, core_types::RequestId)>,
    aborts: Vec<(
        core_types::TabId,
        core_types::RequestId,
        core_types::StylesheetSlotId,
    )>,
}

#[cfg(feature = "conformance-observation")]
impl Workers {
    pub(super) fn new(server: Loopback, start: &str) -> Self {
        let (network, net_rx) = mpsc::channel();
        let (parser, parse_rx) = mpsc::channel();
        let (css, css_rx) = mpsc::channel();
        let (evt_tx, events) = mpsc::channel();
        let joins = vec![
            runtime_net::start_net_runtime_joinable(net_rx, evt_tx.clone()),
            runtime_parse::start_parse_runtime_joinable(parse_rx, evt_tx.clone()),
            runtime_css::start_css_runtime_joinable(css_rx, evt_tx.clone()),
        ];
        drop(evt_tx);
        let mut tab = Tab::new(1);
        let (command_tx, commands) = mpsc::channel();
        tab.set_bus_sender(command_tx);
        let url = server.url(start);
        let mut owner = Self {
            tab: Some(tab),
            commands,
            network: Some(network),
            parser: Some(parser),
            css: Some(css),
            events,
            joins,
            server,
        };
        owner
            .tab
            .as_mut()
            .expect("owned tab")
            .navigate_to_new(url)
            .expect("local navigation");
        owner
    }
    pub(super) fn route(&self) {
        self.route_checked().expect("AJ9 command route");
    }
    fn route_checked(&self) -> Result<CleanupCommands, String> {
        let mut routed = CleanupCommands::default();
        for command in self.commands.try_iter() {
            if let CoreCommand::FetchStream { request, .. } = &command
                && request.address().kind() == addressing::ResourceKind::Script
            {
                return Err("script fetch issued by inert fixture".into());
            }
            match command {
                c @ CoreCommand::FetchStream { .. } => self
                    .network
                    .as_ref()
                    .ok_or("network retired")?
                    .send(c)
                    .map_err(|e| e.to_string())?,
                c @ (CoreCommand::ParseHtmlStart { .. }
                | CoreCommand::ParseHtmlChunk { .. }
                | CoreCommand::ParseHtmlDone { .. }) => self
                    .parser
                    .as_ref()
                    .ok_or("parser retired")?
                    .send(c)
                    .map_err(|e| e.to_string())?,
                c @ (CoreCommand::CssChunk { .. } | CoreCommand::CssDone { .. }) => self
                    .css
                    .as_ref()
                    .ok_or("CSS retired")?
                    .send(c)
                    .map_err(|e| e.to_string())?,
                CoreCommand::CssAbort {
                    tab_id,
                    request_id,
                    stylesheet_slot_id,
                    url,
                } => {
                    self.css
                        .as_ref()
                        .ok_or("CSS retired")?
                        .send(CoreCommand::CssAbort {
                            tab_id,
                            request_id,
                            stylesheet_slot_id,
                            url,
                        })
                        .map_err(|e| e.to_string())?;
                    routed.aborts.push((tab_id, request_id, stylesheet_slot_id));
                }
                CoreCommand::CancelRequest { tab_id, request_id } => {
                    self.network
                        .as_ref()
                        .ok_or("network retired")?
                        .send(CoreCommand::CancelRequest { tab_id, request_id })
                        .map_err(|e| e.to_string())?;
                    self.parser
                        .as_ref()
                        .ok_or("parser retired")?
                        .send(CoreCommand::CancelRequest { tab_id, request_id })
                        .map_err(|e| e.to_string())?;
                    routed.cancels.push((tab_id, request_id));
                }
            }
        }
        Ok(routed)
    }
    fn settle(
        &mut self,
        held: Option<&str>,
        release_after: Option<&str>,
        deadline: Instant,
    ) -> Vec<String> {
        let mut terminal = Vec::new();
        let mut late_network = false;
        let mut late_css = false;
        loop {
            self.route();
            if self
                .tab
                .as_ref()
                .unwrap()
                .static_input_settlement()
                .unwrap()
                == super::super::load_observation::StaticInputSettlement::SettledInputsOnly
            {
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "AJ9 fixture deadline");
            let event = self
                .events
                .recv_timeout(remaining)
                .expect("AJ9 worker event deadline");
            match &event {
                CoreEvent::NetworkChunk {
                    kind: ResourceKind::Html,
                    ..
                } => {
                    terminal.push("html-chunk".into());
                    self.server.release_partition();
                }
                CoreEvent::NetworkDone {
                    kind: ResourceKind::Css,
                    response,
                    ..
                } => {
                    let path = response.requested_url();
                    terminal.push(format!("network:{path}"));
                    if release_after.is_some_and(|s| path.ends_with(s)) {
                        late_network = true;
                    }
                }
                CoreEvent::CssSheetDone { url, .. } => {
                    terminal.push(format!("css:{url}"));
                    if release_after.is_some_and(|s| url.ends_with(s)) {
                        late_css = true;
                    }
                }
                CoreEvent::NetworkError {
                    kind: ResourceKind::Css,
                    url,
                    ..
                } => terminal.push(format!("error:{url}")),
                _ => {}
            }
            self.tab
                .as_mut()
                .unwrap()
                .on_core_event(event)
                .expect("production event handling");
            if held.is_some() && late_network && late_css {
                self.server.release();
            }
        }
        if held.is_some() {
            assert!(
                late_network && late_css,
                "held response was released only after real later CSS completion"
            );
        }
        terminal
    }
    pub(super) fn cleanup(&mut self, deadline: Instant) -> Result<Vec<String>, String> {
        self.cleanup_recorded(deadline).map(|(paths, _)| paths)
    }
    fn cleanup_recorded(
        &mut self,
        deadline: Instant,
    ) -> Result<(Vec<String>, CleanupCommands), String> {
        self.server.release();
        self.server.release_partition();
        if let Some(tab) = self.tab.as_mut() {
            tab.retire_and_cancel_requests();
        }
        let routed = self.route_checked();
        let mut failure = routed.as_ref().err().cloned();
        self.tab.take();
        self.network.take();
        self.parser.take();
        self.css.take();
        for join in self.joins.drain(..) {
            if let Err(error) = join_owned(join, deadline, "dispatcher") {
                failure.get_or_insert(error);
            }
        }
        loop {
            match self
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    failure.get_or_insert_with(|| "event channel remained connected".into());
                    break;
                }
            }
        }
        let server = self.server.finish(deadline);
        if let Err(error) = &server {
            failure.get_or_insert(error.clone());
        }
        match failure {
            Some(error) => Err(error),
            None => Ok((server?, routed?)),
        }
    }
}

#[cfg(feature = "conformance-observation")]
impl Drop for Workers {
    fn drop(&mut self) {
        if !self.joins.is_empty() || self.server.thread.is_some() {
            let _ = self.cleanup(Instant::now() + Duration::from_secs(15));
        }
    }
}

#[cfg(feature = "conformance-observation")]
#[derive(Clone, Copy)]
struct Oracle {
    color: (u8, u8, u8, u8),
    background: (u8, u8, u8, u8),
    sheets: usize,
    css_diagnostics: bool,
    html_diagnostics: bool,
    fixed_box: bool,
}

#[cfg(feature = "conformance-observation")]
impl Oracle {
    fn plain(sheets: usize) -> Self {
        Self {
            color: (0, 0, 0, 255),
            background: (0, 0, 0, 0),
            sheets,
            css_diagnostics: false,
            html_diagnostics: false,
            fixed_box: false,
        }
    }
    fn colored(sheets: usize, color: (u8, u8, u8, u8), background: (u8, u8, u8, u8)) -> Self {
        Self {
            color,
            background,
            sheets,
            css_diagnostics: false,
            html_diagnostics: false,
            fixed_box: true,
        }
    }
}

#[cfg(feature = "conformance-observation")]
fn find_layout(
    node: layout::RetainedBoxView<'_>,
    id: html::internal::Id,
) -> Option<layout::Rectangle> {
    if node.direct_node_id() == Some(id) {
        return node.border_box();
    }
    node.children().find_map(|child| find_layout(child, id))
}

#[cfg(feature = "conformance-observation")]
fn find_background(
    node: &gfx::paint::PaintNode,
    id: html::internal::Id,
) -> Option<gfx::paint::PaintBackground> {
    for primitive in node.primitives().iter().chain(node.post_primitives()) {
        if let gfx::paint::PaintPrimitive::Background(bg) = primitive
            && bg.source.node_id == id
        {
            return Some(*bg);
        }
    }
    node.children()
        .iter()
        .find_map(|child| find_background(child, id))
}

#[cfg(feature = "conformance-observation")]
fn find_text<'a>(
    node: &'a gfx::paint::PaintNode,
    expected: &str,
) -> Option<&'a gfx::paint::PaintText> {
    for primitive in node.primitives().iter().chain(node.post_primitives()) {
        if let gfx::paint::PaintPrimitive::Text(text) = primitive
            && text.text == expected
        {
            return Some(text);
        }
    }
    node.children()
        .iter()
        .find_map(|child| find_text(child, expected))
}

#[cfg(feature = "conformance-observation")]
fn output_has_text(shape: &egui::epaint::Shape, expected: &str) -> bool {
    match shape {
        egui::epaint::Shape::Text(text) => text.galley.text().contains(expected),
        egui::epaint::Shape::Vec(children) => children
            .iter()
            .any(|child| output_has_text(child, expected)),
        _ => false,
    }
}

#[cfg(feature = "conformance-observation")]
fn count_tag(node: &html::Node, name: &str) -> usize {
    match node {
        html::Node::Document { children, .. } => {
            children.iter().map(|child| count_tag(child, name)).sum()
        }
        html::Node::Element { element } => {
            usize::from(element.name() == name)
                + element
                    .children()
                    .iter()
                    .map(|child| count_tag(child, name))
                    .sum::<usize>()
        }
        _ => 0,
    }
}

#[cfg(feature = "conformance-observation")]
fn find_node(node: &html::Node, id: html::internal::Id) -> Option<&html::Node> {
    if node.id() == id {
        return Some(node);
    }
    node.children()?
        .iter()
        .find_map(|child| find_node(child, id))
}

fn frame_input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(640.0, 480.0),
        )),
        ..Default::default()
    }
}

#[cfg(feature = "conformance-observation")]
fn completed_without_css() -> Tab {
    completed_document("<!doctype html><div id=target style='width:40px;height:12px'></div>")
}

fn completed_document(markup: &str) -> Tab {
    let (mut tab, _commands) = super::support::addressing_tab(markup);
    let completion = bus::HtmlParseCompletion {
        handle: tab.dom_handle.expect("committed handle"),
        version: tab.dom_version,
        document_mode: tab.page.document_mode.expect("committed mode"),
    };
    super::support::complete_document_body(&mut tab);
    tab.on_core_event(CoreEvent::HtmlParseFinished {
        diagnostics: Some(super::support::finalized_parser_diagnostics()),
        decode_report: Some(html::internal::HtmlDecodeReport {
            eof_processed: true,
            replacements: Default::default(),
        }),
        tab_id: tab.tab_id,
        request_id: tab.active_document_request_id().expect("admitted fixture"),
        result: Ok(completion),
    })
    .expect("completed parser");
    tab
}

#[cfg(feature = "conformance-observation")]
fn dependency_artifact(
    source: &str,
    limits: &css::StyleResolutionLimits,
    mode: html::DocumentMode,
) -> css::StyleDependencyArtifact {
    let parsed = css::parse_stylesheet_with_options(source, &css::ParseOptions::stylesheet());
    let input = css::StylesheetCollectionInput::author(
        css::StylesheetSourceId::in_memory_generation_index(1),
        css::StylesheetOrder::new(0),
        &parsed,
        css::StylesheetConditionInput::None,
    );
    let collection =
        css::RuleCollection::try_new(&[input], limits).expect("controlled rule collection");
    css::StyleDependencyArtifact::from_rule_collection(
        &collection,
        css::SelectorMatchingEnvironment::new(mode),
        limits,
    )
}

#[cfg(feature = "conformance-observation")]
#[expect(
    clippy::too_many_arguments,
    reason = "fixed 15-case local fixture surface"
)]
fn run_fixture(
    name: &str,
    html: &str,
    css_routes: &[(&str, u16, &str)],
    start: &str,
    document_path: &str,
    redirect: bool,
    held: Option<&'static str>,
    release_after: Option<&str>,
    oracle: Oracle,
) -> (String, Vec<String>, Vec<String>) {
    run_fixture_with_partition(
        name,
        html,
        css_routes,
        start,
        document_path,
        redirect,
        held,
        release_after,
        oracle,
        false,
    )
}

#[cfg(feature = "conformance-observation")]
#[expect(
    clippy::too_many_arguments,
    reason = "adds one controlled partition mode to the fixed fixture surface"
)]
fn run_fixture_with_partition(
    name: &str,
    html: &str,
    css_routes: &[(&str, u16, &str)],
    start: &str,
    document_path: &str,
    redirect: bool,
    held: Option<&'static str>,
    release_after: Option<&str>,
    oracle: Oracle,
    partitioned: bool,
) -> (String, Vec<String>, Vec<String>) {
    let mut routes = BTreeMap::new();
    routes.insert(
        document_path.to_owned(),
        response(200, "text/html; charset=utf-8", html.as_bytes(), None),
    );
    if redirect {
        routes.insert(
            start.to_owned(),
            response(302, "text/html", b"redirect", Some(document_path)),
        );
    }
    for (path, status, body) in css_routes {
        routes.insert(
            (*path).to_owned(),
            response(*status, "text/css; charset=utf-8", body.as_bytes(), None),
        );
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    let server = Loopback::new(routes, held, partitioned, deadline);
    let mut workers = Workers::new(server, start);
    let completion = workers.settle(held, release_after, deadline);
    let tab = workers.tab.as_mut().unwrap();
    if name == "limited-targeted" {
        // The default CSS input bound exceeds AJ7's accepted body bound. A
        // narrowed parser limit injects the genuine CSS-owned limited outcome
        // at the existing Browser install boundary after actual worker fetch.
        let slot = tab
            .page
            .stylesheet_slot_id_at(1)
            .expect("limited external slot");
        let response = tab
            .page
            .stylesheet_fetch_result(slot)
            .expect("actual fetch result")
            .response()
            .response()
            .expect("accepted response")
            .clone();
        let mut options = css::ParseOptions::stylesheet();
        options.limits.max_stylesheet_input_bytes = 5;
        let limited = css::parse_stylesheet_with_options(
            "#target{color:#ff0000;background-color:#ff0000}",
            &options,
        );
        assert_eq!(
            limited.completion(),
            css::StylesheetParseCompletion::ResourceLimited
        );
        assert!(tab.page.apply_css_parse(slot, limited, &response).is_some());
    }
    let ctx = egui::Context::default();
    let frame = tab
        .render_observed_frame(&ctx, frame_input())
        .expect("settled production frame");
    let assembly = frame.assembly().expect("current assembled frame");
    let document = assembly.parsed_document();
    assert_eq!(
        document.phase(),
        super::super::ParsedDocumentPhase::Parsed,
        "{name}"
    );
    assert_eq!(
        document.tree_scope(),
        super::super::ParsedTreeScope::Final,
        "{name}"
    );
    assert_eq!(
        assembly.stylesheets().entries().len(),
        oracle.sheets,
        "{name}"
    );
    let entries: Vec<_> = assembly.stylesheets().entries().collect();
    for (order, entry) in entries.iter().enumerate() {
        assert_eq!(entry.order(), order, "{name} source order");
    }
    match name {
        "one-failed" | "all-failed" => {
            let failed = if name == "one-failed" {
                &entries[..1]
            } else {
                &entries[..]
            };
            for entry in failed {
                assert_eq!(entry.state(), "failed", "{name} failed slot");
                assert!(matches!(
                    entry.fetch().and_then(|f| f.result()).map(|r| r.outcome()),
                    Some(crate::stylesheet_fetch::StylesheetFetchOutcome::Rejected(
                        crate::stylesheet_fetch::StylesheetResponseRejection::HttpStatus(404)
                    ))
                ));
                assert!(entry.parse().is_none(), "{name} no fabricated CSS parse");
                assert!(
                    entry.installation().is_none(),
                    "{name} no fabricated installation"
                );
                assert_eq!(entry.participation(), "unavailable-or-incomplete");
            }
            if name == "one-failed" {
                assert_eq!(entries[1].state(), "available");
                assert_eq!(entries[1].participation(), "eligible-static-input");
            }
        }
        "empty-success" => {
            let entry = &entries[0];
            assert_eq!(entry.state(), "available");
            assert!(matches!(
                entry.fetch().and_then(|f| f.result()).map(|r| r.outcome()),
                Some(crate::stylesheet_fetch::StylesheetFetchOutcome::Ready)
            ));
            assert_eq!(
                entry.parse_availability(),
                Some(css::StylesheetParseCompletion::Complete)
            );
            assert!(
                entry
                    .parse()
                    .expect("successful empty parse")
                    .stylesheet
                    .rules
                    .is_empty()
            );
            assert!(matches!(entry.installation(), Some(Ok(()))));
            assert!(matches!(
                entry.runtime_receipt(),
                Some(crate::document_style::CssRuntimeReceipt::Done)
            ));
            assert_eq!(entry.participation(), "eligible-static-input");
        }
        "mixed-reverse" => {
            assert_eq!(
                entries
                    .iter()
                    .map(|e| e.participation())
                    .collect::<Vec<_>>(),
                ["eligible-static-input"; 3]
            );
            assert_eq!(
                entries.iter().map(|e| e.state()).collect::<Vec<_>>(),
                ["available"; 3]
            );
        }
        "redirect" => {
            let address = assembly.addressing().expect("redirect addressing");
            assert_eq!(address.document_url().path(), "/final/doc.html");
            assert_eq!(address.fallback_base().path(), "/final/doc.html");
            assert_eq!(address.active_base().path(), "/final/doc.html");
            let response = assembly
                .document_response()
                .expect("accepted redirect response");
            assert!(response.requested_url().ends_with("/start"));
            assert_eq!(
                response
                    .response_url()
                    .expect("final URL")
                    .as_ref()
                    .expect("valid final URL")
                    .url
                    .path(),
                "/final/doc.html"
            );
            assert!(entries[0].fetch().and_then(|f| f.request()).is_some());
        }
        "base" => {
            let address = assembly.addressing().expect("base addressing");
            assert_eq!(address.document_url().path(), "/doc");
            assert_eq!(address.fallback_base().path(), "/doc");
            assert_eq!(address.active_base().path(), "/assets/");
            assert_eq!(
                address.selected_base().expect("selected base").url().path(),
                "/assets/"
            );
            assert!(entries[0].fetch().and_then(|f| f.request()).is_some());
        }
        "script-inert" => {
            assert_eq!(
                count_tag(frame.document(), "script"),
                2,
                "separate inline and external scripts parsed into DOM"
            );
            assert_eq!(
                count_tag(frame.document(), "p"),
                1,
                "script did not mutate DOM"
            );
            let target = super::support::element_id(frame.document(), "target");
            assert_eq!(
                find_node(frame.document(), target).unwrap().attr("style"),
                None
            );
            assert_eq!(
                assembly
                    .addressing()
                    .expect("committed address references")
                    .html_references()
                    .iter()
                    .filter(|reference| reference.kind() == addressing::ResourceKind::Script)
                    .count(),
                1,
                "external script is observable without becoming a fetch"
            );
        }
        "inactive-deferred" => {
            assert_eq!(entries.len(), 7);
            for entry in &entries[..3] {
                assert_eq!(entry.state(), "not-requested", "inactive external sheet");
                assert!(entry.fetch().and_then(|f| f.result()).is_none());
                assert_eq!(entry.participation(), "host-inactive");
            }
            assert_eq!(entries[3].state(), "available");
            assert!(entries[3].media_deferred());
            assert_eq!(entries[3].participation(), "media-deferred");
            assert!(entries[4].media_deferred());
            assert_eq!(entries[4].participation(), "media-deferred");
            assert_eq!(
                entries[5].state(),
                "available",
                "named inline parse is retained"
            );
            assert_eq!(entries[5].participation(), "host-inactive");
            assert_eq!(entries[6].participation(), "eligible-static-input");
        }
        "limited-targeted" => {
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].participation(), "eligible-static-input");
            assert_eq!(entries[1].state(), "available");
            assert_eq!(
                entries[1].parse_availability(),
                Some(css::StylesheetParseCompletion::ResourceLimited)
            );
            assert_eq!(entries[1].participation(), "unavailable-or-incomplete");
            assert!(matches!(entries[1].installation(), Some(Ok(()))));
        }
        _ => {}
    }
    let target = super::support::element_id(frame.document(), "target");
    let selector_index = css::SelectorDomIndex::try_from_document(frame.document())
        .expect("test-only selector identity mapping");
    let selector_id = selector_index
        .element_for_node_id(target)
        .expect("target selector identity");
    let resolved = assembly
        .resolved_style()
        .get(selector_id)
        .expect("target retained resolved style")
        .style();
    let color_source = resolved
        .get(css::CascadePropertyId::Color)
        .expect("total resolved color")
        .source();
    let background_source = resolved
        .get(css::CascadePropertyId::BackgroundColor)
        .expect("total resolved background")
        .source();
    let style = frame
        .element_styles()
        .iter()
        .find(|entry| entry.node_id() == target)
        .expect("target computed style")
        .style();
    assert_eq!(style.color(), oracle.color, "{name} computed color");
    assert_eq!(
        style.background_color(),
        oracle.background,
        "{name} computed background"
    );
    if name == "no-author" || name == "no-author-text" {
        assert_eq!(style.display(), css::Display::Block, "UA p display");
        assert!(assembly.stylesheets().entries().next().is_none());
        assert!(
            matches!(
                resolved
                    .get(css::CascadePropertyId::Display)
                    .unwrap()
                    .source(),
                css::ResolvedValueSource::Winner(winner)
                    if matches!(winner.source, css::CascadeDeclarationSource::Stylesheet(source)
                        if source.source_id() == css::StylesheetSourceId::built_in_user_agent())
            ),
            "UA display winner"
        );
    }
    if name == "no-author-text" {
        let text = find_text(assembly.paint().tree().root(), "x")
            .expect("UA/default text reaches retained paint");
        assert_eq!(
            text.source.node_id, target,
            "text paint comes from target layout box"
        );
        assert_eq!(
            (text.color.r, text.color.g, text.color.b, text.color.a),
            (0, 0, 0, 255)
        );
        assert!(
            assembly
                .output()
                .shapes
                .iter()
                .any(|shape| output_has_text(&shape.shape, "x")),
            "accepted egui output contains actual document text shape"
        );
    }
    if name == "inline" {
        assert!(matches!(color_source, css::ResolvedValueSource::Inherited));
        assert!(
            matches!(background_source, css::ResolvedValueSource::Winner(winner)
            if matches!(winner.source, css::CascadeDeclarationSource::Stylesheet(_)))
        );
        let parent = super::support::element_id(frame.document(), "parent");
        let parent_style = frame
            .element_styles()
            .iter()
            .find(|entry| entry.node_id() == parent)
            .expect("parent computed style")
            .style();
        assert_eq!(parent_style.color(), oracle.color, "authored parent color");
        assert_eq!(
            style.color(),
            parent_style.color(),
            "inherited target color"
        );
    }
    if name == "attribute" {
        for source in [color_source, background_source] {
            assert!(
                matches!(source, css::ResolvedValueSource::Winner(winner)
                if matches!(winner.source, css::CascadeDeclarationSource::InlineStyle(_))),
                "style attribute wins supported author property"
            );
        }
    }
    if name == "mixed-reverse" {
        let later_source = entries[2].css_coordinates().unwrap().1;
        for source in [color_source, background_source] {
            assert!(
                matches!(source, css::ResolvedValueSource::Winner(winner)
                if matches!(winner.source, css::CascadeDeclarationSource::Stylesheet(sheet)
                    if sheet.source_id() == later_source)),
                "later document-order sheet wins regardless of completion order"
            );
        }
    }
    let rect = find_layout(assembly.layout().root(), target).expect("target retained layout box");
    assert!(
        rect.x.is_finite()
            && rect.y.is_finite()
            && rect.width.is_finite()
            && rect.height.is_finite()
    );
    if oracle.fixed_box {
        assert!(
            (rect.width - 40.0).abs() <= 0.1,
            "{name} layout width {}",
            rect.width
        );
        assert!(
            (rect.height - 12.0).abs() <= 0.1,
            "{name} layout height {}",
            rect.height
        );
    }
    if oracle.background.3 > 0 {
        let bg = find_background(assembly.paint().tree().root(), target)
            .expect("target retained paint background");
        assert_eq!(
            (bg.color.r, bg.color.g, bg.color.b, bg.color.a),
            oracle.background,
            "{name} actual paint"
        );
        assert!(bg.rect.approx_eq(rect, 0.1), "{name} paint rectangle");
        let output_fills = assembly
            .output()
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Rect(rect) = &shape.shape {
                    (rect.fill.to_array() == [bg.color.r, bg.color.g, bg.color.b, bg.color.a]
                        && (rect.rect.min.x - bg.rect.x).abs() <= 0.1
                        && (rect.rect.min.y - bg.rect.y).abs() <= 0.1
                        && (rect.rect.width() - bg.rect.width).abs() <= 0.1
                        && (rect.rect.height() - bg.rect.height).abs() <= 0.1)
                        .then_some(rect)
                } else {
                    None
                }
            })
            .count();
        assert_eq!(
            output_fills, 1,
            "{name} actual egui fill with matching rectangle and color"
        );
    } else {
        assert!(
            find_background(assembly.paint().tree().root(), target).is_none(),
            "{name} fabricated paint contribution"
        );
        assert!(
            !assembly.output().shapes.is_empty(),
            "{name} accepted output"
        );
    }
    let css_count: usize = assembly
        .stylesheets()
        .entries()
        .filter_map(|e| e.parse())
        .map(|p| p.diagnostics.len())
        .sum();
    if oracle.css_diagnostics {
        assert!(css_count > 0, "{name} genuine CSS diagnostics");
        assert!(
            entries
                .iter()
                .any(|entry| entry.parse().is_some_and(|parse| parse.completion()
                    == css::StylesheetParseCompletion::Complete
                    && parse.diagnostics.iter().any(|diagnostic| diagnostic.kind
                        == css::DiagnosticKind::UnexpectedToken
                        && diagnostic.severity == css::DiagnosticSeverity::Warning)))
        );
    }
    if oracle.html_diagnostics {
        let report = document
            .parser_diagnostics()
            .expect("terminal parser report");
        assert!(report.total() > 0, "{name} genuine HTML diagnostics");
        assert_eq!(
            report.completion(),
            html::internal::ParserInputCompletion::Finalized
        );
        assert!(report.counts_exact());
        assert!(report.events().iter().any(|event| matches!(event.code,
            html::internal::ParseErrorCode::TreeConstruction(
                html::internal::TreeConstructionParseErrorCode::ParagraphEndTagWithoutParagraphInButtonScope
            ))), "expected recoverable paragraph end-tag diagnostic");
        let body =
            super::support::find_dom_element(frame.document(), "body").expect("repaired body");
        let children = body.children().expect("body children");
        assert!(
            children
                .windows(2)
                .any(|pair| matches!((&pair[0], &pair[1]),
            (html::Node::Element { element: paragraph }, html::Node::Element { element: target })
                if paragraph.name() == "p" && paragraph.children().is_empty()
                    && target.name() == "div" && target.attributes().iter().any(|attr|
                        attr.local_name() == "id" && attr.value() == "target"))),
            "stray </p> creates a repaired empty paragraph before target"
        );
    }
    assert_eq!(
        assembly.computed_style().entries().len(),
        assembly.resolved_style().entries().len()
    );
    let snapshot = assembly.snapshot().expect("bounded assembly snapshot");
    assert!(snapshot.len() <= 16 * 1024, "{name} bounded snapshot");
    assert!(
        !snapshot.contains(&workers.server.address.port().to_string()),
        "{name} redacted port"
    );
    assert_eq!(
        snapshot.lines().last(),
        Some(
            "omitted: sheets=0 css-diagnostics=0 css-producer-omitted-sheets=0 computed=0 layout=0 paint=0 output-fills=0 layout-lower-bound=false paint-lower-bound=false paint-background-correlation-lower-bound=false output-lower-bound=false"
        ),
        "{name} fixture evidence omitted or traversal limited: {snapshot}"
    );
    let first_layout_key = frame.layout().key();
    drop(frame);
    let first_stats = tab.page.render_pipeline_debug_snapshot();
    let reused = tab
        .render_observed_frame(&ctx, frame_input())
        .expect("same-page retained frame");
    assert_eq!(
        reused.layout().key(),
        first_layout_key,
        "{name} retained layout identity"
    );
    assert!(reused.assembly().is_ok(), "{name} reused artifacts certify");
    drop(reused);
    let second_stats = tab.page.render_pipeline_debug_snapshot();
    assert_eq!(
        first_stats.style_artifacts.stats.recompute_count,
        second_stats.style_artifacts.stats.recompute_count,
        "{name} style reuse"
    );
    assert_eq!(
        first_stats.layout_artifacts.stats.recompute_count,
        second_stats.layout_artifacts.stats.recompute_count,
        "{name} layout reuse"
    );
    assert_eq!(
        first_stats.paint_artifacts.stats.recompute_count,
        second_stats.paint_artifacts.stats.recompute_count,
        "{name} paint reuse"
    );
    let mut paths = workers
        .cleanup(deadline)
        .expect("all workers and server retired");
    assert!(Instant::now() <= deadline, "{name} overall case deadline");
    paths.sort();
    (snapshot, paths, completion)
}

#[cfg(feature = "conformance-observation")]
fn pass(name: &str) {
    println!("AJ9_CASE_PASS {name}");
}

#[cfg(feature = "conformance-observation")]
fn worker_snapshot(markup: &str) -> String {
    let mut routes = BTreeMap::new();
    routes.insert(
        "/doc".into(),
        response(200, "text/html; charset=utf-8", markup.as_bytes(), None),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let server = Loopback::new(routes, None, false, deadline);
    let mut workers = Workers::new(server, "/doc");
    workers.settle(None, None, deadline);
    let frame = workers
        .tab
        .as_mut()
        .unwrap()
        .render_observed_frame(&egui::Context::default(), frame_input())
        .expect("accepted actual-worker stress frame");
    let snapshot = frame
        .assembly()
        .unwrap()
        .snapshot()
        .expect("bounded stress snapshot");
    drop(frame);
    assert_eq!(workers.cleanup(deadline).unwrap(), ["/doc"]);
    snapshot
}

#[cfg(feature = "conformance-observation")]
fn omission(snapshot: &str, name: &str) -> usize {
    snapshot
        .lines()
        .last()
        .expect("mandatory omission footer")
        .split_whitespace()
        .find_map(|field| {
            field
                .strip_prefix(name)
                .and_then(|value| value.parse().ok())
        })
        .expect("named exact omission count")
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_worker_no_css_inline_and_attribute_matrix() {
    let (a, paths, _) = run_fixture(
        "no-author",
        "<!doctype html><p id=target></p>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::plain(0),
    );
    assert_eq!(paths, ["/doc"]);
    assert_eq!(a, include_str!("fixtures/aj9-no-author.snap"));
    pass("no-author");
    let (_, paths, _) = run_fixture(
        "no-author-text",
        "<!doctype html><p id=target>x</p>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::plain(0),
    );
    assert_eq!(paths, ["/doc"]);
    let (_, paths, _) = run_fixture(
        "inline",
        "<!doctype html><style>#target{background-color:#314253;width:40px;height:12px}.card{background-color:#00ff00}div{background-color:#ff0000}#parent{color:#102030}</style><section id=parent><div id=target class=card></div></section>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(1, (16, 32, 48, 255), (49, 66, 83, 255)),
    );
    assert_eq!(paths, ["/doc"]);
    pass("inline");
    let (_, paths, _) = run_fixture(
        "attribute",
        "<!doctype html><style>#target{color:#aa0000;background-color:#aa0000;width:40px;height:12px}</style><div id=target style='color:#123456;background-color:#355577'></div>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(1, (18, 52, 86, 255), (53, 85, 119, 255)),
    );
    assert_eq!(paths, ["/doc"]);
    pass("attribute");
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_worker_external_mixed_and_reverse_completion() {
    let (_, paths, _) = run_fixture(
        "external-only",
        "<!doctype html><link rel=stylesheet href=a.css><div id=target></div>",
        &[(
            "/a.css",
            200,
            "#target{color:#112233;background-color:#334455;width:40px;height:12px}",
        )],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(1, (17, 34, 51, 255), (51, 68, 85, 255)),
    );
    assert_eq!(paths, ["/a.css", "/doc"]);
    pass("external-only");
    let (_, paths, _) = run_fixture(
        "multiple",
        "<!doctype html><link rel=stylesheet href=a.css><link rel=stylesheet href=b.css><div id=target></div>",
        &[
            (
                "/a.css",
                200,
                "#target{color:#aa0000;background-color:#aa0000;width:40px;height:12px}",
            ),
            (
                "/b.css",
                200,
                "#target{color:#224466;background-color:#446688;width:40px;height:12px}",
            ),
        ],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(2, (34, 68, 102, 255), (68, 102, 136, 255)),
    );
    assert_eq!(paths, ["/a.css", "/b.css", "/doc"]);
    pass("multiple");
    let html = "<!doctype html><link rel=stylesheet href=early.css><style>#target{color:#dd0000;background-color:#dd0000;width:40px;height:12px}</style><link rel=stylesheet href=late.css><div id=target></div>";
    let routes = [
        (
            "/early.css",
            200,
            "#target{color:#aa0000;background-color:#aa0000}",
        ),
        (
            "/late.css",
            200,
            "#target{color:#225588;background-color:#4477aa}",
        ),
    ];
    let oracle = Oracle::colored(3, (34, 85, 136, 255), (68, 119, 170, 255));
    let (late_first, paths, order) = run_fixture(
        "mixed-reverse",
        html,
        &routes,
        "/doc",
        "/doc",
        false,
        Some("/early.css"),
        Some("/late.css"),
        oracle,
    );
    assert_eq!(paths, ["/doc", "/early.css", "/late.css"]);
    assert!(
        order
            .iter()
            .position(|v| v.contains("css:") && v.ends_with("/late.css"))
            < order
                .iter()
                .position(|v| v.contains("css:") && v.ends_with("/early.css"))
    );
    let (early_first, paths, order) = run_fixture(
        "mixed-reverse",
        html,
        &routes,
        "/doc",
        "/doc",
        false,
        Some("/late.css"),
        Some("/early.css"),
        oracle,
    );
    assert_eq!(paths, ["/doc", "/early.css", "/late.css"]);
    assert!(
        order
            .iter()
            .position(|v| v.contains("css:") && v.ends_with("/early.css"))
            < order
                .iter()
                .position(|v| v.contains("css:") && v.ends_with("/late.css"))
    );
    assert_eq!(
        late_first, early_first,
        "semantic snapshot independent of response completion and port"
    );
    assert_eq!(late_first, include_str!("fixtures/aj9-mixed-order.snap"));
    pass("mixed-reverse");
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_worker_failure_and_error_recovery_matrix() {
    let style = "#target{color:#145678;background-color:#316284;width:40px;height:12px}";
    let (a, paths, _) = run_fixture(
        "one-failed",
        &format!(
            "<!doctype html><link rel=stylesheet href=missing.css><style>{style}</style><div id=target></div>"
        ),
        &[(
            "/missing.css",
            404,
            "#target{color:#ff0000!important;background-color:#ff0000!important}",
        )],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(2, (20, 86, 120, 255), (49, 98, 132, 255)),
    );
    assert_eq!(paths, ["/doc", "/missing.css"]);
    assert!(a.contains("state=failed") || a.contains("state=available parse=unavailable"));
    pass("one-failed");
    let (_, paths, _) = run_fixture(
        "all-failed",
        "<!doctype html><link rel=stylesheet href=a.css><link rel=stylesheet href=b.css><p id=target>x</p>",
        &[
            (
                "/a.css",
                404,
                "#target{color:#ff0000;background-color:#ff0000}",
            ),
            (
                "/b.css",
                404,
                "#target{color:#00ff00;background-color:#00ff00}",
            ),
        ],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::plain(2),
    );
    assert_eq!(paths, ["/a.css", "/b.css", "/doc"]);
    pass("all-failed");
    let (_, paths, _) = run_fixture(
        "empty-success",
        "<!doctype html><link rel=stylesheet href=empty.css><p id=target>x</p>",
        &[("/empty.css", 200, "")],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::plain(1),
    );
    assert_eq!(paths, ["/doc", "/empty.css"]);
    pass("empty-success");
    let mut css_oracle = Oracle::colored(1, (24, 40, 56, 255), (51, 85, 119, 255));
    css_oracle.css_diagnostics = true;
    let (snapshot, paths, _) = run_fixture(
        "invalid-css",
        "<!doctype html><link rel=stylesheet href=invalid.css><div id=target></div>",
        &[(
            "/invalid.css",
            200,
            "#target{color:#182838;background-color:#335577;width:40px;height:12px} }",
        )],
        "/doc",
        "/doc",
        false,
        None,
        None,
        css_oracle,
    );
    assert_eq!(paths, ["/doc", "/invalid.css"]);
    assert_eq!(snapshot, include_str!("fixtures/aj9-recovered-errors.snap"));
    pass("invalid-css");
    let malformed = "<!doctype html><style>#target{color:#152b41;background-color:#25496d;width:40px;height:12px}</style><body></p><div id=target></div></body>";
    let mut html_oracle = Oracle::colored(1, (21, 43, 65, 255), (37, 73, 109, 255));
    html_oracle.html_diagnostics = true;
    let (malformed_snapshot, paths, _) = run_fixture(
        "malformed-html",
        malformed,
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        html_oracle,
    );
    assert_eq!(paths, ["/doc"]);
    let (partitioned, paths, chunks) = run_fixture_with_partition(
        "malformed-html",
        malformed,
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        html_oracle,
        true,
    );
    assert_eq!(paths, ["/doc"]);
    assert!(
        chunks
            .iter()
            .filter(|event| event.as_str() == "html-chunk")
            .count()
            >= 2
    );
    assert_eq!(
        malformed_snapshot, partitioned,
        "recovery snapshot across input partitions and fresh ports"
    );
    pass("malformed-html");
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_worker_redirect_base_and_script_matrix() {
    let (_, paths, _) = run_fixture(
        "redirect",
        "<!doctype html><link rel=stylesheet href=style.css><div id=target></div>",
        &[(
            "/final/style.css",
            200,
            "#target{color:#224466;background-color:#335577;width:40px;height:12px}",
        )],
        "/start",
        "/final/doc.html",
        true,
        None,
        None,
        Oracle::colored(1, (34, 68, 102, 255), (51, 85, 119, 255)),
    );
    assert_eq!(paths, ["/final/doc.html", "/final/style.css", "/start"]);
    pass("redirect");
    let (_, paths, _) = run_fixture(
        "base",
        "<!doctype html><base href=/assets/><link rel=stylesheet href=base.css><div id=target></div>",
        &[(
            "/assets/base.css",
            200,
            "#target{color:#336699;background-color:#4477aa;width:40px;height:12px}",
        )],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(1, (51, 102, 153, 255), (68, 119, 170, 255)),
    );
    assert_eq!(paths, ["/assets/base.css", "/doc"]);
    pass("base");
    let (_, paths, _) = run_fixture(
        "script-inert",
        "<!doctype html><p id=target>x</p><script>document.getElementById('target').style.color='red';document.getElementById('target').textContent='executed'</script><script src=/never-execute.js></script>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::plain(0),
    );
    assert_eq!(paths, ["/doc"], "script must not fetch for execution");
    pass("script-inert");
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_snapshot_bounded_redacted_and_ordered() {
    let (first, paths, _) = run_fixture(
        "snapshot-check",
        "<!doctype html><style>#target{color:#234567;background-color:#456789;width:40px;height:12px}</style><div id=target></div>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(1, (35, 69, 103, 255), (69, 103, 137, 255)),
    );
    assert_eq!(paths, ["/doc"]);
    let (second, _, chunks) = run_fixture_with_partition(
        "snapshot-check",
        "<!doctype html><style>#target{color:#234567;background-color:#456789;width:40px;height:12px}</style><div id=target></div>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(1, (35, 69, 103, 255), (69, 103, 137, 255)),
        true,
    );
    assert!(
        chunks
            .iter()
            .filter(|event| event.as_str() == "html-chunk")
            .count()
            >= 2,
        "controlled response writes must cause distinct real HTML worker chunks"
    );
    assert_eq!(first, second, "snapshot varies across loopback ports");
    assert!(first.contains("paint["));
    assert!(first.contains("output-fill["));
    assert!(!first.contains("http://"));

    let sheet_markup = format!(
        "<!doctype html>{}<div id=target></div>",
        "<style></style>".repeat(80)
    );
    let many_sheets = worker_snapshot(&sheet_markup);
    let sheet_rows = many_sheets
        .lines()
        .filter(|line| line.starts_with("sheet["))
        .count();
    assert!(sheet_rows > 0 && sheet_rows <= 64);
    assert_eq!(sheet_rows + omission(&many_sheets, "sheets="), 80);
    assert!(omission(&many_sheets, "sheets=") > 0);
    assert!(many_sheets.len() <= 16 * 1024);
    assert!(many_sheets.contains("final-render: layout=current paint=current output=accepted"));
    assert!(many_sheets.lines().last().unwrap().starts_with("omitted:"));
    assert_eq!(
        many_sheets,
        worker_snapshot(&sheet_markup),
        "sheet/byte bounds stable across ports"
    );

    let rows = format!(
        "<!doctype html><style>div{{background-color:#123456;width:1px;height:1px}}</style>{}",
        "<div></div>".repeat(24)
    );
    let many_rows = worker_snapshot(&rows);
    assert_eq!(
        many_rows
            .lines()
            .filter(|line| line.starts_with("paint["))
            .count(),
        16
    );
    assert!(omission(&many_rows, "paint=") >= 8);
    assert!(omission(&many_rows, "computed=") > 0);
    assert!(omission(&many_rows, "output-fills=") > 0);
    assert!(many_rows.contains("paint-background-correlation-lower-bound=true"));

    let deep = format!("<!doctype html>{}<div id=target></div>", "<div>".repeat(70));
    let deep_snapshot = worker_snapshot(&deep);
    assert!(deep_snapshot.contains("layout-lower-bound=true"));
    assert!(
        deep_snapshot
            .lines()
            .last()
            .unwrap()
            .starts_with("omitted:")
    );

    let wide = format!("<!doctype html>{}", "<div></div>".repeat(1_050));
    let work_snapshot = worker_snapshot(&wide);
    assert!(
        work_snapshot.contains("layout-lower-bound=true"),
        "1,024 visit budget is visible"
    );
    assert!(work_snapshot.contains("computed="));
    assert!(work_snapshot.len() <= 16 * 1024);

    let diagnostic_markup = format!(
        "<!doctype html><style>#target{{color:#123456}}{}</style><div id=target></div>",
        "}".repeat(20)
    );
    let diagnostics = worker_snapshot(&diagnostic_markup);
    assert_eq!(
        diagnostics
            .matches("css-diagnostic=unexpected-token/warning")
            .count(),
        16
    );
    assert_eq!(omission(&diagnostics, "css-diagnostics="), 4);
    assert!(diagnostics.contains("producer-omitted=Some(false)"));

    use super::super::observation::{append, append_optional, finite_geometry, reserve_snapshot};
    use super::super::{AssemblyEvidence, AssemblyObservationError};
    assert_eq!(
        finite_geometry([f32::NAN, 0.0, 0.0, 0.0], AssemblyEvidence::Layout),
        Err(AssemblyObservationError::Inconsistent(
            AssemblyEvidence::Layout
        ))
    );
    assert_eq!(
        finite_geometry([0.0, f32::INFINITY, 0.0, 0.0], AssemblyEvidence::Output),
        Err(AssemblyObservationError::Inconsistent(
            AssemblyEvidence::Output
        ))
    );
    assert_eq!(
        reserve_snapshot(usize::MAX).unwrap_err(),
        AssemblyObservationError::OutputAllocation
    );
    let mut bounded = String::new();
    assert!(!append_optional(&mut bounded, 0, format_args!("row")).unwrap());
    assert_eq!(
        append(&mut bounded, 0, format_args!("mandatory")),
        Err(AssemblyObservationError::OutputLimit)
    );
    assert_eq!(
        append_optional(
            &mut bounded,
            2048,
            format_args!("{:<width$}", "x", width = 1025)
        ),
        Err(AssemblyObservationError::OutputLimit)
    );
    assert!(
        bounded.is_empty(),
        "refused rows leave no false partial evidence"
    );
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_rejects_pending_preview_and_css_runtime_wait() {
    let markup = b"<!doctype html><link rel=stylesheet href=pending.css><p id=target>x</p>";
    let mut routes = BTreeMap::new();
    routes.insert(
        "/doc".into(),
        response(200, "text/html; charset=utf-8", markup, None),
    );
    routes.insert(
        "/pending.css".into(),
        response(
            200,
            "text/css; charset=utf-8",
            b"#target{color:#123456}",
            None,
        ),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    let server = Loopback::new(routes, Some("/pending.css"), false, deadline);
    let mut workers = Workers::new(server, "/doc");
    while workers
        .tab
        .as_ref()
        .unwrap()
        .observe_parsed_document()
        .phase()
        != super::super::ParsedDocumentPhase::Parsed
    {
        workers.route();
        let event = workers
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("real parser completion");
        workers
            .tab
            .as_mut()
            .unwrap()
            .on_core_event(event)
            .expect("parser event");
    }
    assert_eq!(
        workers.tab.as_ref().unwrap().page.stylesheet_slot_count(),
        1
    );
    assert!(
        workers
            .tab
            .as_ref()
            .unwrap()
            .static_stylesheet_observation()
            .unwrap()
            .entries()
            .next()
            .unwrap()
            .state()
            == "pending"
    );
    let ctx = egui::Context::default();
    ctx.begin_pass(frame_input());
    let mut preview_draft = None;
    let preview = workers
        .tab
        .as_mut()
        .unwrap()
        .ui_content_inner(&ctx, Some(&mut preview_draft))
        .expect("preview render");
    let _ = ctx.end_pass();
    assert_eq!(preview, super::super::PageFrameStatus::Rendered);
    assert!(preview_draft.is_some(), "actual preview frame was produced");
    assert!(
        matches!(
            workers
                .tab
                .as_mut()
                .unwrap()
                .render_observed_frame(&ctx, frame_input()),
            Err(FrameObservationError::IncompleteDocument)
        ),
        "preview cannot certify"
    );
    workers.server.release();
    loop {
        workers.route();
        let event = workers
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("CSS network completion");
        let css_network_done = matches!(
            event,
            CoreEvent::NetworkDone {
                kind: ResourceKind::Css,
                ..
            }
        );
        workers
            .tab
            .as_mut()
            .unwrap()
            .on_core_event(event)
            .expect("CSS event");
        if css_network_done {
            break;
        }
    }
    assert!(
        workers
            .tab
            .as_ref()
            .unwrap()
            .static_stylesheet_observation()
            .unwrap()
            .entries()
            .next()
            .unwrap()
            .runtime_progress()
            .is_some(),
        "CSS runtime installation still pending"
    );
    assert!(
        matches!(
            workers
                .tab
                .as_mut()
                .unwrap()
                .render_observed_frame(&ctx, frame_input()),
            Err(FrameObservationError::IncompleteDocument)
        ),
        "runtime wait cannot certify"
    );
    workers.settle(None, None, deadline);
    let frame = workers
        .tab
        .as_mut()
        .unwrap()
        .render_observed_frame(&ctx, frame_input())
        .expect("accepted after CSS runtime");
    assert!(frame.assembly().is_ok());
    drop(frame);
    let paths = workers.cleanup(deadline).expect("pending case cleanup");
    assert_eq!(paths.len(), 2);
    assert!(Instant::now() <= deadline);

    // Stop another actual-worker fixture after network completion but before
    // Browser admits CSS runtime completion. Retirement must route the CSS
    // abort and active request cancellation, then join every owned worker.
    let mut routes = BTreeMap::new();
    routes.insert(
        "/doc".into(),
        response(200, "text/html; charset=utf-8", markup, None),
    );
    routes.insert(
        "/pending.css".into(),
        response(
            200,
            "text/css; charset=utf-8",
            b"#target{color:#123456}",
            None,
        ),
    );
    let early_deadline = Instant::now() + Duration::from_secs(15);
    let server = Loopback::new(routes, Some("/pending.css"), true, early_deadline);
    let mut early = Workers::new(server, "/doc");
    while early
        .tab
        .as_ref()
        .unwrap()
        .observe_parsed_document()
        .phase()
        != super::super::ParsedDocumentPhase::Parsed
    {
        early.route();
        let event = early
            .events
            .recv_timeout(early_deadline.saturating_duration_since(Instant::now()))
            .expect("partitioned HTML worker event");
        if matches!(
            event,
            CoreEvent::NetworkChunk {
                kind: ResourceKind::Html,
                ..
            }
        ) {
            early.server.release_partition();
        }
        early.tab.as_mut().unwrap().on_core_event(event).unwrap();
    }
    early.server.release();
    loop {
        early.route();
        let event = early
            .events
            .recv_timeout(early_deadline.saturating_duration_since(Instant::now()))
            .expect("early CSS worker event");
        let css_network_done = matches!(
            event,
            CoreEvent::NetworkDone {
                kind: ResourceKind::Css,
                ..
            }
        );
        early.tab.as_mut().unwrap().on_core_event(event).unwrap();
        if css_network_done {
            break;
        }
    }
    let active = early
        .tab
        .as_ref()
        .unwrap()
        .active_document_request_id()
        .unwrap();
    let tab_id = early.tab.as_ref().unwrap().tab_id;
    let slot = early
        .tab
        .as_ref()
        .unwrap()
        .static_stylesheet_observation()
        .unwrap()
        .entries()
        .next()
        .unwrap()
        .slot_id();
    assert!(matches!(
        early
            .tab
            .as_ref()
            .unwrap()
            .static_stylesheet_observation()
            .unwrap()
            .entries()
            .next()
            .unwrap()
            .runtime_progress(),
        Some(super::super::CssRuntimeProgress::AwaitingOutcome)
            | Some(super::super::CssRuntimeProgress::ParsedAwaitingDone)
    ));
    let (paths, cleanup) = early
        .cleanup_recorded(early_deadline)
        .expect("early failure path retired workers, channels, handlers and listener");
    assert_eq!(paths.len(), 2);
    assert_eq!(cleanup.aborts, [(tab_id, active, slot)]);
    assert!(cleanup.cancels.contains(&(tab_id, active)));
    println!("AJ9_CLEANUP_PASS cancellation=1 css-abort=1 dispatchers=3 listener=closed");
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_rejects_fatal_stale_and_invalid_artifacts() {
    let mut tab = Tab::new(1);
    assert!(matches!(
        tab.render_observed_frame(&egui::Context::default(), egui::RawInput::default()),
        Err(FrameObservationError::IncompleteDocument)
    ));
    let (mut tab, _commands) = super::support::addressing_tab("<!doctype html><p id=target>x</p>");
    tab.page.reset_for_navigation();
    assert!(matches!(
        tab.render_observed_frame(&egui::Context::default(), egui::RawInput::default()),
        Err(FrameObservationError::InvalidArtifacts)
    ));

    let mut tab = completed_without_css();
    let ctx = egui::Context::default();
    let mut draft = None;
    ctx.begin_pass(frame_input());
    assert_eq!(
        tab.ui_content_inner(&ctx, Some(&mut draft)).unwrap(),
        super::super::PageFrameStatus::Rendered
    );
    let _ = ctx.end_pass();
    let mut draft = draft.expect("actual frame draft");
    assert!(tab.page.accepts_observed_artifacts(&draft));
    draft.style_key.style_input_generation += 1;
    assert!(
        !tab.page.accepts_observed_artifacts(&draft),
        "stale computed-style key"
    );
    draft.style_key.style_input_generation -= 1;
    draft.layout_viewport_width += 32.0;
    assert!(
        !tab.page.accepts_observed_artifacts(&draft),
        "independently mismatched retained layout viewport identity"
    );
    draft.layout_viewport_width -= 32.0;
    draft.paint_key.paint_input_generation += 1;
    assert!(
        !tab.page.accepts_observed_artifacts(&draft),
        "stale paint key"
    );
    draft.paint_key.paint_input_generation -= 1;
    assert!(tab.page.accepts_observed_artifacts(&draft));
    let mut quirks_tab = completed_document("<div id=target></div>");
    assert_eq!(
        quirks_tab.page.document_mode,
        Some(html::DocumentMode::Quirks)
    );
    let quirks_frame = quirks_tab
        .render_observed_frame(&ctx, frame_input())
        .unwrap();
    let quirks_assembly = quirks_frame.assembly().unwrap();
    tab.page.replace_style_artifacts_for_tests(
        quirks_assembly.resolved_style().clone(),
        quirks_assembly.computed_style().clone(),
    );
    assert!(
        !tab.page.accepts_observed_artifacts(&draft),
        "retained CSS matching environment rejects with otherwise current key"
    );
    drop(quirks_frame);
    let other = completed_without_css();
    assert!(
        !other.page.accepts_observed_artifacts(&draft),
        "foreign document identity"
    );
    tab.page.clear_style_cache_for_tests();
    assert!(
        !tab.page.accepts_observed_artifacts(&draft),
        "missing retained computed style"
    );

    let mut tab = completed_without_css();
    assert_eq!(
        tab.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::SettledInputsOnly
    );
    let old = std::mem::take(&mut tab.document_load);
    tab.document_load.response = old.response;
    tab.document_load.encoding_decision = old.encoding_decision;
    tab.document_load.decode_report = old.decode_report;
    tab.document_load.diagnostics = old.diagnostics;
    tab.document_load.bytes_received = old.bytes_received;
    tab.document_load.body_completion = old.body_completion;
    tab.document_load.parse_status = old.parse_status;
    assert_eq!(tab.active_document_request_id(), None);
    assert!(tab.page.dom.is_some());
    assert_eq!(
        tab.static_input_settlement().unwrap(),
        super::super::load_observation::StaticInputSettlement::SettledInputsOnly
    );
    assert!(
        matches!(
            tab.render_observed_frame(&ctx, frame_input()),
            Err(FrameObservationError::IncompleteDocument)
        ),
        "settled-looking evidence without an active request cannot certify"
    );

    let mut tab = completed_without_css();
    assert!(tab.render_observed_frame(&ctx, frame_input()).is_ok());
    let (sender, _commands) = mpsc::channel();
    tab.set_bus_sender(sender);
    tab.navigate_to_new("https://example.com/aj9-next".into())
        .unwrap();
    assert!(
        tab.render_observed_frame(&ctx, frame_input()).is_ok(),
        "pending non-replacing navigation preserves current page"
    );
    super::support::admit_pending(&mut tab);
    assert!(
        matches!(
            tab.render_observed_frame(&ctx, frame_input()),
            Err(FrameObservationError::IncompleteDocument)
        ),
        "new admitted request cannot certify old page"
    );

    let mut tab = completed_without_css();
    tab.page.reset_for_navigation();
    assert!(matches!(
        tab.render_observed_frame(&ctx, frame_input()),
        Err(FrameObservationError::InvalidArtifacts)
    ));

    let (mut tab, _commands) = super::support::addressing_tab("<!doctype html><p id=target>x</p>");
    super::support::complete_document_body(&mut tab);
    tab.on_core_event(CoreEvent::HtmlParseFinished {
        diagnostics: None,
        decode_report: None,
        tab_id: tab.tab_id,
        request_id: tab.active_document_request_id().expect("admitted fixture"),
        result: Err(bus::HtmlParseFailure::InputClosed),
    })
    .expect("fatal parser outcome retained");
    assert!(matches!(
        tab.render_observed_frame(&ctx, frame_input()),
        Err(FrameObservationError::IncompleteDocument)
    ));

    let mut tab = completed_document(
        "<!doctype html><style>#target{color:#123456}</style><div id=target></div>",
    );
    assert!(tab.render_observed_frame(&ctx, frame_input()).is_ok());
    let entry = tab
        .static_stylesheet_observation()
        .unwrap()
        .entries()
        .next()
        .expect("inline slot");
    let fatal = super::super::state::DocumentLoadFailure::StylesheetParserInvariant(
        super::super::state::StylesheetParserInvariantSource::ProspectiveInline {
            owner: entry.owner(),
            slot: entry.slot_id(),
        },
    );
    tab.fail_document(fatal.clone());
    assert_eq!(tab.document_load.failure(), Some(&fatal));
    assert!(
        matches!(
            tab.render_observed_frame(&ctx, frame_input()),
            Err(FrameObservationError::IncompleteDocument)
        ),
        "fatal CSS parser integrity cannot certify"
    );

    let rules = "#target{color:#123456}".repeat(4_097);
    let markup = format!("<!doctype html><style>{rules}</style><div id=target></div>");
    let mut tab = completed_document(&markup);
    assert!(
        matches!(
            tab.render_observed_frame(&ctx, frame_input()),
            Err(FrameObservationError::Style(
                css::ComputedStyleResolutionError::StyleResolution(_)
            ))
        ),
        "typed fatal style resolution error must survive the Browser boundary"
    );
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_discard_followup_and_reuse() {
    let (snapshot, paths, _) = run_fixture(
        "reuse-check",
        "<!doctype html><style>#target{color:#225588;background-color:#4477aa;width:40px;height:12px}</style><div id=target></div>",
        &[],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(1, (34, 85, 136, 255), (68, 119, 170, 255)),
    );
    assert_eq!(paths, ["/doc"]);
    assert!(
        snapshot
            .contains("final-render: layout=current paint=current output=accepted discard=false")
    );
    let frame = egui::FullOutput::default();
    assert!(matches!(
        super::super::observation::validate_frame_output(
            super::super::PageFrameStatus::FollowupRequired,
            true,
            &frame
        ),
        Err(FrameObservationError::FrameNotAccepted)
    ));
    assert!(matches!(
        super::super::observation::validate_frame_output(
            super::super::PageFrameStatus::Rendered,
            true,
            &frame
        ),
        Err(FrameObservationError::FrameNotAccepted)
    ));
    let mut tab = completed_without_css();
    let ctx = egui::Context::default();
    ctx.on_end_pass(
        "AJ9 discarded frame",
        Arc::new(|ctx| ctx.request_discard("discard regression")),
    );
    assert!(matches!(
        tab.render_observed_frame(&ctx, frame_input()),
        Err(FrameObservationError::Discarded)
    ));

    let mut tab = completed_without_css();
    let ctx = egui::Context::default();
    let first = tab
        .render_observed_frame(&ctx, frame_input())
        .expect("first accepted style");
    assert!(matches!(first.assembly().unwrap().dependency_evidence(),
        super::super::StyleDependencyEvidence::Current(artifact)
            if artifact.availability() == css::StyleDependencyAvailability::Complete));
    drop(first);
    let first_stats = tab.page.render_pipeline_debug_snapshot();
    let normal = css::StyleResolutionLimits::default();
    let complete = dependency_artifact(".a { color: red; }", &normal, html::DocumentMode::NoQuirks);
    let constrained = css::StyleResolutionLimits {
        max_selector_dependency_records_per_document: 1,
        ..css::StyleResolutionLimits::default()
    };
    let conservative = dependency_artifact(
        ".a.b { color: red; }",
        &constrained,
        html::DocumentMode::NoQuirks,
    );
    assert_eq!(
        conservative.availability(),
        css::StyleDependencyAvailability::ConservativeUnavailable
    );
    for (artifact, mismatch_key, expected) in [
        (Some(complete), false, "current-complete"),
        (
            Some(conservative),
            false,
            "current-conservative-unavailable",
        ),
        (None, false, "missing"),
        (
            Some(dependency_artifact(
                ".a { color: red; }",
                &normal,
                html::DocumentMode::NoQuirks,
            )),
            true,
            "incompatible-key",
        ),
        (
            Some(dependency_artifact(
                ".a { color: red; }",
                &normal,
                html::DocumentMode::Quirks,
            )),
            false,
            "incompatible-environment",
        ),
    ] {
        tab.page
            .set_style_dependency_evidence_for_tests(artifact, mismatch_key);
        let frame = tab
            .render_observed_frame(&ctx, frame_input())
            .expect("valid current computed style");
        let assembly = frame.assembly().expect("accepted current page");
        assert!(
            assembly
                .snapshot()
                .unwrap()
                .contains(&format!("dependency={expected}"))
        );
        drop(frame);
    }
    let second_stats = tab.page.render_pipeline_debug_snapshot();
    assert_eq!(
        first_stats.style_artifacts.stats.recompute_count,
        second_stats.style_artifacts.stats.recompute_count,
        "dependency metadata variation must not recompute valid current style"
    );
    let conservative = dependency_artifact(
        ".a.b { color: red; }",
        &constrained,
        html::DocumentMode::NoQuirks,
    );
    tab.page
        .set_style_dependency_evidence_for_tests(Some(conservative), false);
    let frame = tab.render_observed_frame(&ctx, frame_input()).unwrap();
    assert!(matches!(frame.assembly().unwrap().dependency_evidence(),
        super::super::StyleDependencyEvidence::Current(artifact)
            if artifact.availability() == css::StyleDependencyAvailability::ConservativeUnavailable));
    let target = super::support::element_id(frame.document(), "target");
    drop(frame);
    tab.page.mark_dom_changed_for_tests(
        crate::page::DomMutationFacts::attribute_transition_for_tests(
            target,
            html::ElementNamespace::Html,
            vec![],
            vec![html::internal::unqualified_attribute("class", "hot")],
        ),
    );
    assert!(
        tab.page
            .last_style_invalidation_decision_debug_snapshot()
            .expect("CSS-owned mutation decision")
            .contains("reason: missing-or-incompatible-dependencies"),
        "current conservative metadata must force safe full invalidation on later relevant mutation"
    );
    let repaired = tab.render_observed_frame(&ctx, frame_input()).unwrap();
    assert!(repaired.assembly().is_ok());
    drop(repaired);
    assert!(
        tab.page
            .render_pipeline_debug_snapshot()
            .style_artifacts
            .stats
            .recompute_count
            > second_stats.style_artifacts.stats.recompute_count,
        "subsequent relevant mutation must actually recompute style"
    );
}

#[cfg(feature = "conformance-observation")]
#[test]
fn aj9_exact_limited_excluded_deferred_are_noncontributing() {
    let html = "<!doctype html><link rel=stylesheet disabled href=disabled.css><link rel='alternate stylesheet' href=alternate.css><link rel=stylesheet title=theme href=named.css><link rel=stylesheet media=screen href=deferred.css><style media=all>#target{color:#ff0000}</style><style title=theme>#target{color:#ff0000}</style><style>#target{color:#153759;background-color:#315375;width:40px;height:12px}</style><div id=target></div>";
    let (_, paths, _) = run_fixture(
        "inactive-deferred",
        html,
        &[("/deferred.css", 200, "#target{color:#ff0000}")],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(7, (21, 55, 89, 255), (49, 83, 117, 255)),
    );
    assert_eq!(paths, ["/deferred.css", "/doc"]);
    // Supplemental limited-parse invariant: the actual worker's fetched parse
    // is replaced at the existing test-only install boundary with a genuine
    // CSS ResourceLimited result. This does not supply the named L3 fixture.
    let (_, limited_paths, _) = run_fixture(
        "limited-targeted",
        "<!doctype html><style>#target{color:#153759;background-color:#315375;width:40px;height:12px}</style><link rel=stylesheet href=limited.css><div id=target></div>",
        &[(
            "/limited.css",
            200,
            "#target{color:#ff0000;background-color:#ff0000}",
        )],
        "/doc",
        "/doc",
        false,
        None,
        None,
        Oracle::colored(2, (21, 55, 89, 255), (49, 83, 117, 255)),
    );
    assert_eq!(limited_paths, ["/doc", "/limited.css"]);
    pass("inactive-deferred");
}

#[cfg(feature = "conformance-observation")]
pub(super) fn exercise_pointer_activated_form_submission() {
    use super::support::element_id;
    use crate::form_controls::{TextEditCommand, TextEditError};

    let deadline = Instant::now() + Duration::from_secs(15);
    let initial = b"<!doctype html><form action='/result?old=yes#done'>
        <input id=query name=q><input id=submit type=submit value=Search></form>";
    let replacement = b"<!doctype html><form>
        <input id=query name=q value='server default'><input id=submit type=submit value=Again></form>";
    let routes = BTreeMap::from([
        ("/page".into(), response(200, "text/html", initial, None)),
        (
            "/result?q=hello+world".into(),
            response(200, "text/html", replacement, None),
        ),
    ]);
    let server = Loopback::new(routes, None, false, deadline);
    let mut workers = Workers::new(server, "/page");
    workers.settle(None, None, deadline);

    let ctx = egui::Context::default();
    let tab = workers.tab.as_mut().unwrap();
    let document = tab.page.dom.as_deref().unwrap();
    let query = element_id(document, "query");
    let old_target = tab.text_edit_target(query).unwrap();
    let first = tab.active_document_request_id();
    let domain = tab.retained_identity_domain();
    assert_eq!(
        tab.edit_text_control(old_target, TextEditCommand::Insert("hello world")),
        Ok(true)
    );

    let frame = tab.render_observed_frame(&ctx, frame_input()).unwrap();
    let pos = frame
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Search" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("submit button label was painted");
    drop(frame);
    let mut clicked = frame_input();
    clicked.events.push(egui::Event::PointerMoved(pos));
    clicked
        .events
        .extend([true, false].map(|pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }));
    ctx.begin_pass(clicked);
    tab.ui_content(&ctx).unwrap();
    let _ = ctx.end_pass();
    assert!(tab.navigation_pending(), "{tab:?}");
    assert_eq!(tab.active_document_request_id(), first);
    assert_eq!(tab.retained_identity_domain(), domain);
    assert_eq!(
        tab.document_input.input_values.get(query),
        Some("hello world")
    );

    workers.route();
    let start = workers
        .events
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .unwrap();
    assert!(matches!(&start, CoreEvent::NetworkStart {
        kind: ResourceKind::Html,
        response,
        ..
    } if response.resource_kind() == addressing::ResourceKind::FormAction
        && response.requested_url().ends_with("/result?q=hello+world#done")));
    let tab = workers.tab.as_mut().unwrap();
    tab.on_core_event(start).unwrap();
    assert!(tab.page.dom.is_none());
    assert_eq!(tab.retained_identity_domain(), domain);
    assert!(tab.page.retained_layout_artifact().is_none());
    workers.settle(None, None, deadline);

    let tab = workers.tab.as_mut().unwrap();
    assert_ne!(tab.active_document_request_id(), first);
    let url = tab.page.document_url().unwrap();
    assert_eq!(url.path(), "/result");
    assert_eq!(url.query(), Some("q=hello+world"));
    assert_eq!(tab.history.len(), 2);
    assert_eq!(tab.retained_identity_domain(), domain + 1);
    let replacement_query = element_id(tab.page.dom.as_deref().unwrap(), "query");
    assert_eq!(
        replacement_query, query,
        "parser node IDs can repeat across documents"
    );
    assert_eq!(
        tab.document_input.input_values.get(replacement_query),
        Some("server default")
    );
    assert_eq!(tab.document_input.interaction.focused_node_id, None);
    assert_eq!(
        tab.edit_text_control(old_target, TextEditCommand::Insert("stale")),
        Err(TextEditError::StaleTarget)
    );
    assert!(tab.render_observed_frame(&ctx, frame_input()).is_ok());
    assert_eq!(
        workers.cleanup(deadline).unwrap(),
        ["/page", "/result?q=hello+world"],
    );
}
