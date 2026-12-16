//! Multiplayer: Team Create (several people editing one scene) and networked games.
//!
//! One person **hosts** a session; others **join** with an invite code:
//!
//! * Same Wi-Fi: the host's address, e.g. `192.168.1.20` (port 9880).
//! * Over the internet: a room on a relay server, `ROOM@relay.example.com:9881`
//!   (run `nexus-relay` from the `relay/` folder on any server), or the host's
//!   public address if port 9880 is forwarded on their router.
//!
//! Every peer keeps a full copy of the scene. About ten times a second each peer
//! compares its objects with what it last sent and sends the ones that changed
//! (without meshes and paint unless those changed). The host applies changes in
//! arrival order and echoes them to everyone, so all copies converge
//! (last writer wins, per object). Each peer also shares its selection and camera
//! ("presence"), shown in the others' viewports in that person's colour.
//!
//! In Play mode the host runs physics, behaviours and scripts; each player moves
//! their own character and sends its position; the host sends everything else back.
//!
//! Wire format: 4-byte little-endian length, then a JSON message.

use crate::app::App;
use crate::game::{GameEvent, Player};
use crate::scene::Object;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PORT: u16 = 9880;
pub const RELAY_PORT: u16 = 9881;
pub const PROTOCOL: u32 = 1;
const MAX_FRAME: usize = 256 << 20;

const COLORS: [u32; 10] = [0x4d96ff, 0xff6b6b, 0x3bceac, 0xffc93c, 0xb983ff, 0xff8c42, 0x6bcf63, 0xff4fa3, 0x45d0e6, 0xc9a26b];

pub fn peer_color(id: u32) -> Color {
    let h = COLORS[(id.max(1) as usize - 1) % COLORS.len()];
    Color::from_rgba((h >> 16) as u8, (h >> 8) as u8, h as u8, 255)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PeerInfo {
    pub id: u32,
    pub name: String,
    /// Checked by the host from the player's Discord login token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord: Option<crate::account::DiscordUser>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Presence {
    #[serde(default)]
    pub sel: Vec<u64>,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub eye: [f32; 3],
    #[serde(default)]
    pub target: [f32; 3],
    /// Object being edited in a mode (locked for others).
    #[serde(default)]
    pub editing: Option<u64>,
    #[serde(default)]
    pub playing: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetObj {
    pub uid: u64,
    /// Includes mesh, paint and skin (else those stay as they are).
    pub full: bool,
    pub obj: Value,
    #[serde(default)]
    pub seq: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct PlayerNet {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw: f32,
    pub dead: bool,
    pub won: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerSnap {
    pub id: u32,
    pub name: String,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub score: i32,
    pub dead: bool,
    pub won: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct GameNet {
    pub time: f32,
    pub players: Vec<PlayerSnap>,
    /// uid, position, rotation (degrees), scale, visible.
    pub objs: Vec<(u64, [f32; 9], bool)>,
    #[serde(default)]
    pub spawn: Vec<NetObj>,
    #[serde(default)]
    pub events: Vec<GameEvent>,
    #[serde(default)]
    pub over: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Msg {
    Hello {
        name: String,
        version: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
    },
    Welcome { id: u32, peers: Vec<PeerInfo>, objects: Vec<NetObj>, world: Value, game: bool },
    Reject { reason: String },
    Peer { info: PeerInfo },
    Leave { id: u32 },
    Obj { from: u32, o: NetObj },
    Del { from: u32, uids: Vec<u64>, seq: u32 },
    World { from: u32, world: Value, seq: u32 },
    Presence { from: u32, p: Presence },
    Chat { from: u32, text: String },
    GameStart { from: u32 },
    GameStop { from: u32 },
    PState { from: u32, s: PlayerNet },
    GState { s: GameNet },
    Touch { from: u32, uid: u64 },
    Kill { id: u32 },
}

#[derive(Clone, Debug)]
pub struct ChatLine {
    pub from: String,
    pub text: String,
    pub color: Color,
    pub time: f64,
}

enum Inbound {
    /// A connection is ready (client: connected to the host or relay).
    Ready,
    Joined(u32),
    Data(u32, Vec<u8>),
    Left(u32),
    Error(String),
}

/// Where outgoing frames go.
enum Out {
    /// Host, direct TCP: one writer per connection.
    Direct(Arc<Mutex<HashMap<u32, Sender<Arc<Vec<u8>>>>>>),
    /// Host through a relay: (to, frame); to = 0 → everyone.
    Relay(Sender<(u32, Arc<Vec<u8>>)>),
    /// Client: to the host (directly or through the relay).
    Client(Sender<Arc<Vec<u8>>>),
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Host,
    Client,
}

pub struct Net {
    pub role: Role,
    pub my_id: u32,
    pub peers: Vec<PeerInfo>,
    pub presence: HashMap<u32, Presence>,
    pub chat: Vec<ChatLine>,
    pub status: String,
    /// Joined and loaded the scene (client) / listening (host).
    pub ready: bool,
    /// Invite code others type into Join.
    pub invite: String,
    /// The host's game is running (clients can jump in).
    pub host_game: bool,
    inbox: Receiver<Inbound>,
    out: Out,
    /// Per object: (light hash, heavy key) last sent or received.
    known: HashMap<u64, (u64, u64)>,
    world_hash: u64,
    /// Client: last sequence number sent per object (0 = world).
    pending: HashMap<u64, u32>,
    seq: u32,
    last_sync: f64,
    last_presence: f64,
    last_game: f64,
    /// Host: game object transforms last sent.
    game_sent: HashMap<u64, ([f32; 9], bool)>,
    spawn_sent: HashSet<u64>,
    welcome_pending: Option<Box<Msg>>,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

impl Net {
    pub fn my_color(&self) -> Color {
        peer_color(self.my_id)
    }

    pub fn peer_name(&self, id: u32) -> String {
        self.peers.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| format!("Player {id}"))
    }

    fn frame(msg: &Msg) -> Arc<Vec<u8>> {
        let body = serde_json::to_vec(msg).unwrap_or_default();
        let mut f = Vec::with_capacity(body.len() + 4);
        f.extend_from_slice(&(body.len() as u32).to_le_bytes());
        f.extend_from_slice(&body);
        Arc::new(f)
    }

    /// Sends to one peer (host), or to the host (client).
    fn send_to(&mut self, to: u32, msg: &Msg) {
        let f = Self::frame(msg);
        self.bytes_out += f.len() as u64;
        match &self.out {
            Out::Direct(m) => {
                if let Some(tx) = m.lock().unwrap().get(&to) {
                    let _ = tx.send(f);
                }
            }
            Out::Relay(tx) => {
                let _ = tx.send((to, f));
            }
            Out::Client(tx) => {
                let _ = tx.send(f);
            }
            Out::None => {}
        }
    }

    /// Host: to every client except `except`. Client: to the host.
    fn broadcast(&mut self, msg: &Msg, except: u32) {
        let f = Self::frame(msg);
        match &self.out {
            Out::Direct(m) => {
                for (id, tx) in m.lock().unwrap().iter() {
                    // Only peers that have been welcomed get scene traffic.
                    if *id != except && self.peers.iter().any(|p| p.id == *id) {
                        let _ = tx.send(f.clone());
                        self.bytes_out += f.len() as u64;
                    }
                }
            }
            Out::Relay(tx) => {
                if except == 0 {
                    let _ = tx.send((0, f.clone()));
                } else {
                    for p in &self.peers {
                        if p.id != except && p.id != self.my_id {
                            let _ = tx.send((p.id, f.clone()));
                        }
                    }
                }
                self.bytes_out += f.len() as u64;
            }
            Out::Client(tx) => {
                let _ = tx.send(f.clone());
                self.bytes_out += f.len() as u64;
            }
            Out::None => {}
        }
    }

    fn next_seq(&mut self) -> u32 {
        self.seq += 1;
        self.seq
    }
}

// ------------------------------------------------------------------ sockets

fn read_frame(s: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_FRAME {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf)?;
    Ok(buf)
}

fn write_frame(s: &mut TcpStream, body: &[u8]) -> std::io::Result<()> {
    s.write_all(&(body.len() as u32).to_le_bytes())?;
    s.write_all(body)
}

/// Reader + writer threads for one connection.
fn spawn_conn(stream: TcpStream, id: u32, tx: Sender<Inbound>) -> Sender<Arc<Vec<u8>>> {
    let _ = stream.set_nodelay(true);
    let (wtx, wrx) = channel::<Arc<Vec<u8>>>();
    let mut ws = stream.try_clone().expect("clone socket");
    std::thread::spawn(move || {
        while let Ok(f) = wrx.recv() {
            if ws.write_all(&f).is_err() {
                break;
            }
        }
        let _ = ws.shutdown(std::net::Shutdown::Both);
    });
    let mut rs = stream;
    std::thread::spawn(move || {
        loop {
            match read_frame(&mut rs) {
                Ok(b) => {
                    if tx.send(Inbound::Data(id, b)).is_err() {
                        break;
                    }
                }
                Err(_) => {
                    let _ = tx.send(Inbound::Left(id));
                    break;
                }
            }
        }
    });
    wtx
}

/// This device's address on the local network (best guess).
pub fn lan_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

fn room_code() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1) as u64;
    let mut x = t ^ 0x9e37_79b9_7f4a_7c15;
    let abc = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    (0..6)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            abc[(x % abc.len() as u64) as usize] as char
        })
        .collect()
}

fn connect(addr: &str) -> Result<TcpStream, String> {
    let addrs: Vec<_> = addr.to_socket_addrs().map_err(|e| format!("Can't find {addr}: {e}"))?.collect();
    let mut last = format!("Can't reach {addr}");
    for a in addrs {
        match TcpStream::connect_timeout(&a, Duration::from_secs(6)) {
            Ok(s) => return Ok(s),
            Err(e) => last = format!("Can't reach {addr}: {e}"),
        }
    }
    Err(last)
}

fn with_port(addr: &str, port: u16) -> String {
    let a = addr.trim();
    if a.rsplit_once(':').map_or(false, |(_, p)| p.parse::<u16>().is_ok()) && !a.ends_with(']') {
        a.to_string()
    } else {
        format!("{a}:{port}")
    }
}

/// The built-in internet relay (a Cloudflare Worker, see `relay-worker/`).
pub const DEFAULT_RELAY: &str = "nexusworks-relay.roblenderstudio.workers.dev";

pub fn default_relay() -> &'static str {
    DEFAULT_RELAY
}

/// Splits an invite code: `ROOM` → a room on the default relay, `ROOM@relay` → a
/// room on that relay, anything else → a direct (same Wi-Fi) address.
pub fn parse_invite(code: &str) -> (Option<String>, Option<String>) {
    let c = code.trim().trim_start_matches("nexus://").trim_end_matches('/');
    match c.split_once('@') {
        Some((room, relay)) => (Some(room.trim().to_ascii_uppercase()), Some(relay.trim().to_string())),
        None if (4..=8).contains(&c.len()) && c.chars().all(|ch| ch.is_ascii_alphanumeric()) => (Some(c.to_ascii_uppercase()), None),
        None => (None, Some(with_port(c, PORT))),
    }
}


// ------------------------------------------------------------------ sync helpers

fn hash_bytes(b: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}

fn heavy_key(o: &Object) -> u64 {
    o.rev ^ o.tex_rev.rotate_left(29)
}

/// The object as JSON; without mesh, paint and skin unless `full`.
fn obj_value(o: &mut Object, full: bool) -> Value {
    let sim = o.sim.take();
    let v = if full {
        serde_json::to_value(&*o)
    } else {
        let (m, t, sk) = (o.mesh.take(), o.texture.take(), o.skin.take());
        let v = serde_json::to_value(&*o);
        o.mesh = m;
        o.texture = t;
        o.skin = sk;
        v
    };
    o.sim = sim;
    v.unwrap_or(Value::Null)
}

fn light_hash(o: &mut Object) -> u64 {
    hash_bytes(obj_value(o, false).to_string().as_bytes())
}

fn v3(a: [f32; 3]) -> Vec3 {
    vec3(a[0], a[1], a[2])
}

impl App {
    fn world_value(&self) -> Value {
        serde_json::json!({
            "frame_start": self.frame_start,
            "frame_end": self.frame_end,
            "fps": self.fps,
            "res": [self.res.0, self.res.1],
            "world_color": [self.world_color.r, self.world_color.g, self.world_color.b],
            "world_strength": self.world_strength,
            "physics": self.phys_world,
            "game": self.game_settings,
        })
    }

    fn apply_world_value(&mut self, w: &Value) {
        if let Some(v) = w["frame_start"].as_i64() {
            self.frame_start = v as i32;
        }
        if let Some(v) = w["frame_end"].as_i64() {
            self.frame_end = v as i32;
        }
        if let Some(v) = w["fps"].as_f64() {
            self.fps = v as f32;
        }
        if let Some(a) = w["res"].as_array() {
            if a.len() == 2 {
                self.res = (a[0].as_f64().unwrap_or(1920.0) as f32, a[1].as_f64().unwrap_or(1080.0) as f32);
            }
        }
        if let Some(a) = w["world_color"].as_array() {
            if a.len() == 3 {
                let f = |i: usize| a[i].as_f64().unwrap_or(0.05) as f32;
                self.world_color = Color::new(f(0), f(1), f(2), 1.0);
            }
        }
        if let Some(v) = w["world_strength"].as_f64() {
            self.world_strength = v as f32;
        }
        if let Ok(p) = serde_json::from_value(w["physics"].clone()) {
            self.phys_world = p;
        }
        if let Ok(g) = serde_json::from_value(w["game"].clone()) {
            self.game_settings = g;
        }
    }

    fn world_hash(&self) -> u64 {
        hash_bytes(self.world_value().to_string().as_bytes())
    }

    /// The object (uid) open in Edit/Sculpt/Paint/Pose mode here, if any.
    fn my_mode_object(&self) -> Option<u64> {
        let idx = self.edit.as_ref().map(|e| e.obj).or(self.sculpt_obj).or(self.paint_obj).or(self.rig.as_ref().map(|r| r.obj));
        idx.and_then(|i| self.scene.objects.get(i)).map(|o| o.uid)
    }

    // ------------------------------------------------------------------ host / join / leave

    /// Starts hosting (directly on port 9880, or through `relay` if given).
    pub fn net_host(&mut self, relay: Option<String>) -> Result<String, String> {
        self.net_leave();
        // To check the Discord logins of people who join.
        if self.account.key.is_empty() || self.account.require_login {
            self.account_fetch_key();
        }
        let (tx, rx) = channel();
        let (out, invite, status) = match relay.filter(|r| !r.trim().is_empty()) {
            None => {
                let listener = TcpListener::bind(("0.0.0.0", PORT)).map_err(|e| format!("Can't open port {PORT}: {e}"))?;
                let conns: Arc<Mutex<HashMap<u32, Sender<Arc<Vec<u8>>>>>> = Arc::new(Mutex::new(HashMap::new()));
                let c2 = conns.clone();
                let tx2 = tx.clone();
                std::thread::spawn(move || {
                    let mut next = 2u32;
                    for s in listener.incoming().flatten() {
                        let id = next;
                        next += 1;
                        let w = spawn_conn(s, id, tx2.clone());
                        c2.lock().unwrap().insert(id, w);
                        if tx2.send(Inbound::Joined(id)).is_err() {
                            break;
                        }
                    }
                });
                let ip = lan_ip();
                (Out::Direct(conns), ip.clone(), format!("Hosting on {ip} (port {PORT})"))
            }
            Some(relay) => {
                let room = room_code();
                let (otx, irx) = crate::wslink::open(&relay, "host", &room)?;
                let (wtx, wrx) = channel::<(u32, Arc<Vec<u8>>)>();
                std::thread::spawn(move || {
                    // Relay messages: [to u32][payload]; to = 0 → everyone.
                    while let Ok((to, f)) = wrx.recv() {
                        let mut b = Vec::with_capacity(f.len());
                        b.extend_from_slice(&to.to_le_bytes());
                        b.extend_from_slice(&f[4..]);
                        if otx.send(b).is_err() {
                            break;
                        }
                    }
                });
                let tx2 = tx.clone();
                std::thread::spawn(move || {
                    while let Ok(m) = irx.recv() {
                        match m {
                            crate::wslink::In::Msg(b) if b.len() >= 4 => {
                                let id = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                                let payload = b[4..].to_vec();
                                if id == 0 {
                                    // Control: {"joined": id} / {"left": id}
                                    let v: Value = serde_json::from_slice(&payload).unwrap_or(Value::Null);
                                    if let Some(j) = v["joined"].as_u64() {
                                        let _ = tx2.send(Inbound::Joined(j as u32));
                                    } else if let Some(l) = v["left"].as_u64() {
                                        let _ = tx2.send(Inbound::Left(l as u32));
                                    }
                                } else if tx2.send(Inbound::Data(id, payload)).is_err() {
                                    break;
                                }
                            }
                            crate::wslink::In::Msg(_) => {}
                            crate::wslink::In::Closed(e) => {
                                let _ = tx2.send(Inbound::Error(format!("Relay connection lost: {e}")));
                                break;
                            }
                        }
                    }
                });
                // On the built-in relay the code is just the room.
                let code = if relay.trim() == default_relay() { room.clone() } else { format!("{room}@{}", relay.trim()) };
                (Out::Relay(wtx), code.clone(), format!("Hosting game {room}"))
            }
        };
        let mut n = Net {
            role: Role::Host,
            my_id: 1,
            peers: Vec::new(),
            presence: HashMap::new(),
            chat: Vec::new(),
            status,
            ready: true,
            invite: invite.clone(),
            host_game: false,
            inbox: rx,
            out,
            known: HashMap::new(),
            world_hash: 0,
            pending: HashMap::new(),
            seq: 0,
            last_sync: 0.0,
            last_presence: 0.0,
            last_game: 0.0,
            game_sent: HashMap::new(),
            spawn_sent: HashSet::new(),
            welcome_pending: None,
            bytes_in: 0,
            bytes_out: 0,
        };
        // Everything that exists now is "known" (clients get it in Welcome).
        for o in &mut self.scene.objects {
            n.known.insert(o.uid, (light_hash(o), heavy_key(o)));
        }
        n.world_hash = self.world_hash();
        self.net = Some(n);
        self.net_system_chat(&format!("Session started. Invite code: {invite}"));
        Ok(invite)
    }

    /// Joins a session by invite code (connects in the background).
    pub fn net_join(&mut self, code: &str) {
        self.net_leave();
        let (room, addr) = parse_invite(code);
        let (tx, rx) = channel();
        let (wtx, wrx) = channel::<Arc<Vec<u8>>>();
        let name = self.player_name_or_default();
        let token = Some(self.account.token.clone()).filter(|t| !t.is_empty() && self.account.user.is_some());
        let relay = self.relay_or_default();
        std::thread::spawn(move || {
            let link = match &room {
                Some(room) => crate::wslink::open(addr.as_deref().unwrap_or(&relay), "join", room),
                None => connect(addr.as_deref().unwrap_or("")).and_then(crate::wslink::tcp_link),
            };
            let (otx, irx) = match link {
                Ok(l) => l,
                Err(e) => {
                    let _ = tx.send(Inbound::Error(e));
                    return;
                }
            };
            let hello = Msg::Hello { name, version: PROTOCOL, token };
            if otx.send(serde_json::to_vec(&hello).unwrap()).is_err() {
                let _ = tx.send(Inbound::Error("Connection closed".into()));
                return;
            }
            let _ = tx.send(Inbound::Ready);
            std::thread::spawn(move || {
                // Queued frames carry a length prefix; links frame messages themselves.
                while let Ok(f) = wrx.recv() {
                    if otx.send(f[4..].to_vec()).is_err() {
                        break;
                    }
                }
            });
            while let Ok(m) = irx.recv() {
                match m {
                    crate::wslink::In::Msg(b) => {
                        if tx.send(Inbound::Data(1, b)).is_err() {
                            break;
                        }
                    }
                    crate::wslink::In::Closed(_) => {
                        let _ = tx.send(Inbound::Left(1));
                        break;
                    }
                }
            }
        });
        self.net = Some(Net {
            role: Role::Client,
            my_id: 0,
            peers: Vec::new(),
            presence: HashMap::new(),
            chat: Vec::new(),
            status: format!("Connecting to {}...", code.trim()),
            ready: false,
            invite: code.trim().to_string(),
            host_game: false,
            inbox: rx,
            out: Out::Client(wtx),
            known: HashMap::new(),
            world_hash: 0,
            pending: HashMap::new(),
            seq: 0,
            last_sync: 0.0,
            last_presence: 0.0,
            last_game: 0.0,
            game_sent: HashMap::new(),
            spawn_sent: HashSet::new(),
            welcome_pending: None,
            bytes_in: 0,
            bytes_out: 0,
        });
    }

    /// Leaves (or, as host, ends) the session.
    pub fn net_leave(&mut self) {
        if let Some(n) = self.net.take() {
            if self.game.as_ref().map_or(false, |g| g.client) {
                self.net = None;
                self.game_stop(false);
            }
            drop(n);
            self.toast("Left the session");
        }
    }

    /// The relay for internet games: the one in Advanced, else the built-in one.
    pub fn relay_or_default(&self) -> String {
        let r = self.relay_addr.trim();
        if r.is_empty() {
            default_relay().to_string()
        } else {
            r.to_string()
        }
    }

    pub fn player_name_or_default(&self) -> String {
        if let Some(n) = self.account_name() {
            return n;
        }
        if self.player_name.trim().is_empty() {
            "Player".into()
        } else {
            self.player_name.trim().to_string()
        }
    }

    pub fn net_system_chat(&mut self, text: &str) {
        if let Some(n) = self.net.as_mut() {
            n.chat.push(ChatLine { from: "★".into(), text: text.to_string(), color: hex_col(0xffd84a), time: get_time() });
            if n.chat.len() > 200 {
                n.chat.remove(0);
            }
        } else if self.game.is_some() {
            self.toast(text.to_string());
        }
    }

    pub fn net_chat(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let Some(n) = self.net.as_mut() else { return };
        let me = n.my_id;
        match n.role {
            Role::Host => {
                let name = self.player_name_or_default();
                let n = self.net.as_mut().unwrap();
                n.chat.push(ChatLine { from: name, text: text.to_string(), color: peer_color(me), time: get_time() });
                n.broadcast(&Msg::Chat { from: me, text: text.to_string() }, 0);
            }
            Role::Client => n.send_to(1, &Msg::Chat { from: me, text: text.to_string() }),
        }
    }

    // ------------------------------------------------------------------ per frame

    /// Handles network messages and sends local changes (every frame).
    pub fn net_poll(&mut self) {
        if self.net.is_none() {
            return;
        }
        let mut msgs = Vec::new();
        {
            let n = self.net.as_mut().unwrap();
            while let Ok(ev) = n.inbox.try_recv() {
                msgs.push(ev);
                if msgs.len() > 2000 {
                    break;
                }
            }
        }
        for ev in msgs {
            match ev {
                Inbound::Ready => {
                    if let Some(n) = self.net.as_mut() {
                        n.status = "Connected - loading the scene...".into();
                    }
                }
                Inbound::Joined(_) => {}
                Inbound::Error(e) => {
                    let host = self.net.as_ref().map_or(false, |n| n.role == Role::Host);
                    self.toast(e.clone());
                    if !host {
                        self.net = None;
                        if self.game.as_ref().map_or(false, |g| g.client) {
                            self.game_stop(false);
                        }
                    } else if let Some(n) = self.net.as_mut() {
                        n.status = e;
                    }
                }
                Inbound::Left(id) => self.net_peer_left(id),
                Inbound::Data(from, b) => {
                    if let Some(n) = self.net.as_mut() {
                        n.bytes_in += b.len() as u64 + 4;
                    }
                    match serde_json::from_slice::<Msg>(&b) {
                        Ok(m) => self.net_handle(from, m),
                        Err(e) => eprintln!("net: bad message from {from}: {e}"),
                    }
                }
            }
            if self.net.is_none() {
                return;
            }
        }
        if let Some(w) = self.net.as_mut().and_then(|n| n.welcome_pending.take()) {
            self.net_apply_welcome(*w);
        }
        let now = get_time();
        let (ready, last_sync, last_presence, last_game) = {
            let n = self.net.as_ref().unwrap();
            (n.ready, n.last_sync, n.last_presence, n.last_game)
        };
        if !ready {
            return;
        }
        let playing = self.game.is_some() || self.phys.is_some();
        if !playing && now - last_sync > 0.1 {
            self.net.as_mut().unwrap().last_sync = now;
            self.net_scan();
        }
        if now - last_presence > 0.2 {
            self.net.as_mut().unwrap().last_presence = now;
            self.net_send_presence();
        }
        if self.game.is_some() && now - last_game > 0.05 {
            self.net.as_mut().unwrap().last_game = now;
            self.net_game_tick();
        }
    }

    fn net_peer_left(&mut self, id: u32) {
        let Some(n) = self.net.as_mut() else { return };
        match n.role {
            Role::Client => {
                self.toast("Disconnected from the host");
                self.net = None;
                if self.game.as_ref().map_or(false, |g| g.client) {
                    self.game_stop(false);
                }
            }
            Role::Host => {
                if let Out::Direct(m) = &n.out {
                    m.lock().unwrap().remove(&id);
                }
                let name = n.peer_name(id);
                let had = n.peers.iter().any(|p| p.id == id);
                n.peers.retain(|p| p.id != id);
                n.presence.remove(&id);
                if had {
                    n.broadcast(&Msg::Leave { id }, 0);
                    self.net_system_chat(&format!("{name} left"));
                }
                if let Some(g) = self.game.as_mut() {
                    g.players.retain(|p| p.id != id);
                }
            }
        }
    }

    fn net_handle(&mut self, conn: u32, m: Msg) {
        let role = self.net.as_ref().unwrap().role;
        match (role, m) {
            // ---------------- host side
            (Role::Host, Msg::Hello { name, version, token }) => {
                let n = self.net.as_mut().unwrap();
                if version != PROTOCOL {
                    n.send_to(conn, &Msg::Reject { reason: format!("Different NexusWorks version (protocol {version}, host has {PROTOCOL}). Update both apps.") });
                    return;
                }
                if n.peers.len() + 1 >= self.game_settings.max_players.max(2) as usize {
                    let n = self.net.as_mut().unwrap();
                    n.send_to(conn, &Msg::Reject { reason: "The session is full".into() });
                    return;
                }
                let discord = token.as_deref().and_then(|t| self.account_verify(t));
                if discord.is_none() && self.account.require_login {
                    let n = self.net.as_mut().unwrap();
                    let reason = if token.is_some() {
                        "Your Discord login couldn't be checked - log in again with the same server as the host (Multiplayer > More options > Log in with Discord)"
                    } else {
                        "This session needs a Discord login: Multiplayer > More options > Log in with Discord, then join again"
                    };
                    n.send_to(conn, &Msg::Reject { reason: reason.into() });
                    return;
                }
                let mut name = match &discord {
                    Some(u) => u.name.clone(),
                    None => name.trim().chars().take(24).collect::<String>(),
                };
                if name.is_empty() {
                    name = format!("Player {conn}");
                }
                let info = PeerInfo { id: conn, name: name.clone(), discord };
                let mut peers = vec![PeerInfo { id: 1, name: self.player_name_or_default(), discord: self.account.user.clone() }];
                peers.extend(self.net.as_ref().unwrap().peers.iter().cloned());
                // The full scene at rest (positions before any playtest).
                let scene = self.scene_at_rest();
                let mut objects = Vec::with_capacity(scene.objects.len());
                for mut o in scene.objects {
                    let uid = o.uid;
                    objects.push(NetObj { uid, full: true, obj: obj_value(&mut o, true), seq: 0 });
                }
                let world = self.world_value();
                let game = self.game.is_some();
                let n = self.net.as_mut().unwrap();
                n.send_to(conn, &Msg::Welcome { id: conn, peers, objects, world, game });
                n.broadcast(&Msg::Peer { info: info.clone() }, conn);
                n.peers.push(info);
                if game {
                    n.game_sent.clear();
                    n.spawn_sent.clear();
                }
                self.net_system_chat(&format!("{name} joined"));
                if self.discord_announce {
                    let title = self.game_settings.title.clone();
                    self.discord_post(format!("👋 **{name}** joined the NexusWorks session for **{title}**"));
                }
            }
            (Role::Host, Msg::Obj { o, .. }) => {
                let lock = self.net_locked_by_other(o.uid, conn);
                if !lock {
                    self.net_apply_obj(&o);
                }
                let n = self.net.as_mut().unwrap();
                // Echo to everyone, including the sender (keeps all copies in step).
                n.broadcast(&Msg::Obj { from: conn, o }, 0);
            }
            (Role::Host, Msg::Del { uids, seq, .. }) => {
                self.net_apply_del(&uids);
                self.net.as_mut().unwrap().broadcast(&Msg::Del { from: conn, uids, seq }, 0);
            }
            (Role::Host, Msg::World { world, seq, .. }) => {
                self.apply_world_value(&world);
                let h = self.world_hash();
                let n = self.net.as_mut().unwrap();
                n.world_hash = h;
                n.broadcast(&Msg::World { from: conn, world, seq }, 0);
            }
            (Role::Host, Msg::Presence { p, .. }) => {
                let n = self.net.as_mut().unwrap();
                n.presence.insert(conn, p.clone());
                n.broadcast(&Msg::Presence { from: conn, p }, conn);
            }
            (Role::Host, Msg::Chat { text, .. }) => {
                let text: String = text.chars().take(300).collect();
                let n = self.net.as_mut().unwrap();
                let name = n.peer_name(conn);
                n.chat.push(ChatLine { from: name, text: text.clone(), color: peer_color(conn), time: get_time() });
                n.broadcast(&Msg::Chat { from: conn, text }, 0);
            }
            (Role::Host, Msg::PState { s, .. }) => {
                let name = self.net.as_ref().unwrap().peer_name(conn);
                if let Some(g) = self.game.as_mut() {
                    let p = match g.players.iter_mut().position(|p| p.id == conn) {
                        Some(i) => &mut g.players[i],
                        None => {
                            g.players.push(Player::new(conn, name, peer_color(conn), v3(s.pos), false));
                            g.players.last_mut().unwrap()
                        }
                    };
                    p.target = v3(s.pos);
                    p.vel = v3(s.vel);
                    p.target_yaw = s.yaw;
                    p.dead = if s.dead { 1.0 } else { 0.0 };
                    p.won = s.won || p.won;
                }
            }
            (Role::Host, Msg::Touch { uid, .. }) => {
                let Some(mut g) = self.game.take() else { return };
                let bs = self.scene.objects.iter().find(|o| o.uid == uid).map(|o| o.behaviors.clone());
                let near = match (g.players.iter().find(|p| p.id == conn), self.scene.objects.iter().find(|o| o.uid == uid)) {
                    (Some(p), Some(o)) => p.pos.distance(o.matrix().transform_point3(Vec3::ZERO)) < 4.0 + o.scale.max_element() * 2.0,
                    _ => false,
                };
                if let (Some(bs), true) = (bs, near) {
                    self.game_touch(&mut g, conn, uid, bs, false);
                }
                self.game = Some(g);
                for (uid, player) in std::mem::take(&mut self.pending_touch) {
                    self.scripts_event(crate::script::ScriptEv::Touched { uid, player });
                }
            }
            // ---------------- client side
            (Role::Client, Msg::Welcome { id, peers, objects, world, game }) => {
                let n = self.net.as_mut().unwrap();
                n.welcome_pending = Some(Box::new(Msg::Welcome { id, peers, objects, world, game }));
            }
            (Role::Client, Msg::Reject { reason }) => {
                self.toast(format!("Can't join: {reason}"));
                self.net = None;
            }
            (Role::Client, Msg::Peer { info }) => {
                let n = self.net.as_mut().unwrap();
                let name = info.name.clone();
                n.peers.retain(|p| p.id != info.id);
                n.peers.push(info);
                self.net_system_chat(&format!("{name} joined"));
            }
            (Role::Client, Msg::Leave { id }) => {
                let n = self.net.as_mut().unwrap();
                let name = n.peer_name(id);
                n.peers.retain(|p| p.id != id);
                n.presence.remove(&id);
                self.net_system_chat(&format!("{name} left"));
                if let Some(g) = self.game.as_mut() {
                    g.players.retain(|p| p.id != id);
                }
            }
            (Role::Client, Msg::Obj { from, o }) => {
                let n = self.net.as_mut().unwrap();
                let mine = from == n.my_id;
                match n.pending.get(&o.uid).copied() {
                    // My own change coming back: acknowledged.
                    Some(seq) if mine && o.seq >= seq => {
                        n.pending.remove(&o.uid);
                    }
                    // Older echo of mine, or someone else's change while mine is on its way: mine wins.
                    Some(_) => return,
                    None => {}
                }
                if self.my_mode_object() == Some(o.uid) && !mine {
                    return;
                }
                self.net_apply_obj(&o);
            }
            (Role::Client, Msg::Del { uids, .. }) => self.net_apply_del(&uids),
            (Role::Client, Msg::World { from, world, seq }) => {
                let n = self.net.as_mut().unwrap();
                if let Some(p) = n.pending.get(&0).copied() {
                    if from == n.my_id && seq >= p {
                        n.pending.remove(&0);
                    } else {
                        return;
                    }
                }
                self.apply_world_value(&world);
                let h = self.world_hash();
                self.net.as_mut().unwrap().world_hash = h;
            }
            (Role::Client, Msg::Presence { from, p }) => {
                self.net.as_mut().unwrap().presence.insert(from, p);
            }
            (Role::Client, Msg::Chat { from, text }) => {
                let n = self.net.as_mut().unwrap();
                let name = if from == 1 { n.peer_name(1) } else { n.peer_name(from) };
                let name = if from == n.my_id { self.player_name_or_default() } else { name };
                let n = self.net.as_mut().unwrap();
                n.chat.push(ChatLine { from: name, text, color: peer_color(from), time: get_time() });
                if n.chat.len() > 200 {
                    n.chat.remove(0);
                }
            }
            (Role::Client, Msg::GameStart { .. }) => {
                self.net.as_mut().unwrap().host_game = true;
                if self.game.is_none() {
                    self.game_start(true);
                }
            }
            (Role::Client, Msg::GameStop { .. }) => {
                self.net.as_mut().unwrap().host_game = false;
                if self.game.is_some() {
                    self.game_stop(false);
                }
            }
            (Role::Client, Msg::GState { s }) => self.net_apply_gstate(s),
            (Role::Client, Msg::Kill { id }) => {
                if let Some(mut g) = self.game.take() {
                    self.game_kill(&mut g, id, true);
                    self.game = Some(g);
                }
            }
            _ => {}
        }
    }

    fn net_locked_by_other(&self, uid: u64, sender: u32) -> bool {
        // The host is editing it in a mode: the host's copy wins.
        sender != 1 && self.my_mode_object() == Some(uid)
    }

    fn net_apply_welcome(&mut self, m: Msg) {
        let Msg::Welcome { id, peers, objects, world, game } = m else { return };
        if self.phys.is_some() {
            self.phys_stop_quiet();
        }
        self.exit_modes();
        self.push_undo();
        self.scene.objects.clear();
        self.scene.active = None;
        for no in &objects {
            if let Ok(mut o) = serde_json::from_value::<Object>(no.obj.clone()) {
                o.uid = no.uid;
                o.touch();
                self.scene.objects.push(o);
            }
        }
        self.apply_world_value(&world);
        self.current_file = None;
        let wh = self.world_hash();
        let n = self.net.as_mut().unwrap();
        n.my_id = id;
        n.peers = peers.into_iter().filter(|p| p.id != id).collect();
        n.ready = true;
        n.host_game = game;
        let host_name = n.peer_name(1);
        n.status = format!("In {host_name}'s session");
        n.known.clear();
        for o in &mut self.scene.objects {
            let k = (light_hash(o), heavy_key(o));
            self.net.as_mut().unwrap().known.insert(o.uid, k);
        }
        self.net.as_mut().unwrap().world_hash = wh;
        self.toast(format!("Joined {host_name}'s session"));
        self.net_system_chat(&format!("You joined {host_name}'s session"));
        if game {
            self.game_start(true);
        }
    }

    fn net_apply_obj(&mut self, no: &NetObj) {
        let Ok(mut incoming) = serde_json::from_value::<Object>(no.obj.clone()) else { return };
        incoming.uid = no.uid;
        match self.scene.objects.iter().position(|o| o.uid == no.uid) {
            Some(i) => {
                let cur = &mut self.scene.objects[i];
                incoming.selected = cur.selected;
                if no.full {
                    incoming.touch();
                    incoming.tex_rev = crate::scene::next_id();
                } else {
                    incoming.mesh = cur.mesh.take();
                    incoming.texture = cur.texture.take();
                    incoming.skin = cur.skin.take();
                    incoming.rev = cur.rev;
                    incoming.tex_rev = cur.tex_rev;
                    if incoming.modifiers.len() != cur.modifiers.len() || incoming.smooth != cur.smooth {
                        incoming.touch();
                    }
                }
                *cur = incoming;
            }
            None => {
                if !no.full {
                    return;
                }
                incoming.touch();
                incoming.selected = false;
                self.scene.objects.push(incoming);
            }
        }
        if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == no.uid) {
            let k = (light_hash(o), heavy_key(o));
            self.net.as_mut().unwrap().known.insert(no.uid, k);
        }
    }

    fn net_apply_del(&mut self, uids: &[u64]) {
        if !self.scene.objects.iter().any(|o| uids.contains(&o.uid)) {
            return;
        }
        if self.my_mode_object().map_or(false, |u| uids.contains(&u)) {
            self.exit_modes();
        }
        let active_uid = self.scene.active.and_then(|i| self.scene.objects.get(i)).map(|o| o.uid);
        // Anything else that holds an index: leave modes first.
        if self.mode() != crate::sculpt::Mode::Object {
            self.exit_modes();
        }
        self.scene.objects.retain(|o| !uids.contains(&o.uid));
        self.scene.active = active_uid.and_then(|u| self.scene.objects.iter().position(|o| o.uid == u));
        let n = self.net.as_mut().unwrap();
        for u in uids {
            n.known.remove(u);
        }
    }

    /// Sends objects and settings that changed since last time.
    fn net_scan(&mut self) {
        let role = self.net.as_ref().unwrap().role;
        let me = self.net.as_ref().unwrap().my_id;
        let mut out = Vec::new();
        let mut present = HashSet::new();
        for o in self.scene.objects.iter_mut() {
            present.insert(o.uid);
            let lh = light_hash(o);
            let hk = heavy_key(o);
            let n = self.net.as_mut().unwrap();
            match n.known.get(&o.uid) {
                Some(&(l, h)) if l == lh && h == hk => {}
                prev => {
                    let full = prev.map_or(true, |&(_, h)| h != hk);
                    let seq = n.next_seq();
                    n.known.insert(o.uid, (lh, hk));
                    out.push(NetObj { uid: o.uid, full, obj: obj_value(o, full), seq });
                }
            }
        }
        let n = self.net.as_mut().unwrap();
        let gone: Vec<u64> = n.known.keys().filter(|u| !present.contains(u)).copied().collect();
        for o in out {
            if role == Role::Client {
                n.pending.insert(o.uid, o.seq);
            }
            n.broadcast(&Msg::Obj { from: me, o }, 0);
        }
        if !gone.is_empty() {
            for u in &gone {
                n.known.remove(u);
            }
            let seq = n.next_seq();
            n.broadcast(&Msg::Del { from: me, uids: gone, seq }, 0);
        }
        let wh = self.world_hash();
        let n = self.net.as_mut().unwrap();
        if wh != n.world_hash {
            n.world_hash = wh;
            let seq = n.next_seq();
            if role == Role::Client {
                n.pending.insert(0, seq);
            }
            let world = self.world_value();
            self.net.as_mut().unwrap().broadcast(&Msg::World { from: me, world, seq }, 0);
        }
    }

    fn net_send_presence(&mut self) {
        let rv_eye = self.view.eye();
        let p = Presence {
            sel: self.scene.objects.iter().filter(|o| o.selected).map(|o| o.uid).collect(),
            mode: format!("{:?}", self.mode()),
            eye: rv_eye.to_array(),
            target: self.view.target.to_array(),
            editing: self.my_mode_object(),
            playing: self.game.is_some(),
        };
        let n = self.net.as_mut().unwrap();
        let me = n.my_id;
        n.broadcast(&Msg::Presence { from: me, p }, 0);
    }

    // ------------------------------------------------------------------ networked games

    /// Called when Play starts here (host: tell everyone).
    pub fn net_game_started(&mut self) {
        let Some(n) = self.net.as_mut() else { return };
        if n.role == Role::Host {
            n.host_game = true;
            n.game_sent.clear();
            n.spawn_sent.clear();
            n.broadcast(&Msg::GameStart { from: 1 }, 0);
            // Add everyone as players (positions arrive with their first update).
            let peers = n.peers.clone();
            if let Some(g) = self.game.as_mut() {
                for p in peers {
                    if !g.players.iter().any(|q| q.id == p.id) {
                        let at = g.players.first().map_or(Vec3::ZERO, |q| q.spawn);
                        g.players.push(Player::new(p.id, p.name, peer_color(p.id), at, false));
                    }
                }
            }
        }
    }

    pub fn net_game_stopped(&mut self) {
        let Some(n) = self.net.as_mut() else { return };
        if n.role == Role::Host {
            n.host_game = false;
            n.broadcast(&Msg::GameStop { from: 1 }, 0);
        }
    }

    /// Host: kill a network player (from a script).
    pub fn net_kill_player(&mut self, id: u32) {
        if let Some(n) = self.net.as_mut() {
            if n.role == Role::Host {
                n.send_to(id, &Msg::Kill { id });
            }
        }
    }

    fn net_game_tick(&mut self) {
        let role = self.net.as_ref().unwrap().role;
        let me = self.net.as_ref().unwrap().my_id;
        match role {
            Role::Client => {
                let Some(g) = self.game.as_mut() else { return };
                let touches = std::mem::take(&mut g.touch_out);
                let s = g.local().map(|p| PlayerNet { pos: p.pos.to_array(), vel: p.vel.to_array(), yaw: p.yaw, dead: p.dead > 0.0, won: p.won });
                let n = self.net.as_mut().unwrap();
                if let Some(s) = s {
                    n.send_to(1, &Msg::PState { from: me, s });
                }
                for uid in touches {
                    n.send_to(1, &Msg::Touch { from: me, uid });
                }
            }
            Role::Host => {
                let Some(g) = self.game.as_mut() else { return };
                let events = std::mem::take(&mut g.events);
                let players: Vec<PlayerSnap> = g
                    .players
                    .iter()
                    .map(|p| PlayerSnap { id: p.id, name: p.name.clone(), pos: p.pos.to_array(), yaw: p.yaw, score: p.score, dead: p.dead > 0.0, won: p.won })
                    .collect();
                let spawned = g.spawned.clone();
                let time = g.time;
                let over = g.over.clone();
                let n = self.net.as_mut().unwrap();
                let mut objs = Vec::new();
                let mut spawn = Vec::new();
                for o in self.scene.objects.iter_mut() {
                    let m = o.matrix();
                    let (sc, q, t) = m.to_scale_rotation_translation();
                    let (z, y, x) = q.to_euler(EulerRot::ZYX);
                    let k = [t.x, t.y, t.z, x.to_degrees(), y.to_degrees(), z.to_degrees(), sc.x, sc.y, sc.z];
                    if spawned.contains(&o.uid) && !n.spawn_sent.contains(&o.uid) {
                        n.spawn_sent.insert(o.uid);
                        spawn.push(NetObj { uid: o.uid, full: true, obj: obj_value(o, true), seq: 0 });
                    }
                    let changed = match n.game_sent.get(&o.uid) {
                        Some((prev, vis)) => *vis != o.visible || prev.iter().zip(k.iter()).any(|(a, b)| (a - b).abs() > 1e-3),
                        None => true,
                    };
                    if changed {
                        n.game_sent.insert(o.uid, (k, o.visible));
                        objs.push((o.uid, k, o.visible));
                    }
                }
                let s = GameNet { time, players, objs, spawn, events, over };
                n.broadcast(&Msg::GState { s }, 0);
            }
        }
    }

    fn net_apply_gstate(&mut self, s: GameNet) {
        let me = self.net.as_ref().map_or(0, |n| n.my_id);
        let Some(mut g) = self.game.take() else { return };
        g.time = s.time;
        for no in &s.spawn {
            if let Ok(mut o) = serde_json::from_value::<Object>(no.obj.clone()) {
                if !self.scene.objects.iter().any(|x| x.uid == no.uid) {
                    o.uid = no.uid;
                    o.touch();
                    g.spawned.push(no.uid);
                    self.scene.objects.push(o);
                }
            }
        }
        for (uid, k, vis) in &s.objs {
            if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == *uid) {
                o.sim = None;
                o.pos = vec3(k[0], k[1], k[2]);
                o.rot = vec3(k[3], k[4], k[5]);
                o.scale = vec3(k[6], k[7], k[8]);
                o.visible = *vis;
            }
        }
        for ps in &s.players {
            if ps.id == me {
                if let Some(p) = g.local_mut() {
                    p.score = ps.score;
                    if ps.won {
                        p.won = true;
                    }
                }
                continue;
            }
            match g.players.iter_mut().find(|p| p.id == ps.id) {
                Some(p) => {
                    p.target = v3(ps.pos);
                    p.target_yaw = ps.yaw;
                    p.score = ps.score;
                    p.dead = if ps.dead { 1.0 } else { 0.0 };
                    p.won = ps.won;
                    p.name = ps.name.clone();
                }
                None => {
                    let mut p = Player::new(ps.id, ps.name.clone(), peer_color(ps.id), v3(ps.pos), false);
                    p.yaw = ps.yaw;
                    p.score = ps.score;
                    g.players.push(p);
                }
            }
        }
        g.players.retain(|p| p.local || s.players.iter().any(|q| q.id == p.id));
        for e in s.events {
            match e {
                GameEvent::Sound { s, .. } => {
                    if self.phys_world.sound {
                        self.play_sound(s, 0.9);
                    }
                }
                GameEvent::Fx { k, at } => {
                    if self.phys_world.vfx {
                        if k == crate::physics::ImpactFx::Explosion {
                            self.fx.explosion(at, 1.0);
                        } else {
                            self.fx.impact(k, at, Vec3::Z, 6.0);
                        }
                    }
                }
                GameEvent::Banner { text, secs } => g.banner = Some((text, secs)),
                GameEvent::Over { text } => g.over = Some(text),
            }
        }
        if s.over.is_some() {
            g.over = s.over;
        }
        self.game = Some(g);
    }

    // ------------------------------------------------------------------ presence drawing

    /// Other people's cameras and selections in the editor viewport.
    pub fn draw_presence(&self, rv: &crate::app::RenderView) {
        let Some(n) = &self.net else { return };
        let s = self.s();
        let fs = self.fs();
        for (id, p) in &n.presence {
            if *id == n.my_id {
                continue;
            }
            let col = peer_color(*id);
            let name = n.peer_name(*id);
            // Their camera.
            let eye = v3(p.eye);
            let tgt = v3(p.target);
            if let (Some(e), Some(t)) = (rv.project(eye), rv.project(eye + (tgt - eye).normalize_or_zero() * 0.8)) {
                draw_line(e.x, e.y, t.x, t.y, 2.0 * s, col);
                draw_circle(e.x, e.y, 7.0 * s, col);
                draw_circle(e.x, e.y, 4.0 * s, WHITE);
                self.fonts.draw(&name, e.x + 10.0 * s, e.y - 8.0 * s, fs * 0.9, col);
            }
            // Their selection.
            for uid in &p.sel {
                if let Some(o) = self.scene.objects.iter().find(|o| o.uid == *uid && o.visible) {
                    if let Some(sp) = rv.project(o.matrix().transform_point3(Vec3::ZERO)) {
                        let label = if p.editing == Some(*uid) { format!("{name} (editing)") } else { name.clone() };
                        let w = self.fonts.width(&label, fs * 0.85) + 12.0 * s;
                        let r = Rect::new(sp.x - w / 2.0, sp.y - 30.0 * s, w, 18.0 * s);
                        crate::gfx::round_rect(r, 5.0 * s, col);
                        self.fonts.draw_centered(&label, r.center().x, r.center().y, fs * 0.85, WHITE);
                        draw_circle_lines(sp.x, sp.y, 9.0 * s, 2.0 * s, col);
                    }
                }
            }
        }
    }
}

fn hex_col(h: u32) -> Color {
    Color::from_rgba((h >> 16) as u8, (h >> 8) as u8, h as u8, 255)
}

// ------------------------------------------------------------------ Discord

/// Sends a message to the Discord channel webhook (in the background).
impl App {
    pub fn discord_post(&mut self, text: String) {
        let url = self.discord_webhook.trim().to_string();
        if url.is_empty() {
            self.toast("Add a Discord webhook in Multiplayer > More options first");
            return;
        }
        if !(url.starts_with("https://discord.com/api/webhooks/") || url.starts_with("https://discordapp.com/api/webhooks/") || url.starts_with("https://ptb.discord.com/api/webhooks/") || url.starts_with("https://canary.discord.com/api/webhooks/")) {
            self.toast("That doesn't look like a Discord webhook URL");
            return;
        }
        let tx = self.discord_tx.clone();
        std::thread::spawn(move || {
            let body = serde_json::json!({ "content": text, "username": "NexusWorks", "allowed_mentions": { "parse": [] } });
            let r = ureq::post(&url).timeout(Duration::from_secs(10)).set("Content-Type", "application/json").send_string(&body.to_string());
            let msg = match r {
                Ok(_) => "Posted to Discord".to_string(),
                Err(ureq::Error::Status(code, _)) => format!("Discord refused the post (HTTP {code}) - check the webhook"),
                Err(e) => format!("Couldn't reach Discord: {e}"),
            };
            let _ = tx.send(msg);
        });
    }

    pub fn discord_poll(&mut self) {
        while let Ok(m) = self.discord_rx.try_recv() {
            self.toast(m);
        }
    }

    /// The invite message for Discord.
    pub fn discord_invite_text(&self) -> String {
        let code = self.net.as_ref().map(|n| n.invite.clone()).unwrap_or_default();
        let lan = !code.contains('@');
        format!(
            "🎮 **{}** is hosting **{}** in NexusWorks!\nJoin: open NexusWorks → **Multiplayer** → enter the game code `{}`{}",
            match &self.net {
                Some(n) if n.role == Role::Client => n.peer_name(1),
                _ => self.player_name_or_default(),
            },
            self.game_settings.title,
            code,
            if lan { "\n(on the same Wi-Fi)" } else { "" }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_parse() {
        assert_eq!(parse_invite("192.168.1.5"), (None, Some("192.168.1.5:9880".into())));
        assert_eq!(parse_invite("10.0.0.2:1234"), (None, Some("10.0.0.2:1234".into())));
        assert_eq!(parse_invite("abc123@relay.example.com"), (Some("ABC123".into()), Some("relay.example.com".into())));
        assert_eq!(parse_invite("nexus://ROOM@1.2.3.4:7000/"), (Some("ROOM".into()), Some("1.2.3.4:7000".into())));
        assert_eq!(parse_invite(" k7m2qx "), (Some("K7M2QX".into()), None));
    }

    #[test]
    fn messages_round_trip() {
        let m = Msg::Obj { from: 2, o: NetObj { uid: 9, full: false, obj: serde_json::json!({"a":1}), seq: 3 } };
        let f = Net::frame(&m);
        let n = u32::from_le_bytes([f[0], f[1], f[2], f[3]]) as usize;
        assert_eq!(n, f.len() - 4);
        let back: Msg = serde_json::from_slice(&f[4..]).unwrap();
        assert!(matches!(back, Msg::Obj { from: 2, o } if o.uid == 9 && o.seq == 3));
    }

    #[test]
    fn light_value_skips_mesh() {
        let mut o = Object::new("Cube".into(), crate::scene::Kind::Cube);
        let light = obj_value(&mut o, false);
        assert!(light["mesh"].is_null());
        assert!(o.mesh.is_some());
        let full = obj_value(&mut o, true);
        assert!(!full["mesh"].is_null());
        let h1 = light_hash(&mut o);
        o.pos.x += 1.0;
        assert_ne!(h1, light_hash(&mut o));
    }
}
