//! DoD spike: open a file, play/pause/seek, property events, resize host — no SPA.
//!
//! ```bash
//! cargo run -p mc-mpv --example host_play --features host-play -- /path/to/video.mp4
//! # or: npm run spike:mpv-rust -- /path/to/video.mp4
//! ```
//!
//! Keys: Space play/pause · ←/→ seek ±5s · q quit

use std::path::PathBuf;
use std::sync::mpsc;

use mc_mpv::{
  resolve_libmpv_path_default, CreateOpts, MpvEvent, MpvHost, ObserveKind, Rect,
};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId};

fn main() {
  let file = std::env::args()
    .nth(1)
    .map(PathBuf::from)
    .unwrap_or_else(|| {
      eprintln!("usage: host_play <video-file>");
      std::process::exit(2);
    });
  if !file.is_file() {
    eprintln!("file not found: {}", file.display());
    std::process::exit(2);
  }

  let lib = resolve_libmpv_path_default(None).unwrap_or_else(|| {
    eprintln!("libmpv not found (set MPV_LIB or brew install mpv)");
    std::process::exit(1);
  });
  eprintln!("libmpv: {}", lib.display());
  eprintln!("file:   {}", file.display());

  let event_loop = EventLoop::new().expect("event loop");
  let mut app = App {
    file,
    lib,
    window: None,
    host: None,
    events: None,
    paused: false,
  };
  event_loop.run_app(&mut app).expect("run");
}

struct App {
  file: PathBuf,
  lib: PathBuf,
  window: Option<Window>,
  host: Option<MpvHost>,
  events: Option<mpsc::Receiver<MpvEvent>>,
  paused: bool,
}

impl App {
  fn apply_size(&mut self, width: u32, height: u32) {
    if let Some(host) = self.host.as_mut() {
      host.set_rect(Rect::full(width as f64, height as f64));
    }
  }

  fn drain_events(&mut self) {
    let Some(rx) = self.events.as_ref() else {
      return;
    };
    while let Ok(ev) = rx.try_recv() {
      println!("{}", ev.to_json_string());
      if let MpvEvent::PropertyChange { name, data } = &ev {
        if name == "pause" {
          self.paused = data.as_bool().unwrap_or(false);
        }
      }
    }
  }
}

impl ApplicationHandler for App {
  fn resumed(&mut self, event_loop: &ActiveEventLoop) {
    if self.window.is_some() {
      return;
    }
    let attrs = WindowAttributes::default()
      .with_title("mc-mpv host_play")
      .with_inner_size(winit::dpi::LogicalSize::new(960.0, 540.0));
    let window = event_loop
      .create_window(attrs)
      .expect("create window");

    let mut host = MpvHost::create(&window, &self.lib, CreateOpts::default())
      .unwrap_or_else(|e| {
        eprintln!("MpvHost::create failed: {e}");
        std::process::exit(1);
      });

    let (tx, rx) = mpsc::channel();
    host.on_event(move |ev| {
      let _ = tx.send(ev);
    });

    for (name, kind) in [
      ("pause", ObserveKind::Flag),
      ("time-pos", ObserveKind::Double),
      ("duration", ObserveKind::Double),
      ("hwdec-current", ObserveKind::String),
    ] {
      host.observe(name, kind);
    }

    let size = window.inner_size();
    host.set_rect(Rect::full(size.width as f64, size.height as f64));

    let path = self.file.to_string_lossy().into_owned();
    let rc = host.command(&["loadfile", &path, "replace"]);
    if rc < 0 {
      eprintln!("loadfile failed: {rc}");
    }

    self.events = Some(rx);
    self.host = Some(host);
    self.window = Some(window);
  }

  fn window_event(
    &mut self,
    event_loop: &ActiveEventLoop,
    _id: WindowId,
    event: WindowEvent,
  ) {
    self.drain_events();
    match event {
      WindowEvent::CloseRequested => {
        if let Some(host) = self.host.take() {
          host.destroy();
        }
        event_loop.exit();
      }
      WindowEvent::Resized(size) => {
        self.apply_size(size.width, size.height);
        if let Some(window) = &self.window {
          window.request_redraw();
        }
      }
      WindowEvent::ScaleFactorChanged {
        mut inner_size_writer,
        ..
      } => {
        if let Some(window) = &self.window {
          let size = window.inner_size();
          let _ = inner_size_writer.request_inner_size(size);
          self.apply_size(size.width, size.height);
        }
      }
      WindowEvent::KeyboardInput {
        event:
          KeyEvent {
            logical_key,
            state: ElementState::Pressed,
            ..
          },
        ..
      } => {
        let Some(host) = self.host.as_ref() else {
          return;
        };
        match logical_key {
          Key::Named(NamedKey::Space) => {
            let next = if self.paused { "no" } else { "yes" };
            host.set_property("pause", next);
          }
          Key::Named(NamedKey::ArrowLeft) => {
            host.command(&["seek", "-5", "relative"]);
          }
          Key::Named(NamedKey::ArrowRight) => {
            host.command(&["seek", "5", "relative"]);
          }
          Key::Character(ch) if ch == "q" || ch == "Q" => {
            if let Some(host) = self.host.take() {
              host.destroy();
            }
            event_loop.exit();
          }
          _ => {}
        }
      }
      WindowEvent::RedrawRequested => {
        // Keep draining property events while the window is alive.
        self.drain_events();
        if let Some(window) = &self.window {
          window.request_redraw();
        }
      }
      _ => {}
    }
  }

  fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
    self.drain_events();
  }
}
