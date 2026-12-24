//! The clients of the pipe. Each of the [`MAX_CLIENTS`] places has a thread
//! that waits for a client, then reads its lines; a second one, while it is
//! there, writes what waits for it. Telling the clients something only puts
//! a line in their queues: a client that does not read loses its place, and
//! nobody waits for it.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::pipe::{Pipe, Signal};
use super::protocol::{Event, HOTSAMPLE, PROTOCOL, RemoteStatus, line};
use crate::state::lock;

pub const MAX_CLIENTS: u32 = 8;

/// Longest line taken from a client.
const MAX_LINE_BYTES: usize = 64 * 1024;

/// Lines that wait for a client at most.
const MAX_WAITING: usize = 256;

/// How long the threads are waited for when the link stops.
const STOP_TIMEOUT: Duration = Duration::from_secs(1);

/// What is done with a line of a client, on the thread that reads it: the
/// next line waits. The answer may be sent later, from any thread.
pub trait Handler: Send + Sync + 'static {
    fn line(&self, text: &str, reply: Reply);
}

/// The way back to the client that sent a line.
#[derive(Clone)]
pub struct Reply(Arc<Client>);

impl Reply {
    /// Queues `text`; nothing if the client is gone. Never waits.
    pub fn send(&self, text: String) {
        self.0.push(text.into());
    }

    #[cfg(test)]
    pub(crate) fn for_tests() -> (Reply, impl Fn() -> Vec<String>) {
        let client = Arc::new(Client::new(Arc::new(Signal::new().unwrap())));
        let sent = Arc::clone(&client);
        (Reply(client), move || {
            lock(&sent.lines)
                .waiting
                .iter()
                .map(|l| l.to_string())
                .collect()
        })
    }
}

struct Lines {
    /// The client is there. Once `false`, never `true` again: the next
    /// client of the place is another [`Client`].
    open: bool,
    waiting: VecDeque<Arc<str>>,
}

struct Client {
    lines: Mutex<Lines>,
    changed: Condvar,
    /// Ends the read and the write in progress at its place.
    cut: Arc<Signal>,
}

impl Client {
    fn new(cut: Arc<Signal>) -> Client {
        Client {
            lines: Mutex::new(Lines {
                open: true,
                waiting: VecDeque::new(),
            }),
            changed: Condvar::new(),
            cut,
        }
    }

    fn push(&self, text: Arc<str>) {
        let mut lines = lock(&self.lines);
        if !lines.open {
            return;
        }
        if lines.waiting.len() >= MAX_WAITING {
            tracing::warn!("remote: a client does not read, dropped");
            self.end(&mut lines);
            return;
        }
        lines.waiting.push_back(text);
        self.changed.notify_one();
    }

    fn close(&self) {
        self.end(&mut lock(&self.lines));
    }

    /// Under the lock of `lines`: the place is not given to another client
    /// before it, so that `cut` ends this one only.
    fn end(&self, lines: &mut Lines) {
        if lines.open {
            lines.open = false;
            lines.waiting.clear();
            self.cut.set();
            self.changed.notify_one();
        }
    }

    /// The next line to write; `None` once the client is closed.
    fn next(&self) -> Option<Arc<str>> {
        let mut lines = lock(&self.lines);
        loop {
            if !lines.open {
                return None;
            }
            if let Some(text) = lines.waiting.pop_front() {
                return Some(text);
            }
            lines = self
                .changed
                .wait(lines)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

/// The clients there are, and what the next one is greeted with.
struct Clients {
    list: Vec<Arc<Client>>,
    hello: Arc<str>,
    status: Arc<str>,
}

struct Shared {
    clients: Mutex<Clients>,
    stopping: AtomicBool,
    /// Threads of the places still there.
    places: Mutex<usize>,
    left: Condvar,
    handler: Arc<dyn Handler>,
}

impl Shared {
    fn tell(&self, text: Arc<str>) {
        // Told under the lock: a client that arrives gets the state of
        // before or this one, never this one then the one of before.
        let clients = lock(&self.clients);
        for client in &clients.list {
            client.push(Arc::clone(&text));
        }
    }
}

/// The link, open until it is dropped.
pub struct Server {
    shared: Arc<Shared>,
    cuts: Vec<Arc<Signal>>,
}

impl Server {
    /// Opens the pipe `name`. An error if another program has it.
    pub fn start(
        name: &str,
        version: &str,
        status: &RemoteStatus,
        handler: Arc<dyn Handler>,
    ) -> io::Result<Server> {
        let pipes = Pipe::instances(name, MAX_CLIENTS)?;
        let hello = line(&Event::Hello {
            protocol: PROTOCOL,
            version: version.into(),
            hotsample: HOTSAMPLE,
        });
        let mut server = Server {
            shared: Arc::new(Shared {
                clients: Mutex::new(Clients {
                    list: Vec::new(),
                    hello: hello.into(),
                    status: line(&Event::Status(status.clone())).into(),
                }),
                stopping: AtomicBool::new(false),
                places: Mutex::new(0),
                left: Condvar::new(),
                handler,
            }),
            cuts: Vec::new(),
        };
        for pipe in pipes {
            let cut = Arc::new(Signal::new()?);
            server.cuts.push(Arc::clone(&cut));
            let shared = Arc::clone(&server.shared);
            *lock(&server.shared.places) += 1;
            let spawned = std::thread::Builder::new()
                .name("clipper-remote".into())
                .spawn(move || place(&shared, pipe, &cut));
            if let Err(e) = spawned {
                *lock(&server.shared.places) -= 1;
                // Dropped here: the places already there end.
                return Err(e);
            }
        }
        Ok(server)
    }

    /// Tells the state, which the clients to come get too. Never waits.
    pub fn status(&self, status: &RemoteStatus) {
        let text: Arc<str> = line(&Event::Status(status.clone())).into();
        let mut clients = lock(&self.shared.clients);
        if clients.status == text {
            return;
        }
        clients.status = Arc::clone(&text);
        for client in &clients.list {
            client.push(Arc::clone(&text));
        }
    }

    /// Tells `event` to the clients there are. Never waits.
    pub fn tell(&self, event: &Event) {
        self.shared.tell(line(event).into());
    }
}

impl Drop for Server {
    /// Lets every client go. Returns within [`STOP_TIMEOUT`], whatever a
    /// client or the handler does.
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        for client in std::mem::take(&mut lock(&self.shared.clients).list) {
            client.close();
        }
        for cut in &self.cuts {
            cut.set();
        }
        let deadline = Instant::now() + STOP_TIMEOUT;
        let mut places = lock(&self.shared.places);
        while *places > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                tracing::warn!("remote: {places} clients still there");
                return;
            }
            places = self
                .shared
                .left
                .wait_timeout(places, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
}

/// Counts a place out, however its thread ends.
struct Leaving<'a>(&'a Shared);

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        *lock(&self.0.places) -= 1;
        self.0.left.notify_all();
    }
}

/// The thread of a place: one client after the other.
fn place(shared: &Shared, pipe: Pipe, cut: &Arc<Signal>) {
    let _leaving = Leaving(shared);
    // Closed before the place is counted out: the name is then free.
    let pipe = pipe;
    loop {
        // Before the check: a stop sets `stopping`, then `cut`.
        cut.clear();
        if shared.stopping.load(Ordering::SeqCst) {
            return;
        }
        match pipe.connect(cut) {
            Ok(true) => serve(shared, &pipe, cut),
            Ok(false) => continue,
            // A client that left as it came.
            Err(e) => {
                tracing::debug!("remote: no client: {e}");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        pipe.disconnect();
    }
}

/// Serves the client connected to `pipe` until it leaves or is let go.
fn serve(shared: &Shared, pipe: &Pipe, cut: &Arc<Signal>) {
    let client = Arc::new(Client::new(Arc::clone(cut)));
    {
        let mut clients = lock(&shared.clients);
        if shared.stopping.load(Ordering::SeqCst) {
            return;
        }
        client.push(Arc::clone(&clients.hello));
        client.push(Arc::clone(&clients.status));
        clients.list.push(Arc::clone(&client));
    }
    std::thread::scope(|scope| {
        let writer = std::thread::Builder::new()
            .name("clipper-remote-write".into())
            .spawn_scoped(scope, || write_lines(pipe, &client));
        match writer {
            Ok(_) => read_lines(shared, pipe, &client),
            Err(e) => tracing::error!("remote: a client is not served: {e}"),
        }
        client.close();
    });
    lock(&shared.clients)
        .list
        .retain(|other| !Arc::ptr_eq(other, &client));
}

fn write_lines(pipe: &Pipe, client: &Client) {
    while let Some(text) = client.next() {
        let bytes = [text.as_bytes(), b"\n"].concat();
        if pipe.write_all(&bytes, &client.cut).is_err() {
            client.close();
        }
    }
}

fn read_lines(shared: &Shared, pipe: &Pipe, client: &Arc<Client>) {
    let mut buffer = vec![0; 4096];
    let mut pending: Vec<u8> = Vec::new();
    while let Ok(count @ 1..) = pipe.read(&mut buffer, &client.cut) {
        let mut rest = &buffer[..count];
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            pending.extend_from_slice(&rest[..end]);
            rest = &rest[end + 1..];
            if pending.len() > MAX_LINE_BYTES {
                break;
            }
            let text = String::from_utf8_lossy(&pending);
            let text = text.trim();
            if !text.is_empty() {
                shared.handler.line(text, Reply(Arc::clone(client)));
            }
            pending.clear();
        }
        pending.extend_from_slice(rest);
        if pending.len() > MAX_LINE_BYTES {
            tracing::warn!("remote: a line too long, client dropped");
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{File, OpenOptions};
    use std::io::{BufRead, BufReader, Write};
    use std::sync::atomic::AtomicU32;
    use std::sync::mpsc::{Receiver, channel};

    use serde_json::Value;

    use super::*;

    /// Answers `got <line>`.
    struct Echo;

    impl Handler for Echo {
        fn line(&self, text: &str, reply: Reply) {
            reply.send(format!("got {text}"));
        }
    }

    const WAIT: Duration = Duration::from_secs(10);

    fn name() -> String {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        format!(
            r"\\.\pipe\captuwured-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        )
    }

    fn server(name: &str) -> Server {
        Server::start(name, "1.2.3", &RemoteStatus::default(), Arc::new(Echo)).unwrap()
    }

    fn open(name: &str) -> io::Result<File> {
        OpenOptions::new().read(true).write(true).open(name)
    }

    /// Its handle is not overlapped: write first, then [`reading`].
    fn client(name: &str) -> File {
        let deadline = Instant::now() + WAIT;
        loop {
            match open(name) {
                Ok(file) => return file,
                // Every place is taken, for now.
                Err(_) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("{name}: {e}"),
            }
        }
    }

    /// The lines `file` gets; the channel closes with the pipe.
    fn reading(file: File) -> Receiver<String> {
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(file).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        lines
    }

    fn event(lines: &Receiver<String>) -> String {
        let line = lines.recv_timeout(WAIT).unwrap();
        let value: Value = serde_json::from_str(&line).unwrap();
        value["event"].as_str().unwrap().to_string()
    }

    fn greeted(lines: &Receiver<String>) {
        assert_eq!(event(lines), "hello");
        assert_eq!(event(lines), "status");
    }

    fn failed(message: &str) -> Event {
        Event::Failed {
            message: message.into(),
        }
    }

    #[test]
    fn a_client_is_greeted_then_told() {
        let name = name();
        let server = server(&name);
        let recording = RemoteStatus {
            running: true,
            recording: true,
            ..RemoteStatus::default()
        };
        // Before the client: it gets the state of now.
        server.status(&recording);
        let lines = reading(client(&name));
        let hello: Value = serde_json::from_str(&lines.recv_timeout(WAIT).unwrap()).unwrap();
        assert_eq!(hello["event"], "hello");
        assert_eq!(hello["protocol"], PROTOCOL);
        assert_eq!(hello["version"], "1.2.3");
        let status: Value = serde_json::from_str(&lines.recv_timeout(WAIT).unwrap()).unwrap();
        assert_eq!(status["recording"], true);
        // The same state again says nothing.
        server.status(&recording);
        server.tell(&Event::Library);
        assert_eq!(event(&lines), "library");
        server.status(&RemoteStatus::default());
        assert_eq!(event(&lines), "status");
    }

    #[test]
    fn a_line_in_two_writes_reaches_the_handler_and_is_answered() {
        let name = name();
        let server = server(&name);
        let mut file = client(&name);
        file.write_all(b"fir").unwrap();
        file.flush().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        file.write_all(b"st\r\n\nsecond\nthi").unwrap();
        // Written while what the client was told still waits for it.
        server.tell(&failed(&"x".repeat(200_000)));
        file.write_all(b"rd\n").unwrap();
        let lines = reading(file);
        greeted(&lines);
        let rest: Vec<String> = (0..4).map(|_| lines.recv_timeout(WAIT).unwrap()).collect();
        let answers: Vec<&String> = rest.iter().filter(|l| l.starts_with("got")).collect();
        assert_eq!(answers, ["got first", "got second", "got third"]);
    }

    #[test]
    fn each_client_gets_the_events_and_its_own_answers() {
        let name = name();
        let server = server(&name);
        let mut one = client(&name);
        one.write_all(b"one\n").unwrap();
        let mut two = client(&name);
        two.write_all(b"two\n").unwrap();
        for (file, answer) in [(one, "got one"), (two, "got two")] {
            let lines = reading(file);
            greeted(&lines);
            assert_eq!(lines.recv_timeout(WAIT).unwrap(), answer);
            server.tell(&Event::Library);
            assert_eq!(event(&lines), "library");
        }
    }

    #[test]
    fn a_client_that_never_reads_is_dropped_and_the_others_go_on() {
        let name = name();
        let server = server(&name);
        let stuck = client(&name);
        let lines = reading(client(&name));
        greeted(&lines);
        let started = Instant::now();
        for _ in 0..50 {
            // Less than a queue at a time, for the one that reads.
            for _ in 0..100 {
                server.tell(&failed("nothing to save"));
            }
            for _ in 0..100 {
                assert_eq!(event(&lines), "failed");
            }
        }
        assert!(started.elapsed() < Duration::from_secs(5));
        let deadline = Instant::now() + WAIT;
        while lock(&server.shared.clients).list.len() > 1 {
            assert!(
                Instant::now() < deadline,
                "the stuck client keeps its place"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(stuck);
    }

    #[test]
    fn a_line_too_long_closes_the_client() {
        let name = name();
        let _server = server(&name);
        let mut file = client(&name);
        // The end of it may find the pipe already closed.
        let _ = file.write_all(&vec![b'x'; MAX_LINE_BYTES + 5000]);
        let lines = reading(file);
        let deadline = Instant::now() + WAIT;
        while lines.recv_timeout(WAIT).is_ok() {
            assert!(Instant::now() < deadline);
        }
        // Its place is free again.
        greeted(&reading(client(&name)));
    }

    #[test]
    fn a_ninth_client_waits_for_a_place() {
        let name = name();
        let _server = server(&name);
        let mut clients: Vec<File> = (0..MAX_CLIENTS).map(|_| client(&name)).collect();
        assert!(open(&name).is_err());
        clients.pop();
        greeted(&reading(client(&name)));
    }

    #[test]
    fn a_name_already_taken_is_an_error() {
        let name = name();
        let _server = server(&name);
        assert!(Server::start(&name, "1", &RemoteStatus::default(), Arc::new(Echo)).is_err());
    }

    #[test]
    fn stopping_lets_the_clients_go_and_frees_the_name() {
        let name = name();
        for _ in 0..3 {
            let server = server(&name);
            let _silent = client(&name);
            let lines = reading(client(&name));
            greeted(&lines);
            let started = Instant::now();
            drop(server);
            assert!(started.elapsed() < STOP_TIMEOUT);
            assert!(lines.recv_timeout(WAIT).is_err());
        }
    }
}
