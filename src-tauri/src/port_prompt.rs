//! Alternate-port prompt — port of `app/server/promptPort.ts` +
//! `askForAlternatePort` (`app/server/startup.ts`). When the configured port is
//! busy before the backend's first spawn, a small always-on-top window asks for
//! another one (same HTML as the Electron prompt window). The page talks back
//! by navigating to `mcport://use/<value>` / `mcport://quit`, intercepted with
//! `on_navigation`, so it needs no IPC permissions. "Invalid port" /
//! "Port still in use" (system notifications in Node) are shown inline.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::backend::{self, FIXED_PORT};

pub const LABEL: &str = "port-prompt";

/// `parsePortInput`: `/^\d+$/` on the trimmed input + `isValidListenPort`.
pub fn parse_port_input(raw: &str) -> Option<u16> {
    let t = raw.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<u32>().ok().filter(|p| (1..=65535).contains(p)).map(|p| p as u16)
}

/// `suggestAlternatePort(busyPort)`.
pub fn suggest_alternate_port(busy: u16) -> u16 {
    if busy >= 1 && busy < 65535 {
        busy + 1
    } else if busy == FIXED_PORT {
        12322
    } else {
        FIXED_PORT
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `buildPromptHtml(busyPort, defaultPort)` with the Electron `ipcRenderer`
/// call swapped for the `mcport://` navigation and an inline error line.
fn build_prompt_html(busy: u16, default_port: u16) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>MediaChips</title>
  <style>
    :root {{ color-scheme: light dark; }}
    body {{
      margin: 0;
      font: 14px/1.4 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      padding: 20px 22px 24px;
      background: Canvas;
      color: CanvasText;
    }}
    h1 {{ font-size: 16px; margin: 0 0 8px; font-weight: 600; }}
    p {{ margin: 0 0 16px; opacity: 0.85; }}
    p.error {{ color: #e5484d; opacity: 1; margin: 10px 0 0; min-height: 1.4em; }}
    label {{ display: block; margin-bottom: 6px; font-weight: 500; }}
    input {{
      width: 100%;
      box-sizing: border-box;
      font: inherit;
      padding: 8px 10px;
      border-radius: 6px;
      border: 1px solid color-mix(in srgb, CanvasText 25%, transparent);
      background: Field;
      color: FieldText;
    }}
    .actions {{
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 18px;
    }}
    button {{
      font: inherit;
      padding: 7px 14px;
      border-radius: 6px;
      border: 1px solid color-mix(in srgb, CanvasText 25%, transparent);
      background: color-mix(in srgb, CanvasText 8%, Canvas);
      color: CanvasText;
      cursor: pointer;
    }}
    button.primary {{
      background: #0a84ff;
      border-color: #0a84ff;
      color: white;
    }}
  </style>
</head>
<body>
  <h1>Port {busy} is already in use</h1>
  <p>Another application is using this port. Enter a different port for MediaChips.</p>
  <label for="port">Port</label>
  <input id="port" type="number" min="1" max="65535" value="{default_port}" autofocus />
  <p class="error" id="error"></p>
  <div class="actions">
    <button type="button" id="quit">Quit</button>
    <button type="button" class="primary" id="use">Use Port</button>
  </div>
  <script>
    const input = document.getElementById('port')
    const submit = (value) => {{
      location.href = value == null ? 'mcport://quit/' : 'mcport://use/' + encodeURIComponent(value)
    }}
    window.__mcPortError = (title, message, suggested) => {{
      document.getElementById('error').textContent = title + ': ' + message
      if (suggested) input.value = String(suggested)
      input.focus()
      input.select()
    }}
    document.getElementById('quit').onclick = () => submit(null)
    document.getElementById('use').onclick = () => submit(String(input.value || ''))
    input.addEventListener('keydown', (event) => {{
      if (event.key === 'Enter') submit(String(input.value || ''))
      if (event.key === 'Escape') submit(null)
    }})
    input.focus()
    input.select()
  </script>
</body>
</html>"##
    )
}

/// One step of `askForAlternatePort`'s loop for a submitted value.
enum Outcome {
    Use(u16),
    Retry { title: &'static str, message: String, suggested: Option<u16> },
}

fn evaluate(raw: &str, busy: u16) -> Outcome {
    let Some(parsed) = parse_port_input(raw) else {
        return Outcome::Retry {
            title: "Invalid port",
            message: "Please enter a valid port number between 1 and 65535.".into(),
            suggested: None,
        };
    };
    // Node only compares with the busy port (and lets listen() fail on another
    // busy one); the shell can test before spawning, so a busy choice re-asks.
    if parsed == busy || backend::is_port_in_use(parsed) {
        return Outcome::Retry {
            title: "Port still in use",
            message: format!("Port {parsed} is still busy. Please choose a different port."),
            suggested: Some(suggest_alternate_port(parsed)),
        };
    }
    Outcome::Use(parsed)
}

fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Show the prompt; `on_port` runs (on a fresh thread) once a free port was
/// written to `config.json`. Quit / closing the window exits the app.
pub fn open(app: &AppHandle, busy: u16, on_port: impl Fn(u16) + Send + Sync + 'static) -> tauri::Result<()> {
    let html = build_prompt_html(busy, suggest_alternate_port(busy));
    let url = Url::parse(&format!("data:text/html;charset=utf-8,{}", percent_encode(&html)))
        .expect("valid data url");
    let settled = Arc::new(AtomicBool::new(false));
    let on_port = Arc::new(on_port);

    let nav_handle = app.clone();
    let nav_settled = settled.clone();
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("MediaChips")
        .inner_size(460.0, 300.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .center()
        .focused(true)
        .on_navigation(move |url| {
            if url.scheme() != "mcport" {
                return true;
            }
            let app = nav_handle.clone();
            match url.host_str() {
                Some("use") => {
                    let raw = url.path().trim_start_matches('/');
                    let raw = percent_decode(raw);
                    match evaluate(&raw, busy) {
                        Outcome::Use(port) => {
                            nav_settled.store(true, Ordering::SeqCst);
                            let be = app.state::<Arc<backend::Backend>>();
                            be.set_port_override(port);
                            let data_dir = be.data_dir().to_path_buf();
                            if let Err(e) = backend::write_config_port(&data_dir, port) {
                                log::error!("[port] could not write config.json: {e}");
                            }
                            log::info!("[port] using alternate port {port}");
                            if let Some(w) = app.get_webview_window(LABEL) {
                                let _ = w.close();
                            }
                            let cb = on_port.clone();
                            std::thread::spawn(move || cb(port));
                        }
                        Outcome::Retry { title, message, suggested } => {
                            if let Some(w) = app.get_webview_window(LABEL) {
                                let _ = w.eval(&format!(
                                    "window.__mcPortError({}, {}, {})",
                                    js_string(title),
                                    js_string(&message),
                                    suggested.map(|p| p.to_string()).unwrap_or_else(|| "null".into())
                                ));
                            }
                        }
                    }
                }
                _ => {
                    nav_settled.store(true, Ordering::SeqCst);
                    log::warn!("[port] port {busy} busy and no alternate chosen; quitting");
                    app.exit(1);
                }
            }
            false
        })
        .build()?;

    let close_handle = app.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            // `win.on('closed', () => finish(null))`.
            if !settled.load(Ordering::SeqCst) {
                close_handle.exit(1);
            }
        }
    });
    Ok(())
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_suggest() {
        assert_eq!(parse_port_input(" 8080 "), Some(8080));
        assert_eq!(parse_port_input("0"), None);
        assert_eq!(parse_port_input("65536"), None);
        assert_eq!(parse_port_input("-1"), None);
        assert_eq!(parse_port_input("80a"), None);
        assert_eq!(parse_port_input(""), None);
        assert_eq!(suggest_alternate_port(12321), 12322);
        assert_eq!(suggest_alternate_port(65535), FIXED_PORT);
        assert_eq!(percent_decode("12%203"), "12 3");
    }
}
