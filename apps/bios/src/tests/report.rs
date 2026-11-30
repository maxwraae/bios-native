//! Help ▸ Report a Problem…: the menu opens the sheet, and what it holds is sent through the
//! engine's `report_problem`, here to a pretend reporter in place of usebios.bio.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bios_engine::report::{Report, Reporter};

use crate::{App, menus};

#[derive(Default)]
struct Pretend {
    sent: Mutex<Vec<Report>>,
    fails: Option<String>,
}

impl Reporter for Pretend {
    fn send(&self, report: &Report) -> Result<u64, String> {
        if let Some(why) = &self.fails {
            return Err(why.clone());
        }
        self.sent.lock().unwrap().push(report.clone());
        Ok(7)
    }
}

fn app(reporter: Arc<Pretend>) -> App {
    let mut app = App::new(None, Duration::ZERO);
    app.reports.reporter = Some(reporter);
    app.command(menus::REPORT_PROBLEM);
    app
}

fn write(app: &mut App, summary: &str, details: &str) {
    let sheet = app.reports.sheet.as_mut().expect("Help ▸ Report a Problem… opens the sheet");
    sheet.summary = summary.into();
    sheet.details = details.into();
}

#[test]
fn help_report_a_problem_sends_what_was_written_and_says_it_went() {
    let reporter = Arc::new(Pretend::default());
    let mut app = app(reporter.clone());
    write(&mut app, "  The map goes blank after an undo ", "Deleted GFP, then pressed ⌘Z.");
    app.reports.send();
    assert!(app.reports.sheet.as_ref().is_some_and(|s| s.sending), "the button waits while it goes");
    let said = app.reports.wait().expect("it went");
    assert!(said.contains("Report 7"), "{said}");
    assert!(!app.reports.is_open(), "the sheet closes once the report went");
    let sent = reporter.sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].summary, "The map goes blank after an undo");
    assert_eq!(sent[0].details.as_deref(), Some("Deleted GFP, then pressed ⌘Z."));
    assert_eq!(sent[0].agent, "a person via window");
}

#[test]
fn a_report_that_did_not_go_keeps_what_was_written_and_says_why() {
    let reporter =
        Arc::new(Pretend { fails: Some("the report did not get through to usebios.bio: the connection failed".into()), ..Pretend::default() });
    let mut app = app(reporter);
    write(&mut app, "The map goes blank", "");
    app.reports.send();
    assert_eq!(app.reports.wait(), None);
    let sheet = app.reports.sheet.as_ref().expect("still open, to try again");
    assert_eq!(sheet.summary, "The map goes blank");
    assert!(!sheet.sending);
    assert!(sheet.problem.as_deref().is_some_and(|p| p.contains("did not get through")), "{:?}", sheet.problem);
}

#[test]
fn a_sequence_written_in_the_sheet_never_leaves_the_computer() {
    let reporter = Arc::new(Pretend::default());
    let mut app = app(reporter.clone());
    write(&mut app, "This insert does not map", "ATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGG");
    app.reports.send();
    assert_eq!(app.reports.wait(), None);
    let problem = app.reports.sheet.as_ref().and_then(|s| s.problem.clone()).unwrap_or_default();
    assert!(problem.contains("sequence"), "{problem}");
    assert!(reporter.sent.lock().unwrap().is_empty());
}

#[test]
fn an_empty_line_sends_nothing_and_a_second_open_keeps_what_was_written() {
    let reporter = Arc::new(Pretend::default());
    let mut app = app(reporter.clone());
    app.reports.send();
    assert!(app.reports.sheet.as_ref().is_some_and(|s| !s.sending));
    assert_eq!(app.reports.wait(), None, "nothing went on its way");
    write(&mut app, "Half written", "");
    app.command(menus::REPORT_PROBLEM);
    assert_eq!(app.reports.sheet.as_ref().map(|s| s.summary.as_str()), Some("Half written"));
    assert!(reporter.sent.lock().unwrap().is_empty());
}
