//! AJ9 optimized loopback qualification through production workers and rendering.
//! Expected rejection is handled through Result under panic=abort.
use browser::Tab;
use browser::tab::{CompletedPageFrame, FrameObservationError, ParsedDocumentPhase};
use bus::{CoreCommand, CoreEvent};
use std::{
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

type Probe<T = ()> = Result<T, String>;
fn require(ok: bool, message: &str) -> Probe {
    if ok { Ok(()) } else { Err(message.into()) }
}
const PAGE: &str = "<!doctype html><style>#target{color:#aa0000;background-color:#aa0000;width:40px;height:12px}</style><link rel=stylesheet href=ok.css><link rel=stylesheet href=fail.css><div id=target></div>";
const CSS: &str = "#target{color:#225588;background-color:#4477aa}";

fn join_owned<T>(join: JoinHandle<T>, deadline: Instant, owner: &str) -> Probe<T> {
    while !join.is_finished() {
        require(Instant::now() < deadline, &format!("{owner} join deadline"))?;
        thread::park_timeout(Duration::from_millis(10));
    }
    join.join().map_err(|_| format!("{owner} panic"))
}

struct Server {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    gate: Arc<(Mutex<bool>, Condvar)>,
    worker: Option<JoinHandle<Probe<Vec<String>>>>,
}
impl Server {
    fn new(hold_css: bool, deadline: Instant) -> Probe<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let gate = Arc::new((Mutex::new(!hold_css), Condvar::new()));
        let stopping = stop.clone();
        let release = gate.clone();
        let worker = thread::spawn(move || {
            let mut connections: Vec<JoinHandle<Probe<String>>> = Vec::new();
            let mut failure = None;
            loop {
                let (stream, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if stopping.load(Ordering::Acquire) {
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
                if stopping.load(Ordering::Acquire) {
                    break;
                }
                if connections.len() >= 16 {
                    failure = Some("connection bound".into());
                    break;
                }
                let gate = release.clone();
                connections.push(thread::spawn(move || handle_connection(stream, gate)));
            }
            let mut paths = Vec::new();
            for connection in connections {
                match join_owned(connection, deadline, "connection") {
                    Ok(Ok(path)) => paths.push(path),
                    Ok(Err(error)) | Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
            failure.map_or(Ok(paths), Err)
        });
        Ok(Self {
            address,
            stop,
            gate,
            worker: Some(worker),
        })
    }
    fn url(&self) -> String {
        format!("http://{}/doc", self.address)
    }
    fn release(&self) {
        let (lock, condvar) = &*self.gate;
        if let Ok(mut open) = lock.lock() {
            *open = true;
            condvar.notify_all();
        }
    }
    fn shutdown(&mut self, deadline: Instant) -> Probe<Vec<String>> {
        self.release();
        self.stop.store(true, Ordering::Release);
        let worker = self.worker.take().ok_or("server already retired")?;
        worker.thread().unpark();
        let paths = join_owned(worker, deadline, "server")??;
        match TcpStream::connect_timeout(&self.address, Duration::from_millis(100)) {
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {}
            Ok(_) => return Err("listener still open".into()),
            Err(error) => return Err(format!("listener closure unverified: {error}")),
        }
        Ok(paths)
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.shutdown(Instant::now() + Duration::from_secs(15));
        }
    }
}

fn response(status: u16, kind: &str, body: &[u8]) -> Vec<u8> {
    let mut wire = format!("HTTP/1.1 {status} Fixture\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).into_bytes();
    wire.extend_from_slice(body);
    wire
}
fn handle_connection(mut stream: TcpStream, gate: Arc<(Mutex<bool>, Condvar)>) -> Probe<String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?).take(8192);
    let mut line = String::new();
    let mut bytes = reader.read_line(&mut line).map_err(|e| e.to_string())?;
    require(bytes > 0, "empty request")?;
    let path = line
        .split_whitespace()
        .nth(1)
        .ok_or("request path")?
        .to_owned();
    loop {
        line.clear();
        let read = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        bytes = bytes.checked_add(read).ok_or("header count overflow")?;
        require(read > 0 && bytes <= 8192, "request header bound")?;
        if line == "\r\n" {
            break;
        }
    }
    let payload = match path.as_str() {
        "/doc" => response(200, "text/html; charset=utf-8", PAGE.as_bytes()),
        "/ok.css" => {
            let (lock, condvar) = &*gate;
            let open = lock.lock().map_err(|_| "gate poisoned")?;
            let (open, timeout) = condvar
                .wait_timeout_while(open, Duration::from_secs(10), |v| !*v)
                .map_err(|_| "gate poisoned")?;
            require(*open || !timeout.timed_out(), "held CSS deadline")?;
            response(200, "text/css; charset=utf-8", CSS.as_bytes())
        }
        "/fail.css" => response(
            404,
            "text/css; charset=utf-8",
            b"#target{color:#ff0000!important;background-color:#ff0000!important}",
        ),
        _ => return Err(format!("unexpected path: {path}")),
    };
    stream.write_all(&payload).map_err(|e| e.to_string())?;
    Ok(path)
}

struct Harness {
    deadline: Instant,
    tab: Option<Tab>,
    commands: mpsc::Receiver<CoreCommand>,
    net_tx: Option<mpsc::Sender<CoreCommand>>,
    parse_tx: Option<mpsc::Sender<CoreCommand>>,
    css_tx: Option<mpsc::Sender<CoreCommand>>,
    events: mpsc::Receiver<CoreEvent>,
    joins: Vec<JoinHandle<()>>,
    server: Server,
    issued_requests: Vec<(core_types::TabId, core_types::RequestId)>,
    css_buffers: Vec<(
        core_types::TabId,
        core_types::RequestId,
        core_types::StylesheetSlotId,
        String,
    )>,
}
impl Harness {
    fn new(pending: bool, deadline: Instant) -> Probe<Self> {
        let server = Server::new(pending, deadline)?;
        println!("AJ9_SMOKE_SERVER {}", server.address);
        let mut tab = Tab::new(1);
        let (command_tx, commands) = mpsc::channel();
        tab.set_bus_sender(command_tx);
        let url = server.url();
        let (net_tx, net_rx) = mpsc::channel();
        let (parse_tx, parse_rx) = mpsc::channel();
        let (css_tx, css_rx) = mpsc::channel();
        let (evt_tx, events) = mpsc::channel();
        let joins = vec![
            runtime_net::start_net_runtime_joinable(net_rx, evt_tx.clone()),
            runtime_parse::start_parse_runtime_joinable(parse_rx, evt_tx.clone()),
            runtime_css::start_css_runtime_joinable(css_rx, evt_tx.clone()),
        ];
        drop(evt_tx);
        let mut owner = Self {
            deadline,
            tab: Some(tab),
            commands,
            net_tx: Some(net_tx),
            parse_tx: Some(parse_tx),
            css_tx: Some(css_tx),
            events,
            joins,
            server,
            issued_requests: Vec::new(),
            css_buffers: Vec::new(),
        };
        owner
            .tab
            .as_mut()
            .ok_or("tab not owned")?
            .navigate_to_new(url)
            .map_err(|e| format!("navigation: {e:?}"))?;
        Ok(owner)
    }
    fn route(&mut self) -> Probe {
        while let Ok(command) = self.commands.try_recv() {
            let request = match &command {
                CoreCommand::FetchStream {
                    tab_id, request, ..
                } => Some((*tab_id, request.request_id())),
                _ => None,
            };
            let css_buffer = match &command {
                CoreCommand::CssChunk {
                    tab_id,
                    request_id,
                    stylesheet_slot_id,
                    url,
                    ..
                }
                | CoreCommand::CssDone {
                    tab_id,
                    request_id,
                    stylesheet_slot_id,
                    url,
                } => Some((*tab_id, *request_id, *stylesheet_slot_id, url.clone())),
                _ => None,
            };
            match command {
                c @ CoreCommand::FetchStream { .. } => self
                    .net_tx
                    .as_ref()
                    .ok_or("net retired")?
                    .send(c)
                    .map_err(|e| e.to_string())?,
                c @ (CoreCommand::ParseHtmlStart { .. }
                | CoreCommand::ParseHtmlChunk { .. }
                | CoreCommand::ParseHtmlDone { .. }) => self
                    .parse_tx
                    .as_ref()
                    .ok_or("parser retired")?
                    .send(c)
                    .map_err(|e| e.to_string())?,
                c @ (CoreCommand::CssChunk { .. }
                | CoreCommand::CssDone { .. }
                | CoreCommand::CssAbort { .. }) => self
                    .css_tx
                    .as_ref()
                    .ok_or("css retired")?
                    .send(c)
                    .map_err(|e| e.to_string())?,
                CoreCommand::CancelRequest { tab_id, request_id } => {
                    self.net_tx
                        .as_ref()
                        .ok_or("net retired")?
                        .send(CoreCommand::CancelRequest { tab_id, request_id })
                        .map_err(|e| e.to_string())?;
                    self.parse_tx
                        .as_ref()
                        .ok_or("parser retired")?
                        .send(CoreCommand::CancelRequest { tab_id, request_id })
                        .map_err(|e| e.to_string())?;
                }
            }
            if let Some(request) = request
                && !self.issued_requests.contains(&request)
            {
                self.issued_requests.push(request);
            }
            if let Some(buffer) = css_buffer
                && !self.css_buffers.contains(&buffer)
            {
                self.css_buffers.push(buffer);
            }
        }
        Ok(())
    }

    fn run(&mut self, pending: bool) -> Probe {
        let deadline = self.deadline;
        let mut pending_rejected = false;
        let mut css_done = false;
        loop {
            self.route()?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            require(!remaining.is_zero(), "assembly deadline")?;
            let event = self
                .events
                .recv_timeout(remaining)
                .map_err(|e| format!("worker event: {e}"))?;
            let parser_finished =
                matches!(&event, CoreEvent::HtmlParseFinished { result: Ok(_), .. });
            css_done |= matches!(&event, CoreEvent::CssSheetDone { .. });
            if let CoreEvent::CssSheetDone {
                tab_id,
                request_id,
                stylesheet_slot_id,
                url,
            } = &event
            {
                self.css_buffers.retain(|buffer| {
                    buffer != &(*tab_id, *request_id, *stylesheet_slot_id, url.clone())
                });
            }
            self.tab
                .as_mut()
                .ok_or("tab retired")?
                .on_core_event(event)
                .map_err(|e| format!("event admission: {e:?}"))?;
            if pending && parser_finished && !pending_rejected {
                let sheets = self
                    .tab
                    .as_ref()
                    .ok_or("tab retired")?
                    .static_stylesheet_observation()
                    .map_err(|e| format!("pending sheets: {e:?}"))?;
                require(sheets.entries().len() == 3, "pending sheet inventory")?;
                require(
                    sheets
                        .entries()
                        .nth(1)
                        .is_some_and(|entry| entry.state() == "pending"),
                    "selected CSS was not pending",
                )?;
                let result = self
                    .tab
                    .as_mut()
                    .ok_or("tab retired")?
                    .render_observed_frame(&egui::Context::default(), egui::RawInput::default());
                require(
                    matches!(result, Err(FrameObservationError::IncompleteDocument)),
                    "pending CSS was certified",
                )?;
                println!("AJ9_PENDING_REJECTED reason=IncompleteDocument");
                pending_rejected = true;
                self.server.release();
            }
            if self
                .tab
                .as_ref()
                .ok_or("tab retired")?
                .observe_parsed_document()
                .phase()
                != ParsedDocumentPhase::Parsed
            {
                continue;
            }
            let context = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(640.0, 480.0),
                )),
                ..Default::default()
            };
            match self
                .tab
                .as_mut()
                .ok_or("tab retired")?
                .render_observed_frame(&context, input)
            {
                Err(FrameObservationError::IncompleteDocument) => continue,
                Err(error) => return Err(format!("frame: {error:?}")),
                Ok(frame) => {
                    require(!pending || pending_rejected, "missing pending rejection")?;
                    require(css_done, "CSS runtime did not finish")?;
                    require(
                        self.css_buffers.is_empty(),
                        "CSS runtime buffer not retired",
                    )?;
                    return verify_frame(&frame);
                }
            }
        }
    }

    fn cleanup(&mut self) -> Probe {
        self.server.release();
        let mut failure = self.route().err();
        for &(tab_id, request_id) in &self.issued_requests {
            if let Some(net) = &self.net_tx
                && net
                    .send(CoreCommand::CancelRequest { tab_id, request_id })
                    .is_err()
            {
                failure.get_or_insert_with(|| "network cancellation route".into());
            }
            if let Some(parser) = &self.parse_tx
                && parser
                    .send(CoreCommand::CancelRequest { tab_id, request_id })
                    .is_err()
            {
                failure.get_or_insert_with(|| "parser cancellation route".into());
            }
        }
        for (tab_id, request_id, stylesheet_slot_id, url) in &self.css_buffers {
            if let Some(css) = &self.css_tx
                && css
                    .send(CoreCommand::CssAbort {
                        tab_id: *tab_id,
                        request_id: *request_id,
                        stylesheet_slot_id: *stylesheet_slot_id,
                        url: url.clone(),
                    })
                    .is_err()
            {
                failure.get_or_insert_with(|| "CSS abort route".into());
            }
        }
        self.tab.take();
        self.net_tx.take();
        self.parse_tx.take();
        self.css_tx.take();
        for join in self.joins.drain(..) {
            if let Err(error) = join_owned(join, self.deadline, "dispatcher") {
                failure.get_or_insert(error);
            }
        }
        loop {
            match self
                .events
                .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
            {
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    failure.get_or_insert_with(|| "event channel remained connected".into());
                    break;
                }
            }
        }
        let server = self.server.shutdown(self.deadline);
        if let Err(error) = &server {
            failure.get_or_insert(error.clone());
        }
        let mut paths = server.unwrap_or_default();
        paths.sort();
        if paths != ["/doc", "/fail.css", "/ok.css"] {
            failure.get_or_insert_with(|| "request inventory".into());
        }
        if Instant::now() > self.deadline {
            failure.get_or_insert_with(|| "overall case deadline".into());
        }
        failure.map_or(Ok(()), Err)
    }
}
impl Drop for Harness {
    fn drop(&mut self) {
        if !self.joins.is_empty() || self.server.worker.is_some() {
            let _ = self.cleanup();
        }
    }
}

fn find_id(node: &html::Node, id: &str) -> Option<html::internal::Id> {
    if node.attr("id") == Some(id) {
        return Some(node.id());
    }
    match node {
        html::Node::Document { children, .. } => {
            children.iter().find_map(|child| find_id(child, id))
        }
        html::Node::Element { element } => element
            .children()
            .iter()
            .find_map(|child| find_id(child, id)),
        _ => None,
    }
}
fn find_layout(
    node: layout::RetainedBoxView<'_>,
    id: html::internal::Id,
) -> Option<layout::Rectangle> {
    if node.direct_node_id() == Some(id) {
        return Some(node.rect());
    }
    node.children().find_map(|child| find_layout(child, id))
}
fn find_paint(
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
        .find_map(|child| find_paint(child, id))
}
fn verify_frame(frame: &CompletedPageFrame<'_>) -> Probe {
    let assembly = frame.assembly().map_err(|e| format!("assembly: {e:?}"))?;
    require(
        assembly.stylesheets().entries().len() == 3,
        "stylesheet slots",
    )?;
    let sheets: Vec<_> = assembly.stylesheets().entries().collect();
    require(
        sheets[0].order() == 0 && sheets[1].order() == 1 && sheets[2].order() == 2,
        "ordered stylesheet slots",
    )?;
    require(
        sheets[0].state() == "available"
            && sheets[0].participation() == "eligible-static-input"
            && sheets[0].parse().is_some(),
        "inline stylesheet contribution",
    )?;
    require(
        sheets[1].state() == "available"
            && sheets[1].participation() == "eligible-static-input"
            && sheets[1].parse_availability() == Some(css::StylesheetParseCompletion::Complete)
            && matches!(sheets[1].installation(), Some(Ok(())))
            && sheets[1].fetch().and_then(|f| f.result()).is_some(),
        "successful external contribution",
    )?;
    require(
        sheets[2].state() == "failed"
            && sheets[2].participation() == "unavailable-or-incomplete"
            && sheets[2].parse().is_none()
            && sheets[2].installation().is_none()
            && sheets[2].fetch().and_then(|f| f.result()).is_some(),
        "failed external noncontribution",
    )?;
    let target = find_id(frame.document(), "target").ok_or("target DOM node")?;
    let style = frame
        .element_styles()
        .iter()
        .find(|e| e.node_id() == target)
        .ok_or("target computed style")?
        .style();
    require(
        style.color() == (34, 85, 136, 255) && style.background_color() == (68, 119, 170, 255),
        "computed cascade",
    )?;
    let layout = find_layout(assembly.layout().root(), target).ok_or("target retained layout")?;
    require(
        (layout.width - 40.0).abs() < 0.1 && (layout.height - 12.0).abs() < 0.1,
        "retained layout geometry",
    )?;
    let paint =
        find_paint(assembly.paint().tree().root(), target).ok_or("target retained paint")?;
    require(
        paint.rect.approx_eq(layout, 0.1)
            && (paint.color.r, paint.color.g, paint.color.b, paint.color.a) == (68, 119, 170, 255),
        "retained paint color/rect",
    )?;
    let fills = assembly
        .output()
        .shapes
        .iter()
        .filter(|item| match &item.shape {
            egui::Shape::Rect(rect) => {
                rect.fill.to_array() == [68, 119, 170, 255]
                    && (rect.rect.min.x - paint.rect.x).abs() < 0.1
                    && (rect.rect.min.y - paint.rect.y).abs() < 0.1
                    && (rect.rect.width() - 40.0).abs() < 0.1
                    && (rect.rect.height() - 12.0).abs() < 0.1
            }
            _ => false,
        })
        .count();
    require(fills == 1, "accepted egui fill color/rect")?;
    let snapshot = assembly
        .snapshot()
        .map_err(|e| format!("snapshot: {e:?}"))?;
    require(
        snapshot
            .contains("final-render: layout=current paint=current output=accepted discard=false")
            && snapshot.lines().any(|line| {
                line.starts_with("document-load: response=accepted status=Some(200) body=complete")
            })
            && snapshot.lines().any(|line| {
                line.starts_with("paint[0]: background element-local=Some(")
                    && line.contains(" anonymous=false rect=0.0,0.0,40.0,12.0 color=68,119,170,255")
            })
            && snapshot.lines().any(|line| {
                line.starts_with("output-fill[")
                    && line.contains("correlation=paint-size-color-candidate ")
                    && line.ends_with("color=68,119,170,255")
            })
            && snapshot.lines().last()
                == Some(
                    "omitted: sheets=0 css-diagnostics=0 css-producer-omitted-sheets=0 computed=0 layout=0 paint=0 output-fills=0 layout-lower-bound=false paint-lower-bound=false paint-background-correlation-lower-bound=false output-lower-bound=false",
                ),
        "semantic render snapshot",
    )?;
    Ok(())
}

fn main() {
    let mut args = std::env::args();
    let mode = (args.next(), args.next(), args.next(), args.next());
    let pending = match mode {
        (_, Some(flag), Some(value), None)
            if flag == "--case" && (value == "success" || value == "pending") =>
        {
            value == "pending"
        }
        _ => {
            eprintln!("usage: aj9_assembly_probe --case success|pending");
            std::process::exit(2);
        }
    };
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut harness = match Harness::new(pending, deadline) {
        Ok(harness) => harness,
        Err(error) => {
            eprintln!("AJ9_SMOKE_RESULT primary=Err({error:?}) cleanup_verified=false");
            std::process::exit(1);
        }
    };
    let primary = harness.run(pending);
    let cleanup = harness.cleanup();
    if primary.is_ok() && cleanup.is_ok() {
        println!(
            "AJ9_ASSEMBLY_PASS case={} sheets=3 color=34,85,136,255 box=40x12 paint=68,119,170,255 output-fill=matched",
            if pending { "pending" } else { "success" }
        );
    }
    println!(
        "AJ9_SMOKE_RESULT primary={primary:?} cleanup={cleanup:?} fetches={} cleanup_verified={}",
        if cleanup.is_ok() {
            "disconnected"
        } else {
            "uncertain"
        },
        cleanup.is_ok()
    );
    if primary.is_err() || cleanup.is_err() {
        std::process::exit(1);
    }
}
