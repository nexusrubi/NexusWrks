//! nexus-relay: lets NexusWorks players meet over the internet.
//!
//! The host opens a room (`{"relay":"host","room":"ABC123"}`), players join it
//! (`{"relay":"join","room":"ABC123"}`). After that the relay only forwards
//! frames: a player's frames go to the host prefixed with the player's id, and
//! the host's `[to][payload]` frames go to one player (`to` = id) or all (`to` = 0).
//! Id 0 from the relay is a control message: `{"joined":id}` / `{"left":id}`.
//!
//! Every frame is `[u32 little-endian length][bytes]`.
//!
//! Usage: `nexus-relay [port]` (default 9881, or the PORT environment variable).
//! Discord login: see `auth.rs` (DISCORD_CLIENT_ID, DISCORD_CLIENT_SECRET, PUBLIC_URL).

mod auth;

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_FRAME: usize = 64 * 1024 * 1024;
const MAX_ROOMS: usize = 2000;
const MAX_PLAYERS: usize = 64;

type Frame = Arc<Vec<u8>>;

struct Room {
    host: Sender<Frame>,
    #[allow(dead_code)]
    host_sock: TcpStream,
    players: HashMap<u32, (Sender<Frame>, TcpStream)>,
    next_id: u32,
}

type Rooms = Arc<Mutex<HashMap<String, Room>>>;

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

fn frame(body: &[u8]) -> Frame {
    let mut f = Vec::with_capacity(body.len() + 4);
    f.extend_from_slice(&(body.len() as u32).to_le_bytes());
    f.extend_from_slice(body);
    Arc::new(f)
}

fn tagged(id: u32, payload: &[u8]) -> Frame {
    let mut b = Vec::with_capacity(payload.len() + 4);
    b.extend_from_slice(&id.to_le_bytes());
    b.extend_from_slice(payload);
    frame(&b)
}

/// A writer thread per socket so one slow player can't stall the room.
fn writer(mut s: TcpStream) -> Sender<Frame> {
    let (tx, rx) = channel::<Frame>();
    std::thread::spawn(move || {
        while let Ok(f) = rx.recv() {
            if s.write_all(&f).is_err() {
                let _ = s.shutdown(Shutdown::Both);
                break;
            }
        }
    });
    tx
}

fn valid_room(r: &str) -> bool {
    (3..=16).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric())
}

fn handle(mut s: TcpStream, rooms: Rooms) {
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let peer = s.peer_addr().map(|a| a.to_string()).unwrap_or_default();
    let reply = |s: &mut TcpStream, v: Value| {
        let _ = s.write_all(&frame(v.to_string().as_bytes()));
    };
    let hello: Value = match read_frame(&mut s).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(v) => v,
        None => return,
    };
    let _ = s.set_read_timeout(None);
    let room = hello["room"].as_str().unwrap_or("").to_ascii_uppercase();
    if !valid_room(&room) {
        reply(&mut s, json!({"ok": false, "error": "Bad room code"}));
        return;
    }
    match hello["relay"].as_str() {
        Some("host") => {
            let Ok(ws) = s.try_clone() else { return };
            {
                let mut r = rooms.lock().unwrap();
                if r.contains_key(&room) {
                    reply(&mut s, json!({"ok": false, "error": "That room is already in use - try again"}));
                    return;
                }
                if r.len() >= MAX_ROOMS {
                    reply(&mut s, json!({"ok": false, "error": "The relay is full"}));
                    return;
                }
                reply(&mut s, json!({"ok": true}));
                let host_sock = s.try_clone().expect("clone");
                r.insert(room.clone(), Room { host: writer(ws), host_sock, players: HashMap::new(), next_id: 2 });
            }
            println!("room {room} opened by {peer}");
            // Host → players.
            loop {
                let Ok(b) = read_frame(&mut s) else { break };
                if b.len() < 4 {
                    continue;
                }
                let to = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                let f = frame(&b[4..]);
                let r = rooms.lock().unwrap();
                let Some(room) = r.get(&room) else { break };
                if to == 0 {
                    for (tx, _) in room.players.values() {
                        let _ = tx.send(f.clone());
                    }
                } else if let Some((tx, _)) = room.players.get(&to) {
                    let _ = tx.send(f);
                }
            }
            // Host gone: close the room.
            if let Some(room_v) = rooms.lock().unwrap().remove(&room) {
                for (_, (_, sock)) in room_v.players {
                    let _ = sock.shutdown(Shutdown::Both);
                }
            }
            println!("room {room} closed");
        }
        Some("join") => {
            let id = {
                let mut r = rooms.lock().unwrap();
                let Some(rm) = r.get_mut(&room) else {
                    reply(&mut s, json!({"ok": false, "error": "No session with that code (is the host still hosting?)"}));
                    return;
                };
                if rm.players.len() >= MAX_PLAYERS {
                    reply(&mut s, json!({"ok": false, "error": "That session is full"}));
                    return;
                }
                let id = rm.next_id;
                rm.next_id += 1;
                reply(&mut s, json!({"ok": true}));
                let (Ok(ws), Ok(sock)) = (s.try_clone(), s.try_clone()) else { return };
                rm.players.insert(id, (writer(ws), sock));
                let _ = rm.host.send(tagged(0, json!({"joined": id}).to_string().as_bytes()));
                id
            };
            // Player → host.
            loop {
                let Ok(b) = read_frame(&mut s) else { break };
                let r = rooms.lock().unwrap();
                let Some(rm) = r.get(&room) else { break };
                let _ = rm.host.send(tagged(id, &b));
            }
            let mut r = rooms.lock().unwrap();
            if let Some(rm) = r.get_mut(&room) {
                rm.players.remove(&id);
                let _ = rm.host.send(tagged(0, json!({"left": id}).to_string().as_bytes()));
            }
        }
        _ => reply(&mut s, json!({"ok": false, "error": "Unknown request"})),
    }
    let _ = s.shutdown(Shutdown::Both);
}

fn main() {
    let port: u16 = std::env::args().nth(1).or_else(|| std::env::var("PORT").ok()).and_then(|p| p.parse().ok()).unwrap_or(9881);
    let listener = TcpListener::bind(("0.0.0.0", port)).unwrap_or_else(|e| {
        eprintln!("can't listen on port {port}: {e}");
        std::process::exit(1);
    });
    println!("nexus-relay listening on port {port}");
    match auth::Auth::from_env() {
        Some(a) => {
            std::thread::spawn(move || auth::run(a));
        }
        None => println!("Discord login is off (set DISCORD_CLIENT_ID, DISCORD_CLIENT_SECRET and PUBLIC_URL to turn it on)"),
    }
    let rooms: Rooms = Arc::new(Mutex::new(HashMap::new()));
    for s in listener.incoming().flatten() {
        let rooms = rooms.clone();
        std::thread::spawn(move || handle(s, rooms));
    }
}

