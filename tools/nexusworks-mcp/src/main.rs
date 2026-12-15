//! stdio ⇄ HTTP bridge for the NexusWorks MCP server.
//!
//! MCP clients that only launch stdio servers can run this binary; it forwards
//! each JSON-RPC line from stdin to NexusWorks (`NEXUS_MCP_URL`, default
//! `http://127.0.0.1:9876/mcp`) and prints the replies on stdout.
//! Uses only the standard library (plain HTTP to localhost / LAN).

use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

struct Target {
    host: String,
    port: u16,
    path: String,
}

fn parse_url(url: &str) -> Result<Target, String> {
    let rest = url.strip_prefix("http://").ok_or("NEXUS_MCP_URL must start with http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/mcp".to_string()),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().map_err(|_| "bad port")?),
        None => (hostport.to_string(), 80),
    };
    Ok(Target { host, port, path })
}

fn post(t: &Target, body: &str) -> Result<(u16, String), String> {
    let mut s = TcpStream::connect((t.host.as_str(), t.port)).map_err(|e| format!("cannot reach NexusWorks at {}:{} ({e}) - is the app open with the MCP server enabled?", t.host, t.port))?;
    s.set_read_timeout(Some(Duration::from_secs(180))).ok();
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        t.path,
        t.host,
        t.port,
        body.len(),
        body
    );
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&resp).to_string();
    let (head, body) = text.split_once("\r\n\r\n").ok_or("bad HTTP response")?;
    let code = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    Ok((code, body.to_string()))
}

/// Extracts a JSON-RPC id (raw JSON text) from a request line without a JSON parser.
fn request_id(line: &str) -> Option<String> {
    let i = line.find("\"id\"")?;
    let rest = line[i + 4..].trim_start().strip_prefix(':')?.trim_start();
    if rest.starts_with('"') {
        let end = rest[1..].find('"')? + 2;
        Some(rest[..end].to_string())
    } else {
        let end = rest.find(|c: char| c == ',' || c == '}').unwrap_or(rest.len());
        Some(rest[..end].trim().to_string())
    }
}

fn main() {
    let url = std::env::var("NEXUS_MCP_URL").unwrap_or_else(|_| "http://127.0.0.1:9876/mcp".into());
    let target = match parse_url(&url) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("nexusworks-mcp: {e}");
            std::process::exit(2);
        }
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match post(&target, line) {
            Ok((200, body)) => {
                let _ = writeln!(out, "{}", body.trim());
            }
            Ok((202, _)) => {}
            Ok((code, body)) => {
                if let Some(id) = request_id(line) {
                    let msg = format!("NexusWorks returned HTTP {code}: {}", body.trim()).replace('\\', "\\\\").replace('"', "\\\"");
                    let _ = writeln!(out, "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32000,\"message\":\"{msg}\"}}}}");
                }
            }
            Err(e) => {
                eprintln!("nexusworks-mcp: {e}");
                if let Some(id) = request_id(line) {
                    let msg = e.replace('\\', "\\\\").replace('"', "\\\"");
                    let _ = writeln!(out, "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32000,\"message\":\"{msg}\"}}}}");
                }
            }
        }
        let _ = out.flush();
    }
}
