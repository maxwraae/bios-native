//! Help ▸ Report a Problem…: the sheet, and the engine's `report_problem` run off the window's
//! thread, so the window sends a report exactly as an agent does and never waits on the network.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use bios_engine::Session;
use bios_engine::report::Reporter;
use bios_project::{Actor, Who};
use bios_ui::ask::Outcome;
use bios_ui::report_sheet::{self, ReportSheet};
use serde_json::{Value, json};

#[derive(Default)]
pub struct Reports {
    pub(crate) sheet: Option<ReportSheet>,
    work: Option<Receiver<Result<Value, String>>>,
    /// Where reports go in place of the one the program set up: a test's.
    pub(crate) reporter: Option<Arc<dyn Reporter>>,
}

impl Reports {
    /// Help ▸ Report a Problem…, with `summary` written in. A sheet already open stays as it is.
    pub fn open(&mut self, summary: &str) {
        if self.sheet.is_none() {
            self.sheet = Some(ReportSheet::new(summary));
        }
    }

    pub fn is_open(&self) -> bool {
        self.sheet.is_some()
    }

    /// One frame: take an answer that arrived, draw the sheet, start a send. Says what to tell the
    /// person once a report has gone.
    pub fn show(&mut self, ui: &mut egui::Ui, top: egui::Pos2) -> Option<String> {
        let said = self.work.as_ref().and_then(|rx| rx.try_recv().ok()).and_then(|done| self.settle(done));
        if self.work.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        if let Some(sheet) = self.sheet.as_mut() {
            match report_sheet::show(ui, top, sheet) {
                Some(Outcome::Done) => self.send(),
                Some(Outcome::Cancelled) => self.sheet = None,
                None => {}
            }
        }
        said
    }

    /// Sends what the sheet holds through `report_problem`, on its own thread.
    pub(crate) fn send(&mut self) {
        let Some(sheet) = self.sheet.as_mut().filter(|s| !s.sending && !s.summary().is_empty()) else {
            return;
        };
        sheet.sending = true;
        sheet.problem = None;
        let params = json!({ "summary": sheet.summary(), "details": sheet.details() });
        let reporter = self.reporter.clone();
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("bios-report_problem".into()).spawn(move || {
            let who = Who { actor: Actor::Human, source: "window".into(), session: None };
            let session = Session::for_app(who).map(|s| match reporter {
                Some(reporter) => s.with_reporter(reporter),
                None => s,
            });
            let _ = tx.send(session.and_then(|s| s.execute("report_problem", &params)).map_err(|f| f.0));
        });
        match spawned {
            Ok(_) => self.work = Some(rx),
            Err(e) => {
                self.settle(Err(format!("the report could not be started ({e})")));
            }
        }
    }

    /// A report that went closes the sheet and says so; one that did not keeps what was written.
    fn settle(&mut self, done: Result<Value, String>) -> Option<String> {
        self.work = None;
        match done {
            Ok(answer) => {
                self.sheet = None;
                Some(answer["said"].as_str().unwrap_or("The report is with the people who make Bios. Thank you.").to_string())
            }
            Err(why) => {
                if let Some(sheet) = self.sheet.as_mut() {
                    sheet.sending = false;
                    sheet.problem = Some(why);
                }
                None
            }
        }
    }

    /// Waits for the report on its way, as frames would, and settles it.
    #[cfg(test)]
    pub(crate) fn wait(&mut self) -> Option<String> {
        let done = self.work.as_ref()?.recv_timeout(Duration::from_secs(10)).ok()?;
        self.settle(done)
    }
}
