//! A second laptop to try Chippy with when there is only one. `npm run demo` starts it.
//!
//! To Chippy it is a laptop like any other: the same network code, with a key and a clipboard
//! of its own. The clipboard is a text box on a page that only this computer can open. Nothing
//! is saved, so each start is a new laptop.

use std::{
    error::Error,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chippy_core::{Body, LocalChange, MAX_TEXT_BYTES};
use chippy_net::{
    CODE_LIFETIME, Config, EndpointId, Network, Node, NodeEvent, PairError, Peer, PeerStatus,
    Reach, SecretKey, StartError,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

const NAME: &str = "Demo laptop";
const PORT: u16 = 5188;
/// Room for the largest clip when every byte of it is escaped.
const MAX_REQUEST: u64 = MAX_TEXT_BYTES as u64 * 6 + 1024;
const MAX_EVENTS: usize = 40;

/// What the page shows.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    online: bool,
    code: Option<Shown>,
    nearby: Vec<Nearby>,
    paired: Option<Paired>,
    clipboard: String,
    /// Goes up when `clipboard` was replaced from the other laptop.
    received: u64,
    events: Vec<Happened>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Shown {
    text: String,
    expires_at: u64,
}

#[derive(Serialize)]
struct Nearby {
    id: String,
    name: String,
}

#[derive(Serialize)]
struct Paired {
    name: String,
    reach: &'static str,
}

#[derive(Serialize)]
struct Happened {
    at: u64,
    text: String,
}

impl View {
    fn log(&mut self, text: impl Into<String>) {
        self.events.insert(
            0,
            Happened {
                at: now(),
                text: text.into(),
            },
        );
        self.events.truncate(MAX_EVENTS);
    }
}

/// What the page can ask for.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
enum Command {
    ShowCode,
    TypeCode { id: String, code: String },
    MakeInvitation,
    UseInvitation { invitation: String },
    Copy { text: String },
    Network { on: bool },
    Forget,
}

#[derive(Default, Serialize)]
struct Answer {
    invitation: Option<String>,
    problem: Option<String>,
}

type Reply = oneshot::Sender<Answer>;

struct Demo {
    key: SecretKey,
    view: Arc<Mutex<View>>,
    peers: Vec<Peer>,
    node: Option<Node>,
    events: mpsc::UnboundedReceiver<NodeEvent>,
    /// Copies made here since the node started.
    copies: u64,
}

impl Demo {
    async fn start(view: Arc<Mutex<View>>) -> Result<Self, StartError> {
        let key = SecretKey::generate();
        let (node, events) = connect(&key, Vec::new()).await?;
        let demo = Demo {
            key,
            view,
            peers: Vec::new(),
            node: Some(node),
            events,
            copies: 0,
        };
        demo.edit(|view| view.online = true);
        Ok(demo)
    }

    fn edit(&self, edit: impl FnOnce(&mut View)) {
        edit(&mut self.view.lock().unwrap_or_else(PoisonError::into_inner));
    }

    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<(Command, Reply)>) {
        loop {
            tokio::select! {
                Some(event) = self.events.recv() => self.happened(event),
                command = commands.recv() => match command {
                    Some((command, reply)) => self.obey(command, reply).await,
                    None => return,
                },
            }
        }
    }

    fn happened(&mut self, event: NodeEvent) {
        match event {
            NodeEvent::Write {
                body: Body::Text(text),
                after,
            } => {
                // Something newer was copied here in the meantime.
                if after < self.copies {
                    return;
                }
                self.edit(|view| {
                    view.log(format!("Received {}", length(&text)));
                    view.clipboard = text.to_string();
                    view.received += 1;
                });
            }
            NodeEvent::Peers(peers) => self.peers_changed(&peers),
            NodeEvent::History(_) => {}
            NodeEvent::Nearby(peers) => self.edit(|view| {
                view.nearby = peers
                    .into_iter()
                    .map(|peer| Nearby {
                        id: peer.id.to_string(),
                        name: peer.name,
                    })
                    .collect();
            }),
            NodeEvent::Paired(peer) => self.edit(|view| {
                view.code = None;
                view.log(format!("Paired with {}", peer.name));
            }),
            NodeEvent::CodeLocked => self.edit(|view| {
                view.code = None;
                view.log("The code was typed wrong three times and stopped working");
            }),
        }
    }

    fn peers_changed(&mut self, peers: &[PeerStatus]) {
        self.peers = peers.iter().map(|status| status.peer.clone()).collect();
        let paired = peers.first().map(|status| Paired {
            name: status.peer.name.clone(),
            reach: match status.reach {
                Reach::Offline => "offline",
                Reach::Connecting => "connecting",
                Reach::Direct => "direct",
                Reach::Relayed => "relayed",
            },
        });
        self.edit(|view| {
            let reach = |paired: &Option<Paired>| paired.as_ref().map_or("none", |it| it.reach);
            if reach(&paired) != reach(&view.paired) {
                match reach(&paired) {
                    "direct" => view.log("Connected directly"),
                    "relayed" => view.log("Connected through a relay"),
                    "offline" if reach(&view.paired) != "none" => {
                        view.log("The other laptop disconnected");
                    }
                    _ => {}
                }
            }
            view.paired = paired;
        });
    }

    async fn obey(&mut self, command: Command, reply: Reply) {
        if let Command::Network { on } = command {
            let problem = self.switch_network(on).await.err();
            answer(reply, problem.map(|error| error.to_string()));
            return;
        }
        let Some(node) = self.node.clone() else {
            answer(reply, Some("The demo laptop is offline".into()));
            return;
        };
        match command {
            Command::ShowCode => {
                let text = node.show_code().to_string();
                let expires_at = now() + millis(CODE_LIFETIME);
                self.edit(|view| view.code = Some(Shown { text, expires_at }));
                answer(reply, None);
            }
            Command::TypeCode { id, code } => {
                tokio::spawn(async move {
                    let result = match (id.parse::<EndpointId>(), code.parse()) {
                        (Ok(id), Ok(code)) => node.join_with_code(id, &code).await,
                        (Ok(_), Err(error)) => Err(error),
                        (Err(_), _) => Err(PairError::Unreachable),
                    };
                    answer(reply, result.err().map(|error| in_words(&error)));
                });
            }
            Command::MakeInvitation => {
                tokio::spawn(async move {
                    let made = node.offer().await;
                    let _ = reply.send(Answer {
                        problem: made.as_ref().err().map(in_words),
                        invitation: made.ok().map(|ticket| ticket.to_string()),
                    });
                });
            }
            Command::UseInvitation { invitation } => {
                tokio::spawn(async move {
                    let result = match invitation.parse() {
                        Ok(ticket) => node.join(&ticket).await,
                        Err(error) => Err(error),
                    };
                    answer(reply, result.err().map(|error| in_words(&error)));
                });
            }
            Command::Copy { text } => {
                if text.len() > MAX_TEXT_BYTES {
                    answer(reply, Some("Chippy syncs up to 1 MB of text".into()));
                    return;
                }
                self.copies += 1;
                self.edit(|view| {
                    view.log(format!("Copied {} here", length(&text)));
                    view.clipboard.clone_from(&text);
                });
                node.clipboard_changed(LocalChange::Copied(Body::Text(text.into())));
                answer(reply, None);
            }
            Command::Forget => {
                for peer in &self.peers {
                    node.remove(peer.id);
                }
                self.edit(|view| view.log("Unpaired here"));
                answer(reply, None);
            }
            Command::Network { .. } => {}
        }
    }

    async fn switch_network(&mut self, on: bool) -> Result<(), StartError> {
        match (on, self.node.take()) {
            (true, None) => {
                let (node, events) = connect(&self.key, self.peers.clone()).await?;
                self.events = events;
                self.node = Some(node);
                self.copies = 0;
                self.edit(|view| {
                    view.online = true;
                    view.log("Went back online");
                });
            }
            (false, Some(node)) => {
                node.close().await;
                self.edit(|view| {
                    view.online = false;
                    view.code = None;
                    view.nearby.clear();
                    if let Some(paired) = &mut view.paired {
                        paired.reach = "offline";
                    }
                    view.log("Went offline");
                });
            }
            (_, node) => self.node = node,
        }
        Ok(())
    }
}

async fn connect(
    key: &SecretKey,
    peers: Vec<Peer>,
) -> Result<(Node, mpsc::UnboundedReceiver<NodeEvent>), StartError> {
    Node::start(Config {
        secret_key: key.clone(),
        name: NAME.into(),
        peers,
        paused: false,
        network: Network::Everywhere,
    })
    .await
}

fn answer(reply: Reply, problem: Option<String>) {
    // Fails only if the page was closed.
    let _ = reply.send(Answer {
        problem,
        invitation: None,
    });
}

fn in_words(error: &PairError) -> String {
    match error {
        PairError::NotATicket => "That isn’t a Chippy invitation",
        PairError::OwnTicket => "That invitation is from this laptop",
        PairError::Unreachable | PairError::Stopped => "The other laptop can’t be reached",
        PairError::Refused => "That was already used or has expired",
        PairError::WrongCode => "That code didn’t match",
        PairError::Locked => "Wrong three times. Get a new code on the other laptop",
    }
    .into()
}

fn length(text: &str) -> String {
    match text.chars().count() {
        1 => "1 character".into(),
        count => format!("{count} characters"),
    }
}

fn now() -> u64 {
    millis(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// The page and its requests.
struct Page {
    view: Arc<Mutex<View>>,
    commands: mpsc::UnboundedSender<(Command, Reply)>,
}

impl Page {
    fn serve(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let limit = Some(Duration::from_secs(5));
        stream.set_read_timeout(limit)?;
        stream.set_write_timeout(limit)?;
        let mut reader = BufReader::new(stream.try_clone()?).take(MAX_REQUEST);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut words = line.split_whitespace();
        let request = (
            words.next().unwrap_or_default().to_owned(),
            words.next().unwrap_or_default().to_owned(),
        );
        let (mut host, mut from_page, mut size) = (String::new(), false, 0);
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
                break;
            }
            let (name, value) = header.split_once(':').unwrap_or_default();
            match name.to_ascii_lowercase().as_str() {
                "host" => value.trim().clone_into(&mut host),
                "x-demo" => from_page = true,
                "content-length" => size = value.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
        // This page shows a clipboard, so other websites must not reach it. Checking the host
        // stops one that points its own name here. They cannot add the header to a request.
        let ours = [format!("127.0.0.1:{PORT}"), format!("localhost:{PORT}")];
        let (status, kind, body) = if !ours.contains(&host) {
            ("403 Forbidden", "text/plain", String::new())
        } else {
            match (request.0.as_str(), request.1.as_str()) {
                ("GET", "/") => ("200 OK", "text/html", include_str!("page.html").into()),
                ("GET", "/styles.css") => ("200 OK", "text/css", styles()),
                ("GET", "/page.js") => (
                    "200 OK",
                    "text/javascript",
                    include_str!("page.js").to_owned(),
                ),
                ("GET", "/state") if from_page => {
                    let view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
                    ("200 OK", "application/json", serde_json::to_string(&*view)?)
                }
                ("POST", "/do") if from_page => {
                    let mut body = Vec::new();
                    reader.take(size).read_to_end(&mut body)?;
                    let command = serde_json::from_slice(&body)?;
                    let (reply, answer) = oneshot::channel();
                    let _ = self.commands.send((command, reply));
                    let answer = answer.blocking_recv().unwrap_or_default();
                    (
                        "200 OK",
                        "application/json",
                        serde_json::to_string(&answer)?,
                    )
                }
                _ => ("404 Not Found", "text/plain", String::new()),
            }
        };
        write!(
            stream,
            "HTTP/1.1 {status}\r\n\
             Content-Type: {kind}; charset=utf-8\r\n\
             Content-Length: {}\r\n\
             Content-Security-Policy: default-src 'self'; frame-ancestors 'none'\r\n\
             X-Content-Type-Options: nosniff\r\n\
             Cache-Control: no-store\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
    }
}

/// The app's own look, plus the layout of this page.
fn styles() -> String {
    [
        include_str!("../../../../src/styles/tokens.css"),
        include_str!("../../../../src/styles/base.css"),
        include_str!("../../../../src/ui/ui.css"),
        include_str!("page.css"),
    ]
    .concat()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // First, so that a second start stops here instead of adding another laptop.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, PORT))
        .map_err(|error| format!("could not use port {PORT}, is the demo running? {error}"))?;
    let view = Arc::new(Mutex::new(View::default()));
    let demo = Demo::start(view.clone()).await?;
    let (commands, received) = mpsc::unbounded_channel();
    let page = Arc::new(Page { view, commands });
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let page = page.clone();
            thread::spawn(move || {
                // Fails when the page is closed halfway through a request.
                let _ = page.serve(stream);
            });
        }
    });
    println!("The demo laptop is at http://localhost:{PORT}. Press Ctrl+C to stop it.");
    demo.run(received).await;
    Ok(())
}
