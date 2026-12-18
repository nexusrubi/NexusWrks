//! Crash safety net. A panic hook records where the error happened; `App::frame`
//! catches the panic, so the app keeps running, and the error is appended to
//! crash_log.txt in the documents folder for bug reports.

use std::sync::Mutex;

static LAST: Mutex<Option<String>> = Mutex::new(None);

const FILE: &str = "crash_log.txt";
const NEW_FLAG: &str = "crash_new.txt";

/// Records each panic's message and place. Call once at start-up.
pub fn install() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic".to_string()
        };
        let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let text = format!("{msg}{place} (thread {thread})");
        // Write it down at once: a panic outside the frame (audio, the window
        // system) still closes the app, and the log is all that is left.
        log(&text);
        if let Ok(mut g) = LAST.lock() {
            *g = Some(text);
        }
        default(info);
    }));
}

/// The message of the panic that was just caught.
pub fn take_last() -> Option<String> {
    LAST.lock().ok().and_then(|mut g| g.take())
}

static WRITTEN: Mutex<Option<String>> = Mutex::new(None);

/// Appends one error to the log (kept short; repeats are not written) and marks
/// it as new, so the next start can tell the user.
pub fn log(msg: &str) {
    if let Ok(mut w) = WRITTEN.try_lock() {
        if w.as_deref() == Some(msg) {
            return;
        }
        *w = Some(msg.to_string());
    } else {
        return;
    }
    let _ = std::fs::write(crate::files::docs_dir().join(NEW_FLAG), msg);
    let path = crate::files::docs_dir().join(FILE);
    let mut old = std::fs::read_to_string(&path).unwrap_or_default();
    if old.len() > 20_000 {
        let mut i = old.len() - 10_000;
        while !old.is_char_boundary(i) {
            i += 1;
        }
        old = old[i..].to_string();
        // Start at a line break so no line is cut in half.
        if let Some(i) = old.find('\n') {
            old = old[i + 1..].to_string();
        }
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let line = format!("[{} v{}] {}\n", secs, env!("CARGO_PKG_VERSION"), msg.replace('\n', " "));
    let _ = std::fs::write(&path, format!("{old}{line}"));
}

/// The last logged error, if any (shown to the AI in status).
pub fn previous() -> Option<String> {
    let text = std::fs::read_to_string(crate::files::docs_dir().join(FILE)).ok()?;
    text.lines().last().map(|l| l.to_string())
}

/// An error from the last run the user hasn't been told about (cleared).
pub fn take_new() -> Option<String> {
    let p = crate::files::docs_dir().join(NEW_FLAG);
    let msg = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    Some(msg)
}

/// The whole log, for "Copy crash report".
pub fn report() -> String {
    let log = std::fs::read_to_string(crate::files::docs_dir().join(FILE)).unwrap_or_default();
    let os = if cfg!(target_os = "android") { "Android" } else if cfg!(target_os = "ios") { "iOS" } else if cfg!(windows) { "Windows" } else { std::env::consts::OS };
    if log.trim().is_empty() {
        return format!("NexusWorks v{} on {os}: no errors logged.", env!("CARGO_PKG_VERSION"));
    }
    let tail: Vec<&str> = log.lines().rev().take(15).collect();
    format!("NexusWorks v{} on {os} - last errors:\n{}", env!("CARGO_PKG_VERSION"), tail.into_iter().rev().collect::<Vec<_>>().join("\n"))
}
