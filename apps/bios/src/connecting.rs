//! Help ▸ Connect an Agent…, and Connect on the welcome sheet: the sheet, and the engine's
//! `connect_agents` run off the window's thread, so the window connects agents exactly as
//! `bios-cli connect` does and never waits on an agent's own program.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use bios_engine::Session;
use bios_engine::connect::{Connection, Places};
use bios_project::{Actor, Who};
use bios_ui::connect_sheet::{self, ConnectSheet, Pressed};
use serde_json::json;

use crate::App;

#[derive(Default)]
pub struct Connecting {
    pub(crate) sheet: Option<ConnectSheet>,
    work: Option<Receiver<Result<Connection, String>>>,
    /// The computer to connect in place of this one: a test's, or a picture's.
    pub(crate) places: Option<Places>,
    /// The sheet was opened by Connect on the welcome sheet, so closing it carries on with what
    /// follows the welcome sheet.
    from_welcome: bool,
}

/// What a frame of the sheet asks of the window.
pub(crate) enum Asked {
    /// Put this on the clipboard.
    Copy(String),
    /// Done or Cancel was pressed.
    Close,
}

impl Connecting {
    /// Help ▸ Connect an Agent…: the sheet, looking for the agents on this computer. A sheet
    /// already open stays as it is.
    pub fn open(&mut self) {
        if self.sheet.is_none() {
            self.sheet = Some(ConnectSheet::default());
            self.from_welcome = false;
            self.run(true);
        }
    }

    /// The sheet, connecting straight away (`--connect run`).
    pub fn open_and_connect(&mut self) {
        if self.sheet.is_none() {
            self.sheet = Some(ConnectSheet::default());
            self.from_welcome = false;
        }
        self.run(false);
    }

    /// Connect, pressed on the welcome sheet: as [`Connecting::open_and_connect`], and closing
    /// the sheet then goes on to what follows the welcome sheet.
    pub fn open_from_welcome(&mut self) {
        self.open_and_connect();
        self.from_welcome = true;
    }

    pub fn is_open(&self) -> bool {
        self.sheet.is_some()
    }

    /// Shuts the sheet. True when it was opened from the welcome sheet.
    pub(crate) fn close(&mut self) -> bool {
        self.sheet = None;
        std::mem::take(&mut self.from_welcome)
    }

    /// One frame: take an answer that arrived and draw the sheet. Says what the window is to do:
    /// put a Copy's text on the clipboard, or close the sheet.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, top: egui::Pos2) -> Option<Asked> {
        if let Some(done) = self.work.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.settle(done);
        }
        if self.work.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let pressed = connect_sheet::show(ui, top, self.sheet.as_ref()?);
        match pressed? {
            Pressed::Connect => {
                self.run(false);
                None
            }
            Pressed::Close => Some(Asked::Close),
            Pressed::Copy(text) => {
                if let Some(sheet) = self.sheet.as_mut() {
                    sheet.copied = Some(text.clone());
                }
                Some(Asked::Copy(text))
            }
        }
    }

    /// Runs `connect_agents` on its own thread: a look when `dry_run`, else connecting.
    pub(crate) fn run(&mut self, dry_run: bool) {
        let Some(sheet) = self.sheet.as_mut().filter(|s| !s.busy) else {
            return;
        };
        sheet.busy = true;
        sheet.problem = None;
        sheet.copied = None;
        let places = self.places.clone();
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("bios-connect_agents".into()).spawn(move || {
            let who = Who { actor: Actor::Human, source: "window".into(), session: None };
            let session = Session::for_app(who).map(|s| match places {
                Some(places) => s.with_places(places),
                None => s,
            });
            let answer = session.and_then(|s| s.execute("connect_agents", &json!({ "dry_run": dry_run }))).map_err(|f| f.0);
            let _ = tx.send(answer.and_then(|a| serde_json::from_value::<Connection>(a).map_err(|e| e.to_string())));
        });
        match spawned {
            Ok(_) => self.work = Some(rx),
            Err(e) => self.settle(Err(format!("Connecting could not be started ({e})."))),
        }
    }

    fn settle(&mut self, done: Result<Connection, String>) {
        self.work = None;
        let Some(sheet) = self.sheet.as_mut() else {
            return;
        };
        sheet.busy = false;
        match done {
            Ok(found) => sheet.found = Some(found),
            Err(why) => sheet.problem = Some(why),
        }
    }

    /// Waits for the answer on its way, as frames would, and settles it.
    #[cfg(test)]
    pub(crate) fn wait(&mut self) {
        if let Some(done) = self.work.as_ref().and_then(|rx| rx.recv_timeout(Duration::from_secs(20)).ok()) {
            self.settle(done);
        }
    }
}

impl App {
    /// Done or Cancel on the Connect sheet. Opened from the welcome sheet, it hands on to the
    /// sign-up for news, which follows the welcome sheet: welcome, sign-up, then the app.
    pub(crate) fn close_connect(&mut self) {
        if self.connecting.close() {
            self.signup_after_welcome();
        }
    }
}
