//! Temporary: why Delete sometimes does nothing after the app comes forward.
//!
//! Appends one JSON line per event to `key-diagnostics.jsonl` next to
//! `open-timings.jsonl` (`%LOCALAPPDATA%\flectar-mail\logs` on Windows): the
//! raw Delete key from winit with the modifiers winit and the keyboard
//! report, where it reaches the mail view and with which modifiers Slint
//! thinks are held, what the list and reader did with it, and whether the
//! mail action was queued and finished. Window focus changes, notification
//! clicks and how the window was brought forward are logged too.

use serde_json::{Value, json};
use std::{
    io::Write,
    path::PathBuf,
    sync::{OnceLock, mpsc},
    time::{SystemTime, UNIX_EPOCH},
};

/// Older lines move to `key-diagnostics.1.jsonl` past this size.
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

/// Record `event` with its fields.
pub(crate) fn note(event: &str, fields: Value) {
    let at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    write_line(json!({ "at_unix_ms": at_unix_ms, "event": event, "fields": fields }).to_string());
}

/// The modifiers the keyboard itself reports as held right now.
#[cfg(target_os = "windows")]
pub(crate) fn keyboard_modifiers() -> Value {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    // SAFETY: reads the asynchronous state of single keys; no pointers.
    let held = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
    json!({
        "alt": held(VK_MENU),
        "ctrl": held(VK_CONTROL),
        "shift": held(VK_SHIFT),
        "win": held(VK_LWIN) || held(VK_RWIN),
    })
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub(crate) fn keyboard_modifiers() -> Value {
    Value::Null
}

/// Lines go to a writer thread so the UI never waits on the disk.
fn write_line(line: String) {
    static WRITER: OnceLock<Option<mpsc::Sender<String>>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let path = log_path()?;
        let (sender, receiver) = mpsc::channel::<String>();
        std::thread::Builder::new()
            .name("key-diagnostics".into())
            .spawn(move || {
                for line in receiver {
                    let _ = append(&path, &line);
                }
            })
            .ok()?;
        Some(sender)
    });
    if let Some(writer) = writer {
        let _ = writer.send(line);
    }
}

fn append(path: &std::path::Path, line: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
        let _ = std::fs::rename(path, path.with_extension("1.jsonl"));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{line}")
}

#[cfg(desktop)]
fn log_path() -> Option<PathBuf> {
    let paths = flectar_mail_core::config::Paths::default_dirs().ok()?;
    Some(paths.cache_dir.join("logs").join("key-diagnostics.jsonl"))
}

#[cfg(not(desktop))]
fn log_path() -> Option<PathBuf> {
    None
}
