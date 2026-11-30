//! Telling the people who make Bios about a problem: what `report_problem` sends, what it refuses
//! to send, and the sender that posts to usebios.bio, tried against a stand-in on this computer.
//! Nothing here reaches the real site.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use bios_engine::report::{Report, Reporter, Usebios};
use bios_engine::{Effect, Session};
use bios_project::{Actor, Who};
use serde_json::{Value, json};

/// Keeps every report it is handed and answers with the next number, or with `fails`.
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
        let mut sent = self.sent.lock().unwrap();
        sent.push(report.clone());
        Ok(41 + sent.len() as u64)
    }
}

fn session(actor: Actor, source: &str, reporter: Arc<Pretend>) -> Session {
    Session::for_app(Who { actor, source: source.into(), session: None }).unwrap().with_reporter(reporter)
}

fn sent(reporter: &Pretend) -> Vec<Report> {
    reporter.sent.lock().unwrap().clone()
}

#[test]
fn a_report_carries_what_was_said_with_the_version_and_the_system_and_comes_back_numbered() {
    let reporter = Arc::new(Pretend::default());
    let s = session(Actor::Agent, "mcp", reporter.clone());
    let answer = s
        .execute(
            "report_problem",
            &json!({
                "summary": "  map_reads refuses a gzipped R1  ",
                "details": "Gave r1 and r2 as .fastq.gz; expected an alignment.",
                "command": "map_reads",
                "error": "the reads could not be read",
                "agent": "Claude Code",
            }),
        )
        .unwrap();
    assert_eq!(answer["sent"], true);
    assert_eq!(answer["report"], 42);
    assert!(answer["said"].as_str().unwrap().contains("Report 42"), "{answer}");
    let sent = sent(&reporter);
    assert_eq!(sent.len(), 1);
    let report = &sent[0];
    assert_eq!(report.summary, "map_reads refuses a gzipped R1", "trimmed");
    assert_eq!(report.command.as_deref(), Some("map_reads"));
    assert_eq!(report.error.as_deref(), Some("the reads could not be read"));
    assert_eq!(report.agent, "Claude Code via mcp");
    assert_eq!(report.version, env!("CARGO_PKG_VERSION"));
    assert!(report.os.starts_with(std::env::consts::OS), "{}", report.os);
    // What the person was shown as sent is what went: the site's own field names.
    assert_eq!(answer["what_was_sent"]["tool"], "map_reads");
    assert_eq!(answer["what_was_sent"]["summary"], "map_reads refuses a gzipped R1");
}

#[test]
fn who_sent_it_is_said_even_when_no_agent_names_itself() {
    let reporter = Arc::new(Pretend::default());
    session(Actor::Human, "window", reporter.clone()).execute("report_problem", &json!({ "summary": "The map is blank" })).unwrap();
    session(Actor::Agent, "mcp", reporter.clone()).execute("report_problem", &json!({ "summary": "The map is blank" })).unwrap();
    let sent = sent(&reporter);
    assert_eq!(sent[0].agent, "a person via window");
    assert_eq!(sent[1].agent, "an agent via mcp");
    assert_eq!((sent[0].details.as_ref(), sent[0].command.as_ref(), sent[0].error.as_ref()), (None, None, None), "left out, not empty");
}

#[test]
fn a_report_without_a_summary_is_refused_and_nothing_is_sent() {
    let reporter = Arc::new(Pretend::default());
    let s = session(Actor::Agent, "mcp", reporter.clone());
    assert!(s.execute("report_problem", &json!({ "details": "something" })).is_err());
    let blank = s.execute("report_problem", &json!({ "summary": "   " })).unwrap_err();
    assert!(blank.0.contains("summary is required"), "{blank}");
    assert!(sent(&reporter).is_empty());
}

#[test]
fn a_sequence_anywhere_in_a_report_keeps_the_whole_report_on_this_computer() {
    let reporter = Arc::new(Pretend::default());
    let s = session(Actor::Agent, "mcp", reporter.clone());
    let bases = "ATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGG";
    for params in [
        json!({ "summary": format!("{bases} does not map") }),
        json!({ "summary": "Import fails", "details": "LOCUS       gfp    720 bp    DNA" }),
        json!({ "summary": "Import fails", "details": "It was given\n>gfp\nATG" }),
        json!({ "summary": "Align fails", "error": format!("no hit for {bases}") }),
    ] {
        let refused = s.execute("report_problem", &params).unwrap_err();
        assert!(refused.0.contains("sequence") && refused.0.contains("nothing was sent"), "{refused}");
    }
    assert!(sent(&reporter).is_empty());
    // Talking about a sequence, with a short stretch of one, is a report like any other.
    s.execute("report_problem", &json!({ "summary": "find_sequence misses GAATTC across the origin" })).unwrap();
    assert_eq!(sent(&reporter).len(), 1);
}

#[test]
fn a_report_too_long_for_the_site_is_refused_before_it_is_sent() {
    let reporter = Arc::new(Pretend::default());
    let s = session(Actor::Agent, "mcp", reporter.clone());
    let refused = s.execute("report_problem", &json!({ "summary": "x".repeat(201) })).unwrap_err();
    assert!(refused.0.contains("200 characters"), "{refused}");
    assert!(s.execute("report_problem", &json!({ "summary": "ok", "details": "y".repeat(4001) })).is_err());
    assert!(sent(&reporter).is_empty());
    // At the limit, counted in characters as a person counts them, it goes.
    s.execute("report_problem", &json!({ "summary": "é".repeat(200) })).unwrap();
    assert_eq!(sent(&reporter).len(), 1);
}

#[test]
fn a_report_that_did_not_go_says_why_and_never_that_it_was_sent() {
    let reporter =
        Arc::new(Pretend { fails: Some("the report did not get through to usebios.bio: the connection failed".into()), ..Pretend::default() });
    let failed = session(Actor::Human, "window", reporter).execute("report_problem", &json!({ "summary": "The map is blank" })).unwrap_err();
    assert!(failed.0.contains("did not get through"), "{failed}");
}

#[test]
fn a_build_with_no_way_to_send_says_so() {
    // No reporter was set up in this test program, and this session was given none.
    let s = Session::for_app(Who { actor: Actor::Agent, source: "mcp".into(), session: None }).unwrap();
    let refused = s.execute("report_problem", &json!({ "summary": "The map is blank" })).unwrap_err();
    assert!(refused.0.contains("without a way to send reports"), "{refused}");
}

#[test]
fn reporting_needs_no_project_and_is_asked_before_it_runs() {
    let spec = bios_engine::command("report_problem").unwrap();
    assert!(!spec.needs_project());
    // Not a look: it sends something off the computer, so an agent's client asks first.
    assert_eq!(spec.effect, Effect::Write);
    let summary = spec.params.iter().find(|p| p.name == "summary").unwrap();
    assert!(summary.required);
}

/// A stand-in for usebios.bio: answers one request with `status` and `body`, and hands back the
/// request it got (its first line, its headers and its body).
fn stand_in(status: &str, body: &str) -> (String, Receiver<(String, Vec<String>, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/report", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    let answer = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            headers.push(line.trim().to_lowercase());
        }
        let length = headers.iter().find_map(|h| h.strip_prefix("content-length:")).map_or(0, |n| n.trim().parse().unwrap());
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        reader.get_mut().write_all(answer.as_bytes()).unwrap();
        tx.send((first.trim().to_string(), headers, serde_json::from_slice(&body).unwrap())).unwrap();
    });
    (url, rx)
}

fn a_report() -> Report {
    Report {
        summary: "The map is blank".into(),
        details: None,
        command: Some("draw_plasmid".into()),
        error: Some("nothing to draw".into()),
        agent: "Claude Code via mcp".into(),
        version: "0.1.4".into(),
        os: "macos aarch64".into(),
    }
}

#[test]
fn usebios_posts_the_report_as_json_with_the_sites_field_names_and_reads_back_its_number() {
    let (url, got) = stand_in("200 OK", r#"{"ok": true, "id": 7}"#);
    assert_eq!(Usebios::new(&url).send(&a_report()), Ok(7));
    let (first, headers, body) = got.recv().unwrap();
    assert_eq!(first, "POST /api/report HTTP/1.1");
    assert!(headers.iter().any(|h| h.starts_with("content-type: application/json")), "{headers:?}");
    assert_eq!(
        body,
        json!({
            "summary": "The map is blank",
            "tool": "draw_plasmid",
            "error": "nothing to draw",
            "agent": "Claude Code via mcp",
            "version": "0.1.4",
            "os": "macos aarch64",
        }),
        "details left out, the command under the site's name for it"
    );
}

#[test]
fn usebios_passes_on_what_the_site_said_when_it_kept_nothing() {
    let (url, _got) = stand_in("429 Too Many Requests", r#"{"ok": false, "error": "Too many in an hour. Try again later."}"#);
    let refused = Usebios::new(&url).send(&a_report()).unwrap_err();
    assert_eq!(refused, "usebios.bio did not keep the report: Too many in an hour. Try again later.");
    let (url, _got) = stand_in("502 Bad Gateway", "<html>bad gateway</html>");
    let refused = Usebios::new(&url).send(&a_report()).unwrap_err();
    assert_eq!(refused, "usebios.bio did not keep the report (it answered 502)");
}

#[test]
fn usebios_with_nobody_answering_says_it_did_not_get_through() {
    // A port that was free a moment ago: nothing is listening on it.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let failed = Usebios::new(&format!("http://127.0.0.1:{port}/api/report")).send(&a_report()).unwrap_err();
    assert!(failed.starts_with("the report did not get through to usebios.bio"), "{failed}");
}
