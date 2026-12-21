use super::{
    error,
    execute::join_owned,
    input::{Reply, Route},
};
use crate::model::HarnessError;
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, HarnessError>;
type Handler = JoinHandle<Result<()>>;

struct Gate {
    held: Option<&'static str>,
    released: Mutex<bool>,
    ready: Condvar,
}
struct State {
    stopping: AtomicBool,
    gate: Gate,
    requests: Mutex<Vec<&'static str>>,
    sockets: Mutex<[Option<TcpStream>; super::input::ROUTES]>,
}

pub(crate) struct Server {
    pub address: SocketAddrV4,
    state: Arc<State>,
    worker: Option<JoinHandle<ServerExit>>,
}

struct ServerExit {
    errors: Vec<HarnessError>,
    unresolved: bool,
}

fn io_failure(stage: &'static str) -> impl FnOnce(std::io::Error) -> HarnessError {
    move |e| error("assembly.http", format!("{stage}: {}", e.kind()))
}

impl Server {
    pub fn start(
        routes: &'static [Route],
        held: Option<&'static str>,
        work: Instant,
        cleanup: Instant,
    ) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(io_failure("bind"))?;
        let SocketAddr::V4(address) = listener.local_addr().map_err(io_failure("address"))? else {
            return Err(error("assembly.http", "expected IPv4 listener"));
        };
        listener
            .set_nonblocking(true)
            .map_err(io_failure("nonblocking listener"))?;
        let state = Arc::new(State {
            stopping: AtomicBool::new(false),
            gate: Gate {
                held,
                released: Mutex::new(false),
                ready: Condvar::new(),
            },
            requests: Mutex::new(Vec::new()),
            sockets: Mutex::new(std::array::from_fn(|_| None)),
        });
        let owner = state.clone();
        let worker = thread::Builder::new()
            .name("aj10-loopback".into())
            .spawn(move || serve(listener, address, routes, owner, work, cleanup))
            .map_err(io_failure("spawn listener"))?;
        Ok(Self {
            address,
            state,
            worker: Some(worker),
        })
    }

    pub fn saw(&self, path: &str) -> bool {
        self.state
            .requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&path)
    }

    pub fn release(&self) {
        *self
            .state
            .gate
            .released
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = true;
        self.state.gate.ready.notify_all();
    }

    pub fn stop(&self) {
        self.state.stopping.store(true, Ordering::Release);
        let mut sockets = self.state.sockets.lock().unwrap_or_else(|e| e.into_inner());
        for socket in sockets.iter_mut().filter_map(Option::take) {
            // Closing the owned duplicate wakes a blocked server read/write via
            // shutdown on the underlying socket. Handler retirement is still checked.
            let _ = socket.shutdown(Shutdown::Both);
        }
        drop(sockets);
        self.release();
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }

    pub fn finish(&mut self, deadline: Instant) -> (Vec<String>, Vec<HarnessError>, bool) {
        self.stop();
        let mut result = self.worker.take().map_or_else(
            || ServerExit {
                errors: vec![],
                unresolved: false,
            },
            |worker| match join_owned(worker, deadline, "listener") {
                Ok(result) => result,
                Err(failure) => ServerExit {
                    errors: vec![failure],
                    unresolved: true,
                },
            },
        );
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(100));
        if remaining.is_zero()
            || !matches!(
                TcpStream::connect_timeout(&SocketAddr::V4(self.address), remaining),
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused
            )
        {
            result
                .errors
                .push(error("assembly.cleanup", "listener refusal unverified"));
            result.unresolved = true;
        }
        let mut requests = self
            .state
            .requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        requests.sort_unstable();
        (
            requests.into_iter().map(str::to_owned).collect(),
            result.errors,
            result.unresolved,
        )
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve(
    listener: TcpListener,
    address: SocketAddrV4,
    routes: &'static [Route],
    state: Arc<State>,
    work: Instant,
    cleanup: Instant,
) -> ServerExit {
    let mut handlers: Vec<Handler> = Vec::new();
    let mut errors = Vec::new();
    while !state.stopping.load(Ordering::Acquire) && Instant::now() < work {
        match listener.accept() {
            Ok((socket, peer)) => {
                if !peer.ip().is_loopback() || handlers.len() >= super::input::ROUTES {
                    errors.push(error(
                        "assembly.http",
                        "connection budget or peer violation",
                    ));
                    break;
                }
                let index = handlers.len();
                let duplicate = match socket.try_clone() {
                    Ok(duplicate) => duplicate,
                    Err(e) => {
                        errors.push(io_failure("retain connection")(e));
                        break;
                    }
                };
                {
                    let mut sockets = state.sockets.lock().unwrap_or_else(|e| e.into_inner());
                    if state.stopping.load(Ordering::Acquire) {
                        break;
                    }
                    sockets[index] = Some(duplicate);
                }
                let state = state.clone();
                let guard = SocketRetirement { state, index };
                match thread::Builder::new()
                    .name("aj10-http".into())
                    .spawn(move || {
                        let outcome = handle(socket, address, routes, &guard.state, work);
                        drop(guard);
                        outcome
                    }) {
                    Ok(handle) => handlers.push(handle),
                    Err(e) => {
                        errors.push(io_failure("spawn connection")(e));
                        break;
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::park_timeout(
                    work.saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(2)),
                );
            }
            Err(e) => {
                errors.push(io_failure("accept")(e));
                break;
            }
        }
    }
    drop(listener);
    let mut unresolved = false;
    for handler in handlers {
        match join_owned(handler, cleanup, "connection") {
            Ok(Ok(())) => {}
            Ok(Err(failure)) => errors.push(failure),
            Err(failure) => {
                unresolved = true;
                errors.push(failure);
            }
        }
    }
    ServerExit { errors, unresolved }
}

struct SocketRetirement {
    state: Arc<State>,
    index: usize,
}

impl Drop for SocketRetirement {
    fn drop(&mut self) {
        self.state.sockets.lock().unwrap_or_else(|e| e.into_inner())[self.index].take();
    }
}

fn remaining(deadline: Instant) -> Result<Duration> {
    let duration = deadline.saturating_duration_since(Instant::now());
    if duration.is_zero() {
        return Err(error("assembly.timeout", "HTTP deadline expired"));
    }
    Ok(duration)
}

pub(super) fn request_path(head: &[u8], address: SocketAddrV4) -> Result<&str> {
    let invalid = || error("assembly.http", "invalid loopback HTTP request");
    let head = std::str::from_utf8(head).map_err(|_| invalid())?;
    let head = head.strip_suffix("\r\n\r\n").ok_or_else(invalid)?;
    let mut lines = head.split("\r\n");
    let mut request = lines.next().ok_or_else(invalid)?.split(' ');
    let (Some("GET"), Some(path), Some("HTTP/1.1"), None) = (
        request.next(),
        request.next(),
        request.next(),
        request.next(),
    ) else {
        return Err(invalid());
    };
    let mut hosts = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then_some(value.trim())
    });
    if !super::input::wire_path(path)
        || hosts.next() != Some(address.to_string().as_str())
        || hosts.next().is_some()
    {
        return Err(invalid());
    }
    Ok(path)
}

fn handle(
    mut socket: TcpStream,
    address: SocketAddrV4,
    routes: &'static [Route],
    state: &State,
    deadline: Instant,
) -> Result<()> {
    let mut head = [0; 4096];
    let mut used = 0;
    let path = loop {
        if used == head.len() {
            return Err(error("assembly.http", "HTTP request head limit"));
        }
        socket
            .set_read_timeout(Some(remaining(deadline)?))
            .map_err(io_failure("read timeout"))?;
        let read = socket
            .read(&mut head[used..])
            .map_err(io_failure("read head"))?;
        if read == 0 && state.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        if read == 0 {
            return Err(error("assembly.http", "incomplete HTTP request head"));
        }
        used += read;
        if head[..used].windows(4).any(|s| s == b"\r\n\r\n") {
            break request_path(&head[..used], address)?;
        }
    };
    let route = routes
        .iter()
        .find(|r| r.path == path)
        .ok_or_else(|| error("assembly.http", "unknown HTTP route"))?;
    {
        let mut requests = state.requests.lock().unwrap_or_else(|e| e.into_inner());
        if requests.contains(&route.path) {
            return Err(error("assembly.http", "duplicate HTTP request"));
        }
        requests.push(route.path);
    }
    if state.gate.held == Some(path) {
        let released = state
            .gate
            .released
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (released, _) = state
            .gate
            .ready
            .wait_timeout_while(released, remaining(deadline)?, |release| !*release)
            .unwrap_or_else(|e| e.into_inner());
        if !*released {
            return Err(error("assembly.timeout", "held response timed out"));
        }
    }
    if state.stopping.load(Ordering::Acquire) {
        return Ok(());
    }
    let status = route.reply.status();
    let reason = match status {
        200 => "OK",
        302 => "Found",
        307 => "Temporary Redirect",
        404 => "Not Found",
        _ => return Err(error("assembly.http", "unsupported response status")),
    };
    let mut header = format!("HTTP/1.1 {status} {reason}\r\nConnection: close\r\n");
    let body = match route.reply {
        Reply::Html(body) => {
            header.push_str("Content-Type: text/html; charset=utf-8\r\n");
            body.content
        }
        Reply::Css { body, .. } => {
            header.push_str("Content-Type: text/css; charset=utf-8\r\n");
            body.content
        }
        Reply::Image { mime, bytes, .. } => {
            header.push_str(&format!("Content-Type: {mime}\r\n"));
            bytes
        }
        Reply::Redirect { location, .. } => {
            header.push_str(&format!("Location: {location}\r\n"));
            &[]
        }
    };
    header.push_str(&format!(
        "Content-Length: {}\r\n\r\n",
        body.len() + usize::from(matches!(route.reply, Reply::Image { short: true, .. }))
    ));
    for mut bytes in [header.as_bytes(), body] {
        while !bytes.is_empty() {
            socket
                .set_write_timeout(Some(remaining(deadline)?))
                .map_err(io_failure("write timeout"))?;
            let n = socket.write(bytes).map_err(io_failure("write response"))?;
            if n == 0 {
                return Err(error("assembly.http", "zero response write"));
            }
            bytes = &bytes[n..];
        }
    }
    Ok(())
}
