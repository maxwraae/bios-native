//! Signing up for news: what `sign_up_for_news` sends and what it refuses to send, Google sign-in
//! through `sign_up_with_google` and the wait for it, and the sender that talks to usebios.bio,
//! tried against a stand-in on this computer. Nothing here reaches the real site or opens a
//! browser.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bios_engine::join::{
    self, Account, Browser, GOOGLE_EVERY, Joined, Joiner, Pace, SESSION_WAIT, SessionEnd, SessionStatus, SignUp, Usebios, read_joined, read_session,
    wait_for_session,
};
use bios_engine::verify::Control;
use bios_engine::{Effect, Session};
use bios_project::account::{AccountFile, Pending};
use bios_project::{Actor, Who};
use serde_json::{Value, json};

/// Keeps every sign-up it is handed and answers `joined`, or with `fails`; answers Google with
/// `google`, one answer a question, the last one for good.
#[derive(Default)]
struct Pretend {
    sent: Mutex<Vec<SignUp>>,
    joined: Option<Joined>,
    fails: Option<String>,
    google: Mutex<VecDeque<Result<SessionStatus, String>>>,
    asked: Mutex<Vec<String>>,
}

impl Joiner for Pretend {
    fn join(&self, sign_up: &SignUp) -> Result<Joined, String> {
        if let Some(why) = &self.fails {
            return Err(why.clone());
        }
        self.sent.lock().unwrap().push(sign_up.clone());
        Ok(self.joined.unwrap_or(Joined { already: false, confirm: false }))
    }

    fn google_page(&self, session: &str) -> String {
        format!("https://stand-in.example/auth/google?s={session}")
    }

    fn session_status(&self, session: &str) -> Result<SessionStatus, String> {
        self.asked.lock().unwrap().push(session.to_string());
        let mut answers = self.google.lock().unwrap();
        if answers.len() > 1 { answers.pop_front() } else { answers.front().cloned() }.unwrap_or(Ok(SessionStatus::Pending))
    }
}

/// Keeps the pages it was asked to open.
#[derive(Default)]
struct Pages(Mutex<Vec<String>>);

impl Browser for Pages {
    fn open(&self, url: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(url.to_string());
        Ok(())
    }
}

/// A session as an agent's, with a site of the test's and an account file in `dir`.
fn session_in(joiner: Arc<Pretend>, dir: &Path) -> Session {
    Session::for_app(Who { actor: Actor::Agent, source: "mcp".into(), session: None })
        .unwrap()
        .with_joiner(joiner)
        .with_account_file(dir.join("account.json"))
}

/// The same, with an account file nobody looks at.
fn session(joiner: Arc<Pretend>) -> Session {
    let dir = std::env::temp_dir().join(format!("bios-join-test-{}", join::new_session().unwrap()));
    session_in(joiner, &dir)
}

fn sent(joiner: &Pretend) -> Vec<SignUp> {
    joiner.sent.lock().unwrap().clone()
}

/// The token every pretend sign-in hands out: no answer may ever carry it.
const TOKEN: &str = "tok_3f9a7c1e0b8d4a6f2e5c9b1d7a3f0e8c6b2d4a9f1e";

fn account(name: &str, email: &str) -> Account {
    Account { uid: "u_42".into(), name: name.into(), email: email.into(), device_token: Some(TOKEN.into()) }
}

fn done(name: &str, email: &str) -> Result<SessionStatus, String> {
    Ok(SessionStatus::Done(account(name, email)))
}

#[test]
fn a_sign_up_carries_what_was_typed_with_the_version_and_the_system_and_nothing_else() {
    let joiner = Arc::new(Pretend::default());
    let answer = session(joiner.clone()).execute("sign_up_for_news", &json!({ "email": "  ada@example.org ", "name": " Ada " })).unwrap();
    assert_eq!(answer["signed_up"], true, "a site that does not ask for a confirmation signed the address up");
    assert_eq!((answer["already"].clone(), answer["confirm"].clone()), (json!(false), json!(false)));
    assert!(answer["said"].as_str().unwrap().contains("ada@example.org is signed up"), "{answer}");
    let sent = sent(&joiner);
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].email.as_str(), sent[0].name.as_str(), sent[0].source.as_str()), ("ada@example.org", "Ada", "app"), "trimmed");
    assert_eq!(sent[0].version, env!("CARGO_PKG_VERSION"));
    assert_eq!(sent[0].os, join::system());
    // What the person was shown as sent is what went, and it is only these five.
    let shown = answer["what_was_sent"].as_object().unwrap();
    let mut keys: Vec<&str> = shown.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["email", "name", "os", "source", "version"]);
}

#[test]
fn a_sign_up_waiting_on_its_confirmation_says_plainly_that_the_link_must_be_clicked() {
    let joiner = Arc::new(Pretend { joined: Some(Joined { already: false, confirm: true }), ..Pretend::default() });
    let dir = tempfile::tempdir().unwrap();
    let answer = session_in(joiner.clone(), dir.path()).execute("sign_up_for_news", &json!({ "email": "ada@example.org", "name": "Ada" })).unwrap();
    let id = sent(&joiner)[0].session.clone().expect("a session goes with every sign-up");
    assert!(id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{id}");
    assert!(!answer.to_string().contains(&id), "the session is not told: it would let its holder read the token");
    assert!(answer["what_was_sent"].get("session").is_none());
    let pending = AccountFile::at(dir.path().join("account.json")).read().pending;
    assert_eq!(
        (pending.len(), pending[0].session.as_str(), pending[0].email.as_str()),
        (1, id.as_str(), "ada@example.org"),
        "it waits for the click"
    );
    assert_eq!((answer["confirm"].clone(), answer["signed_up"].clone()), (json!(true), json!(false)), "not signed up until clicked");
    let said = answer["said"].as_str().unwrap();
    assert!(said.contains("confirmation email was sent to ada@example.org") && said.contains("click the link"), "{said}");
}

#[test]
fn an_address_already_signed_up_is_said_to_be() {
    let joiner = Arc::new(Pretend { joined: Some(Joined { already: true, confirm: false }), ..Pretend::default() });
    let answer = session(joiner).execute("sign_up_for_news", &json!({ "email": "ada@example.org", "name": "Ada" })).unwrap();
    assert_eq!(answer["already"], true);
    assert!(answer["said"].as_str().unwrap().contains("already signed up"), "{answer}");
}

#[test]
fn a_missing_name_or_an_address_that_is_not_one_is_refused_and_nothing_is_sent() {
    let joiner = Arc::new(Pretend::default());
    let s = session(joiner.clone());
    for (params, says) in [
        (json!({ "email": "ada@example.org" }), "needs name"),
        (json!({ "name": "Ada" }), "needs email"),
        (json!({ "email": "ada@example.org", "name": "   " }), "a name is needed"),
        (json!({ "email": "  ", "name": "Ada" }), "an email address is needed"),
        (json!({ "email": "ada@example", "name": "Ada" }), "does not look like an email address"),
        (json!({ "email": "ada@example.org", "name": "A".repeat(101) }), "longer than 100"),
    ] {
        let refused = s.execute("sign_up_for_news", &params).unwrap_err();
        assert!(refused.0.contains(says), "{params}: {refused}");
    }
    assert!(sent(&joiner).is_empty());
}

#[test]
fn a_sign_up_that_did_not_go_says_why_and_never_that_it_went() {
    let joiner = Arc::new(Pretend { fails: Some("Too many in an hour. Try again later.".into()), ..Pretend::default() });
    let failed = session(joiner).execute("sign_up_for_news", &json!({ "email": "ada@example.org", "name": "Ada" })).unwrap_err();
    assert_eq!(failed.0, "Too many in an hour. Try again later.");
}

#[test]
fn a_build_with_no_way_to_sign_up_says_so() {
    // No joiner was set up in this test program, and this session was given none.
    let s = Session::for_app(Who { actor: Actor::Agent, source: "mcp".into(), session: None }).unwrap();
    let refused = s.execute("sign_up_for_news", &json!({ "email": "ada@example.org", "name": "Ada" })).unwrap_err();
    assert!(refused.0.contains("without a way to sign up"), "{refused}");
}

#[test]
fn signing_up_needs_no_project_and_is_asked_before_it_runs_and_google_is_the_persons_alone() {
    let spec = bios_engine::command("sign_up_for_news").unwrap();
    assert!(!spec.needs_project());
    // Not a look: it sends something off the computer, so an agent's client asks first.
    assert_eq!(spec.effect, Effect::Write);
    assert!(spec.params.iter().all(|p| p.required), "a name and an address, both");
    assert!(spec.for_agents());
    let google = bios_engine::command("sign_up_with_google").unwrap();
    assert!(!google.needs_project() && !google.for_agents(), "it waits for a person at a browser");
}

#[test]
fn google_sign_in_opens_the_sites_page_in_the_browser_and_gives_back_who_signed_in() {
    // The command waits in real time, two seconds between questions, so this site answers the
    // first one; the wait itself, pending and blips and all, is tried with made-up time below.
    let joiner = Arc::new(Pretend::default());
    joiner.google.lock().unwrap().push_back(done("Ada Lovelace", "ada@example.org"));
    let pages = Arc::new(Pages::default());
    let dir = tempfile::tempdir().unwrap();
    let answer = session_in(joiner.clone(), dir.path()).with_browser(pages.clone()).execute("sign_up_with_google", &json!({})).unwrap();
    assert_eq!((answer["name"].clone(), answer["email"].clone()), (json!("Ada Lovelace"), json!("ada@example.org")));
    assert_eq!((answer["signed_up"].clone(), answer["signed_in"].clone()), (json!(true), json!(true)));
    assert!(!answer.to_string().contains(TOKEN), "the token is kept, never said");
    let kept = AccountFile::at(dir.path().join("account.json")).read().account.unwrap();
    assert_eq!(kept, account("Ada Lovelace", "ada@example.org"), "this computer is signed in, token and all");
    let opened = pages.0.lock().unwrap().clone();
    assert_eq!(opened.len(), 1);
    let id = opened[0].strip_prefix("https://stand-in.example/auth/google?s=").unwrap();
    assert!(id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{id}");
    assert_eq!(joiner.asked.lock().unwrap().as_slice(), [id], "the site is asked about the session the page was opened with");
}

#[test]
fn google_sign_in_that_failed_or_was_cancelled_says_so_and_a_build_without_a_browser_says_that() {
    let failing = Arc::new(Pretend::default());
    failing.google.lock().unwrap().push_back(Ok(SessionStatus::Failed("Google did not let you in.".into())));
    let failed = session(failing).with_browser(Arc::new(Pages::default())).execute("sign_up_with_google", &json!({})).unwrap_err();
    assert_eq!(failed.0, "Google did not let you in.");

    let waiting = Arc::new(Pretend::default());
    let cancel = Arc::new(AtomicBool::new(true));
    let s = session(waiting.clone()).with_browser(Arc::new(Pages::default()));
    let cancelled = s.execute_with("sign_up_with_google", &json!({}), Control::new(cancel, |_| {})).unwrap_err();
    assert!(cancelled.0.contains("cancelled"), "{cancelled}");
    assert!(waiting.asked.lock().unwrap().is_empty(), "a cancel before the first question asks nothing");

    // No browser was set up in this test program, and this session was given none.
    let refused = session(Arc::new(Pretend::default())).execute("sign_up_with_google", &json!({})).unwrap_err();
    assert!(refused.0.contains("without a way to open a browser"), "{refused}");
}

/// Made-up time: sleeping moves it on, nothing waits.
#[derive(Default)]
struct Clock {
    now: Cell<Duration>,
    slept: Cell<u32>,
}

impl Pace for Clock {
    fn elapsed(&self) -> Duration {
        self.now.get()
    }

    fn sleep(&self, how_long: Duration) {
        self.now.set(self.now.get() + how_long);
        self.slept.set(self.slept.get() + 1);
    }
}

/// Answers in turn, the last one for good, and counts the questions.
fn answers(list: Vec<Result<SessionStatus, String>>) -> (RefCell<VecDeque<Result<SessionStatus, String>>>, Cell<u32>) {
    (RefCell::new(list.into()), Cell::new(0))
}

fn wait(list: Vec<Result<SessionStatus, String>>, cancel_after: Option<u32>) -> (SessionEnd, u32, Duration) {
    let (queue, asked) = answers(list);
    let clock = Clock::default();
    let ask = || {
        asked.set(asked.get() + 1);
        let mut queue = queue.borrow_mut();
        if queue.len() > 1 { queue.pop_front() } else { queue.front().cloned() }.unwrap_or(Ok(SessionStatus::Pending))
    };
    let cancelled = || cancel_after.is_some_and(|n| asked.get() >= n);
    let end = wait_for_session(&ask, GOOGLE_EVERY, &clock, &cancelled);
    (end, asked.get(), clock.now.get())
}

#[test]
fn the_wait_asks_at_once_then_every_two_seconds_until_it_is_done() {
    let (end, asked, took) = wait(vec![Ok(SessionStatus::Pending), Ok(SessionStatus::Pending), done("Ada Lovelace", "ada@example.org")], None);
    assert_eq!(end, SessionEnd::Done(account("Ada Lovelace", "ada@example.org")));
    assert_eq!(asked, 3);
    assert_eq!(took, GOOGLE_EVERY * 2, "pending, pending, done");
}

#[test]
fn the_wait_stops_at_a_failure_with_the_sites_sentence() {
    let (end, asked, _) = wait(vec![Ok(SessionStatus::Pending), Ok(SessionStatus::Failed("Google did not let you in.".into()))], None);
    assert_eq!(end, SessionEnd::Failed("Google did not let you in.".into()));
    assert_eq!(asked, 2);
}

#[test]
fn a_blip_on_the_network_is_asked_again_and_does_not_end_the_wait() {
    let blips = vec![Err("the connection failed".to_string()), Err("usebios.bio answered 502".into()), Err("timed out".into())];
    let (end, asked, _) = wait(blips.into_iter().chain([done("Ada", "ada@example.org")]).collect(), None);
    assert_eq!(end, SessionEnd::Done(account("Ada", "ada@example.org")));
    assert_eq!(asked, 4);
    // Nothing but blips for the whole ten minutes is a wait that timed out, not one that failed.
    let (end, _, _) = wait(vec![Err("the connection failed".into())], None);
    assert_eq!(end, SessionEnd::TimedOut);
}

#[test]
fn the_wait_gives_up_after_ten_minutes_of_pending() {
    let (end, asked, took) = wait(vec![Ok(SessionStatus::Pending)], None);
    assert_eq!(end, SessionEnd::TimedOut);
    assert_eq!(took, SESSION_WAIT);
    assert_eq!(asked, 300, "every two seconds for ten minutes");
}

#[test]
fn a_cancel_ends_the_wait_between_two_questions_without_asking_again() {
    let (end, asked, took) = wait(vec![Ok(SessionStatus::Pending)], Some(3));
    assert_eq!(end, SessionEnd::Cancelled);
    assert_eq!(asked, 3);
    assert!(took <= GOOGLE_EVERY * 2 + Duration::from_millis(100), "felt within a tenth of a second: {took:?}");
    let (end, asked, _) = wait(vec![Ok(SessionStatus::Pending)], Some(0));
    assert_eq!((end, asked), (SessionEnd::Cancelled, 0));
}

#[test]
fn the_sites_answers_are_read_as_the_contract_says() {
    let joined = |body: &str| read_joined(200, body.as_bytes());
    assert_eq!(joined(r#"{"ok":true,"already":false,"confirm":true}"#), Ok(Joined { already: false, confirm: true }));
    assert_eq!(joined(r#"{"ok":true,"already":true,"confirm":false}"#), Ok(Joined { already: true, confirm: false }));
    assert_eq!(joined(r#"{"ok":true,"already":false}"#), Ok(Joined { already: false, confirm: false }), "an older site: signed up");
    assert_eq!(
        read_joined(429, br#"{"ok":false,"error":"Too many in an hour. Try again later."}"#).unwrap_err(),
        "Too many in an hour. Try again later."
    );

    assert_eq!(joined(r#"{"ok":true,"already":true,"confirm":true}"#), Ok(Joined { already: true, confirm: true }), "a sign-in link");

    let google = |body: &str| read_session(200, body.as_bytes());
    assert_eq!(google(r#"{"status":"pending"}"#), Ok(SessionStatus::Pending));
    let answer = format!(r#"{{"status":"done","uid":"u_42","name":"Ada Lovelace","email":"ada@example.org","device_token":"{TOKEN}"}}"#);
    assert_eq!(google(&answer), done("Ada Lovelace", "ada@example.org"));
    let late = google(r#"{"status":"done","uid":"u_42","name":"Ada Lovelace","email":"ada@example.org"}"#);
    assert_eq!(
        late,
        Ok(SessionStatus::Done(Account { device_token: None, ..account("Ada Lovelace", "ada@example.org") })),
        "read again later: no token"
    );
    assert_eq!(google(r#"{"status":"failed","error":"Google did not let you in."}"#), Ok(SessionStatus::Failed("Google did not let you in.".into())));
    assert!(matches!(google(r#"{"status":"failed"}"#), Ok(SessionStatus::Failed(said)) if !said.is_empty()), "a failure always says something");
    for unreadable in [r#"{"status":"done"}"#, r#"{"status":"maybe"}"#, "<html>", ""] {
        assert!(google(unreadable).is_err(), "{unreadable}: asked again, not taken as an answer");
    }
    assert!(read_session(502, br#"{"status":"done","email":"a@b.io"}"#).is_err(), "only a 200 is an answer");
}

#[test]
fn the_page_says_which_bios_asks_and_the_session_is_32_random_hex_digits() {
    assert_eq!(
        join::google_page("http://127.0.0.1:8799/", "0123456789abcdef0123456789abcdef", "0.1.16", "macOS 15.5"),
        "http://127.0.0.1:8799/auth/google?s=0123456789abcdef0123456789abcdef&version=0.1.16&os=macOS%2015.5"
    );
    assert_eq!(join::encode("Windows 11 & co/é"), "Windows%2011%20%26%20co%2F%C3%A9");
    let (a, b) = (join::new_session().unwrap(), join::new_session().unwrap());
    for id in [&a, &b] {
        assert!(id.len() == 32 && id.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)), "{id}");
    }
    assert_ne!(a, b);
}

/// A stand-in for usebios.bio: answers one request with `status` and `body`, and hands back the
/// request it got (its first line, its headers and its body, when it had one).
fn stand_in(status: &str, body: &str) -> (String, Receiver<(String, Vec<String>, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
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
        tx.send((first.trim().to_string(), headers, serde_json::from_slice(&body).unwrap_or(Value::Null))).unwrap();
    });
    (site, rx)
}

fn a_sign_up() -> SignUp {
    SignUp {
        email: "ada@example.org".into(),
        name: "Ada".into(),
        source: "app".into(),
        version: "0.1.16".into(),
        os: "macOS 15.5".into(),
        session: None,
    }
}

#[test]
fn usebios_posts_the_sign_up_as_json_with_exactly_the_sites_fields() {
    let (site, got) = stand_in("200 OK", r#"{"ok": true, "already": false, "confirm": true}"#);
    let with_session = a_sign_up().with_session("0123456789abcdef0123456789abcdef");
    assert_eq!(Usebios::at(&site).join(&with_session), Ok(Joined { already: false, confirm: true }));
    let (first, headers, body) = got.recv().unwrap();
    assert_eq!(first, "POST /api/join HTTP/1.1");
    assert!(headers.iter().any(|h| h.starts_with("content-type: application/json")), "{headers:?}");
    assert_eq!(
        body,
        json!({ "email": "ada@example.org", "name": "Ada", "source": "app", "version": "0.1.16", "os": "macOS 15.5", "session": "0123456789abcdef0123456789abcdef" })
    );
    let (site, got) = stand_in("200 OK", r#"{"ok": true, "already": false}"#);
    Usebios::at(&site).join(&a_sign_up()).unwrap();
    assert!(got.recv().unwrap().2.get("session").is_none(), "a sign-up without a session says nothing of one");
    let (site, got) = stand_in("200 OK", r#"{"ok": true, "already": true}"#);
    assert_eq!(Usebios::at(&site).joining_at(&format!("{site}/elsewhere")).join(&a_sign_up()), Ok(Joined { already: true, confirm: false }));
    assert_eq!(got.recv().unwrap().0, "POST /elsewhere HTTP/1.1", "BIOS_JOIN_URL's address, when one is given");
}

#[test]
fn usebios_asks_how_a_session_stands() {
    let body = format!(r#"{{"status": "done", "uid": "u_42", "name": "Ada Lovelace", "email": "ada@example.org", "device_token": "{TOKEN}"}}"#);
    let (site, got) = stand_in("200 OK", &body);
    let usebios = Usebios::at(&site);
    assert_eq!(usebios.session_status("00ff"), done("Ada Lovelace", "ada@example.org"));
    assert_eq!(got.recv().unwrap().0, "GET /api/session?s=00ff HTTP/1.1", "one place to ask, for email and Google alike");
    let page = usebios.google_page("00ff");
    assert!(page.starts_with(&format!("{site}/auth/google?s=00ff&version={}&os=", env!("CARGO_PKG_VERSION"))), "{page}");
}

#[test]
fn usebios_passes_on_what_the_site_said_when_it_kept_nothing() {
    let (site, _got) = stand_in("429 Too Many Requests", r#"{"ok": false, "error": "Too many in an hour. Try again later."}"#);
    assert_eq!(Usebios::at(&site).join(&a_sign_up()).unwrap_err(), "Too many in an hour. Try again later.", "as it is");
    let (site, _got) = stand_in("400 Bad Request", r#"{"ok": false, "error": "That address cannot receive email."}"#);
    assert_eq!(Usebios::at(&site).join(&a_sign_up()).unwrap_err(), "That address cannot receive email.");
    let (site, _got) = stand_in("502 Bad Gateway", "<html>bad gateway</html>");
    assert_eq!(Usebios::at(&site).join(&a_sign_up()).unwrap_err(), "usebios.bio did not sign you up (it answered 502)");
    let (site, _got) = stand_in("200 OK", r#"{"ok": false}"#);
    assert!(Usebios::at(&site).join(&a_sign_up()).unwrap_err().contains("may not have"), "a 200 that does not say ok is not a sign-up");
}

#[test]
fn usebios_with_nobody_answering_says_it_did_not_get_through() {
    // A port that was free a moment ago: nothing is listening on it.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let usebios = Usebios::at(&format!("http://127.0.0.1:{port}"));
    let failed = usebios.join(&a_sign_up()).unwrap_err();
    assert!(failed.starts_with("the sign-up did not get through to usebios.bio"), "{failed}");
    assert!(usebios.session_status("00ff").is_err(), "a blip, for the wait to ask again");
}

#[test]
fn a_cancel_from_another_thread_reaches_a_wait_in_progress() {
    // The window's Cancel: the command runs on its own thread, waiting on a site that says pending.
    let joiner = Arc::new(Pretend::default());
    let cancel = Arc::new(AtomicBool::new(false));
    let (flag, site) = (cancel.clone(), joiner.clone());
    let running = std::thread::spawn(move || {
        session(site).with_browser(Arc::new(Pages::default())).execute_with("sign_up_with_google", &json!({}), Control::new(flag, |_| {}))
    });
    while joiner.asked.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    cancel.store(true, Ordering::Relaxed);
    let ended = running.join().unwrap().unwrap_err();
    assert!(ended.0.contains("cancelled"), "{ended}");
}

#[test]
fn an_address_already_on_the_list_gets_a_sign_in_link_and_the_session_waits_for_it() {
    let joiner = Arc::new(Pretend { joined: Some(Joined { already: true, confirm: true }), ..Pretend::default() });
    let dir = tempfile::tempdir().unwrap();
    let answer = session_in(joiner, dir.path()).execute("sign_up_for_news", &json!({ "email": "ada@example.org", "name": "Ada" })).unwrap();
    let said = answer["said"].as_str().unwrap();
    assert!(said.contains("already signed up") && said.contains("sign-in link"), "{said}");
    assert_eq!(AccountFile::at(dir.path().join("account.json")).read().pending.len(), 1);
}

#[test]
fn check_sign_in_signs_this_computer_in_once_the_link_is_clicked_and_never_says_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let file = AccountFile::at(dir.path().join("account.json"));
    file.wait_for(Pending::new("aa", "ada@example.org", chrono::Utc::now())).unwrap();
    // Not clicked yet, then a blip: still waiting, nothing lost.
    for answer in [Ok(SessionStatus::Pending), Err("the connection failed".to_string())] {
        let joiner = Arc::new(Pretend::default());
        joiner.google.lock().unwrap().push_back(answer);
        let status = session_in(joiner, dir.path()).execute("check_sign_in", &json!({})).unwrap();
        assert_eq!((status["signed_in"].clone(), status["waiting"].clone()), (json!(false), json!(["ada@example.org"])));
    }
    // Clicked.
    let joiner = Arc::new(Pretend::default());
    joiner.google.lock().unwrap().push_back(done("Ada Lovelace", "ada@example.org"));
    let status = session_in(joiner.clone(), dir.path()).execute("check_sign_in", &json!({})).unwrap();
    assert_eq!((status["signed_in"].clone(), status["name"].clone()), (json!(true), json!("Ada Lovelace")));
    assert!(!status.to_string().contains(TOKEN));
    assert_eq!(joiner.asked.lock().unwrap().as_slice(), ["aa"]);
    let stored = file.read();
    assert_eq!(stored.account, Some(account("Ada Lovelace", "ada@example.org")));
    assert!(stored.pending.is_empty(), "answered");
}

#[test]
fn a_sign_up_the_site_says_failed_or_one_older_than_thirty_days_is_let_go() {
    let dir = tempfile::tempdir().unwrap();
    let file = AccountFile::at(dir.path().join("account.json"));
    file.wait_for(Pending::new("old", "old@example.org", chrono::Utc::now() - chrono::Duration::days(31))).unwrap();
    file.wait_for(Pending::new("bad", "ada@example.org", chrono::Utc::now())).unwrap();
    let joiner = Arc::new(Pretend::default());
    joiner.google.lock().unwrap().push_back(Ok(SessionStatus::Failed("That link has expired.".into())));
    let status = session_in(joiner.clone(), dir.path()).execute("check_sign_in", &json!({})).unwrap();
    assert_eq!(status["signed_in"], false);
    assert_eq!(joiner.asked.lock().unwrap().as_slice(), ["bad"], "the old one is not even asked about");
    assert!(file.read().pending.is_empty());
}

#[test]
fn account_status_says_who_is_signed_in_and_never_the_token_and_sign_out_forgets_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = AccountFile::at(dir.path().join("account.json"));
    let s = session_in(Arc::new(Pretend::default()), dir.path());
    assert_eq!(s.execute("account_status", &json!({})).unwrap()["signed_in"], false);
    file.sign_in(account("Ada Lovelace", "ada@example.org")).unwrap();
    let status = s.execute("account_status", &json!({})).unwrap();
    assert_eq!((status["name"].clone(), status["email"].clone()), (json!("Ada Lovelace"), json!("ada@example.org")));
    assert!(!status.to_string().contains(TOKEN), "{status}");
    assert!(!status.to_string().contains("u_42"), "nor anything else it was not asked for");
    let spec = bios_engine::command("account_status").unwrap();
    assert!(spec.for_agents() && spec.effect == Effect::Read && !spec.needs_project());
    let out = s.execute("sign_out", &json!({})).unwrap();
    assert!(out["said"].as_str().unwrap().contains("signed out"), "{out}");
    assert_eq!(file.read().account, None);
    for name in ["check_sign_in", "sign_out", "sign_up_with_google"] {
        assert!(!bios_engine::command(name).unwrap().for_agents(), "{name} is the person's");
    }
}
