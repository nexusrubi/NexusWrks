//! One message-based connection to a multiplayer relay, over a WebSocket
//! (`wss://...`, e.g. the Cloudflare Worker in `relay-worker/`) or the plain TCP
//! relay (`nexus-relay`, frames are `[u32 length][bytes]`).
//!
//! `open` connects, says who we are (`host` / `join` a room) and waits for the
//! relay's yes; then messages go out through the Sender and come in through the
//! Receiver, each as whole payloads.

use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum In {
    Msg(Vec<u8>),
    Closed(String),
}

pub type Link = (Sender<Vec<u8>>, Receiver<In>);

/// Is this relay address a WebSocket one?
pub fn is_ws(relay: &str) -> bool {
    let r = relay.trim().to_ascii_lowercase();
    r.starts_with("ws://") || r.starts_with("wss://") || r.starts_with("http://") || r.starts_with("https://") || r.contains(".workers.dev")
}

/// `https://x`, `x.workers.dev` → `wss://x` (no trailing slash).
pub fn ws_base(relay: &str) -> String {
    let r = relay.trim().trim_end_matches('/');
    let lower = r.to_ascii_lowercase();
    if lower.starts_with("ws://") || lower.starts_with("wss://") {
        r.to_string()
    } else if let Some(rest) = r.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = r.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        format!("wss://{r}")
    }
}

fn tcp(host: &str, port: u16) -> Result<TcpStream, String> {
    let addr = format!("{host}:{port}");
    let addrs: Vec<_> = addr.to_socket_addrs().map_err(|e| format!("Can't find {host}: {e}"))?.collect();
    let mut last = format!("Can't reach {host}");
    for a in addrs {
        match TcpStream::connect_timeout(&a, Duration::from_secs(8)) {
            Ok(s) => return Ok(s),
            Err(e) => last = format!("Can't reach {host}: {e}"),
        }
    }
    Err(last)
}

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

fn tls(host: &str, s: TcpStream) -> Result<Box<dyn Stream>, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| e.to_string())?;
    let conn = rustls::ClientConnection::new(Arc::new(cfg), name).map_err(|e| e.to_string())?;
    Ok(Box::new(rustls::StreamOwned::new(conn, s)))
}

/// WebSocket: `{base}/{role}/{room}`.
fn open_ws(base: &str, role: &str, room: &str) -> Result<Link, String> {
    use tungstenite::{Error as WsErr, Message};
    let url = format!("{}/{role}/{room}", ws_base(base));
    let secure = url.starts_with("wss://");
    let rest = url.split_once("://").map(|x| x.1).unwrap_or("");
    let hostport = rest.split('/').next().unwrap_or("");
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap()),
        _ => (hostport.to_string(), if secure { 443 } else { 80 }),
    };
    let sock = tcp(&host, port)?;
    let _ = sock.set_nodelay(true);
    sock.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let raw = sock.try_clone().map_err(|e| e.to_string())?;
    let stream: Box<dyn Stream> = if secure { tls(&host, sock)? } else { Box::new(sock) };
    let (mut ws, _) = tungstenite::client(url.as_str(), stream).map_err(|e| match e {
        tungstenite::HandshakeError::Failure(WsErr::Http(r)) => format!("The relay answered HTTP {}", r.status()),
        e => format!("Can't open the relay: {e}"),
    })?;
    // The relay's first message: {"ok":true} or {"ok":false,"error":"..."}.
    let first = loop {
        match ws.read().map_err(|e| format!("The relay didn't answer: {e}"))? {
            Message::Text(t) => break t.as_bytes().to_vec(),
            Message::Binary(b) => break b.to_vec(),
            _ => continue,
        }
    };
    let v: Value = serde_json::from_slice(&first).unwrap_or(Value::Null);
    if v["ok"].as_bool() != Some(true) {
        return Err(v["error"].as_str().unwrap_or("The relay said no").to_string());
    }
    // One thread does both directions: short read timeouts let it send in between.
    raw.set_read_timeout(Some(Duration::from_millis(15))).ok();
    let (otx, orx) = channel::<Vec<u8>>();
    let (itx, irx) = channel::<In>();
    std::thread::spawn(move || {
        let mut last_ping = Instant::now();
        let why = loop {
            // Send everything queued.
            let mut gone = false;
            loop {
                match orx.try_recv() {
                    Ok(b) => {
                        if let Err(e) = ws.write(Message::Binary(b.into())) {
                            if !matches!(&e, WsErr::Io(io) if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)) {
                                break;
                            }
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        gone = true;
                        break;
                    }
                }
            }
            if gone {
                let _ = ws.close(None);
                let _ = ws.flush();
                break String::new();
            }
            if last_ping.elapsed() > Duration::from_secs(20) {
                last_ping = Instant::now();
                let _ = ws.write(Message::Ping(Vec::new().into()));
            }
            match ws.flush() {
                Ok(()) => {}
                Err(WsErr::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => break format!("Connection lost: {e}"),
            }
            match ws.read() {
                Ok(Message::Binary(b)) => {
                    if itx.send(In::Msg(b.to_vec())).is_err() {
                        break String::new();
                    }
                }
                Ok(Message::Close(f)) => break f.map(|f| f.reason.to_string()).filter(|r| !r.is_empty()).unwrap_or_else(|| "The session ended".into()),
                Ok(_) => {}
                Err(WsErr::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => break format!("Connection lost: {e}"),
            }
        };
        let _ = itx.send(In::Closed(why));
    });
    Ok((otx, irx))
}

fn read_frame(s: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len) as usize;
    if n > 256 << 20 {
        return Err(std::io::Error::new(ErrorKind::InvalidData, "frame too large"));
    }
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf)?;
    Ok(buf)
}

fn write_frame(s: &mut TcpStream, b: &[u8]) -> std::io::Result<()> {
    let mut f = Vec::with_capacity(b.len() + 4);
    f.extend_from_slice(&(b.len() as u32).to_le_bytes());
    f.extend_from_slice(b);
    s.write_all(&f)
}

/// Wraps a connected TCP stream (length-prefixed frames) as a Link.
pub fn tcp_link(s: TcpStream) -> Result<Link, String> {
    let _ = s.set_nodelay(true);
    s.set_read_timeout(None).ok();
    let mut ws = s.try_clone().map_err(|e| e.to_string())?;
    let (otx, orx) = channel::<Vec<u8>>();
    let (itx, irx) = channel::<In>();
    std::thread::spawn(move || {
        while let Ok(b) = orx.recv() {
            if write_frame(&mut ws, &b).is_err() {
                break;
            }
        }
        let _ = ws.shutdown(std::net::Shutdown::Both);
    });
    let mut rs = s;
    std::thread::spawn(move || loop {
        match read_frame(&mut rs) {
            Ok(b) => {
                if itx.send(In::Msg(b)).is_err() {
                    break;
                }
            }
            Err(e) => {
                let _ = itx.send(In::Closed(format!("Connection lost: {e}")));
                break;
            }
        }
    });
    Ok((otx, irx))
}

/// The TCP relay: `host:port`, then the `{"relay":role,"room":room}` hello.
fn open_tcp(addr: &str, role: &str, room: &str) -> Result<Link, String> {
    let (host, port) = match addr.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap()),
        _ => (addr.to_string(), crate::net::RELAY_PORT),
    };
    let mut s = tcp(&host, port)?;
    let hello = serde_json::json!({ "relay": role, "room": room, "app": "nexusworks" });
    write_frame(&mut s, hello.to_string().as_bytes()).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(8))).ok();
    let r = read_frame(&mut s).map_err(|e| format!("The relay didn't answer: {e}"))?;
    let v: Value = serde_json::from_slice(&r).unwrap_or(Value::Null);
    if v["ok"].as_bool() != Some(true) {
        return Err(v["error"].as_str().unwrap_or("The relay said no").to_string());
    }
    tcp_link(s)
}

/// Opens a room on a relay as `host` or `join`.
pub fn open(relay: &str, role: &str, room: &str) -> Result<Link, String> {
    if is_ws(relay) {
        open_ws(relay, role, room)
    } else {
        open_tcp(relay.trim(), role, room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_addresses() {
        assert!(is_ws("nexusworks-relay.someone.workers.dev"));
        assert!(is_ws("https://relay.example.com"));
        assert!(!is_ws("relay.example.com:9881"));
        assert_eq!(ws_base("https://a.workers.dev/"), "wss://a.workers.dev");
        assert_eq!(ws_base("a.workers.dev"), "wss://a.workers.dev");
        assert_eq!(ws_base("ws://127.0.0.1:8787"), "ws://127.0.0.1:8787");
    }
}
