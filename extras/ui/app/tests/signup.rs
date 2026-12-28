//! The first screen: on the first launch it comes before anything else, sends what was typed
//! through the engine's `sign_up_for_news` or signs in with Google through `sign_up_with_google`
//! (here to a pretend site and a pretend browser), and once signed up or skipped never opens by
//! itself again.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bios_engine::join::{Account, Browser, Joined, Joiner, SessionStatus, SignUp};
use bios_project::account::{AccountFile, Pending};
use bios_ui::signup::{Done, SignedUp, Stage};
use craft_settings::{Location, SettingsStore};

use crate::prefs::{News, Prefs};
use crate::{App, menus};

#[derive(Default)]
struct Pretend {
    sent: Mutex<Vec<SignUp>>,
    joined: Option<Joined>,
    fails: Option<String>,
    /// Google's answers, one a question, the last one for good.
    google: Mutex<VecDeque<Result<SessionStatus, String>>>,
}

impl Joiner for Pretend {
    fn join(&self, sign_up: &SignUp) -> Result<Joined, String> {
        if let Some(why) = &self.fails {
            return Err(why.clone());
        }
        self.sent.lock().unwrap().push(sign_up.clone());
        Ok(self.joined.unwrap_or(Joined { already: false, confirm: true }))
    }

    fn google_page(&self, session: &str) -> String {
        format!("https://stand-in.example/auth/google?s={session}")
    }

    fn session_status(&self, _session: &str) -> Result<SessionStatus, String> {
        let mut answers = self.google.lock().unwrap();
        if answers.len() > 1 { answers.pop_front() } else { answers.front().cloned() }.unwrap_or(Ok(SessionStatus::Pending))
    }
}

/// Keeps the pages it was asked to open, and opens none.
#[derive(Default)]
struct Pages(Mutex<Vec<String>>);

impl Browser for Pages {
    fn open(&self, url: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(url.to_string());
        Ok(())
    }
}

/// The token every pretend sign-in hands out: nothing the window shows may carry it.
const TOKEN: &str = "tok_7d1e9c3a5b0f8e2d4c6a9b1f3e5d7c0a2b4e6f8a1c";

fn ada() -> Account {
    Account { uid: "u_42".into(), name: "Ada Lovelace".into(), email: "ada@example.org".into(), device_token: Some(TOKEN.into()) }
}

/// A first launch, with a pretend site and browser, and an account file in a folder of its own
/// (kept alive by the test through the returned directory).
fn first_run_in(joiner: Arc<Pretend>) -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app.signups.given.joiner = Some(joiner);
    app.signups.given.browser = Some(Arc::new(Pages::default()));
    app.signups.given.account_file = Some(dir.path().join("account.json"));
    (app, dir)
}

fn account_file(dir: &tempfile::TempDir) -> AccountFile {
    AccountFile::at(dir.path().join("account.json"))
}

fn news(app: &App) -> News {
    app.prefs.as_ref().unwrap().get().news
}

fn write(app: &mut App, name: &str, email: &str) {
    let sheet = app.signups.sheet.as_mut().expect("the first screen is open");
    sheet.name = name.into();
    sheet.email = email.into();
}

fn stage(app: &App) -> Option<Stage> {
    app.signups.sheet.as_ref().map(|s| s.stage.clone())
}

fn problem(app: &App) -> String {
    app.signups.sheet.as_ref().and_then(|s| s.problem.clone()).unwrap_or_default()
}

#[test]
fn the_first_launch_opens_the_first_screen_and_not_now_is_remembered() {
    let (mut app, _dir) = first_run_in(Arc::default());
    app.signup_arrive();
    assert!(app.signups.is_open(), "the first screen, before anything else");
    assert!(app.welcome.is_none(), "the welcome sheet waits under Help");
    assert_eq!(news(&app), News::Unanswered, "opening it alone answers nothing");
    app.signed_up(SignedUp::Skip);
    assert!(!app.signups.is_open(), "straight into the app");
    assert_eq!(news(&app), News::Skipped);
    // The next launch, and the welcome sheet opened and closed from Help: nothing by itself.
    app.signup_arrive();
    app.command(menus::WELCOME);
    app.command(menus::WELCOME);
    assert!(!app.signups.is_open(), "Not Now is never asked again");
}

#[test]
fn an_install_that_saw_the_welcome_but_never_answered_gets_the_first_screen_once() {
    let (mut app, _dir) = first_run_in(Arc::default());
    if let Some(store) = &mut app.prefs {
        store.update(|prefs| prefs.intro_seen.push("welcome".into()));
    }
    app.signup_arrive();
    assert!(app.signups.is_open());
    // The window closes here, the screen unanswered. The next launch has the same settings.
    let (mut next, _next_dir) = first_run_in(Arc::default());
    next.prefs = app.prefs.take();
    next.signup_arrive();
    assert!(next.signups.is_open(), "never answered, it comes again");
    next.signed_up(SignedUp::Skip);
    next.signup_arrive();
    assert!(!next.signups.is_open());
}

#[test]
fn signing_up_by_email_sends_what_was_typed_and_says_to_check_the_email() {
    let joiner = Arc::new(Pretend::default());
    let (mut app, _dir) = first_run_in(joiner.clone());
    app.signup_arrive();
    write(&mut app, "  Ada Lovelace ", " ada@example.org ");
    app.signed_up(SignedUp::Submit);
    assert_eq!(stage(&app), Some(Stage::Sending), "Sign Up waits while it goes");
    app.signed_up(SignedUp::Submit);
    app.signed_up(SignedUp::Google);
    app.signup_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::CheckEmail("ada@example.org".into()))));
    let (title, says) = Done::CheckEmail("ada@example.org".into()).says();
    assert_eq!(title, "Check your email");
    assert!(says.starts_with("We sent a link to ada@example.org. Click it to finish signing up."), "{says}");
    assert_eq!(news(&app), News::SignedUp, "remembered as answered, so it never nags");
    let sent = joiner.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1, "pressed twice, and Google while it went: sent once");
    assert_eq!(
        sent[0],
        SignUp {
            email: "ada@example.org".into(),
            name: "Ada Lovelace".into(),
            source: "app".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            os: bios_engine::join::system(),
            session: sent[0].session.clone(),
        }
    );
    assert!(sent[0].session.as_ref().is_some_and(|s| s.len() == 32), "every sign-up carries a session, to sign this computer in");
    app.signed_up(SignedUp::Continue);
    assert!(!app.signups.is_open(), "then into the app");
    app.signup_arrive();
    assert!(!app.signups.is_open(), "signed up, it never opens by itself again");
}

#[test]
fn an_address_already_confirmed_and_an_older_site_are_each_said_as_they_are() {
    let (mut app, _dir) = first_run_in(Arc::new(Pretend { joined: Some(Joined { already: true, confirm: false }), ..Pretend::default() }));
    app.signup_open();
    write(&mut app, "Ada", "ada@example.org");
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::Already)));
    assert_eq!(Done::Already.says().0, "You're already signed up.");
    assert_eq!(news(&app), News::SignedUp);

    let (mut app, _dir) = first_run_in(Arc::new(Pretend { joined: Some(Joined { already: false, confirm: false }), ..Pretend::default() }));
    app.signup_open();
    write(&mut app, "Ada", "ada@example.org");
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::SignedUp)), "no confirm said: signed up, as before");
    assert_eq!(news(&app), News::SignedUp);
}

#[test]
fn continue_with_google_waits_for_the_browser_and_thanks_by_first_name() {
    let joiner = Arc::new(Pretend::default());
    joiner.google.lock().unwrap().push_back(Ok(SessionStatus::Done(ada())));
    let pages = Arc::new(Pages::default());
    let (mut app, _dir) = first_run_in(joiner.clone());
    app.signups.given.browser = Some(pages.clone());
    app.signup_arrive();
    app.signed_up(SignedUp::Google);
    assert_eq!(stage(&app), Some(Stage::Browser), "finish in your browser");
    app.signup_google_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::SignedIn("Ada".into()))));
    assert_eq!(Done::SignedIn("Ada".into()).says().0, "You're signed up, Ada.");
    assert_eq!(news(&app), News::SignedUp);
    let opened = pages.0.lock().unwrap().clone();
    assert_eq!(opened.len(), 1, "the browser was opened once");
    assert!(opened[0].starts_with("https://stand-in.example/auth/google?s="), "{}", opened[0]);
    assert!(joiner.sent.lock().unwrap().is_empty(), "nothing was typed, nothing was sent by email");
}

#[test]
fn google_sign_in_that_failed_is_said_on_the_form_with_what_was_typed_kept() {
    let joiner = Arc::new(Pretend::default());
    joiner.google.lock().unwrap().push_back(Ok(SessionStatus::Failed("Google did not give us your email address.".into())));
    let (mut app, _dir) = first_run_in(joiner);
    app.signup_open();
    write(&mut app, "Ada", "");
    app.signed_up(SignedUp::Google);
    app.signup_google_wait();
    assert_eq!(stage(&app), Some(Stage::Writing));
    assert_eq!(problem(&app), "Google did not give us your email address.");
    assert_eq!(app.signups.sheet.as_ref().map(|s| s.name.as_str()), Some("Ada"));
    assert_eq!(news(&app), News::Unanswered);
}

#[test]
fn cancel_while_the_browser_is_open_goes_back_to_the_form_and_its_answer_is_let_go() {
    let joiner = Arc::new(Pretend::default());
    let (mut app, _dir) = first_run_in(joiner.clone());
    app.signup_open();
    app.signed_up(SignedUp::Google);
    assert_eq!(stage(&app), Some(Stage::Browser));
    app.signed_up(SignedUp::Cancel);
    assert_eq!(stage(&app), Some(Stage::Writing), "back to the form");
    // The site answers after all: the wait was stopped, so nothing comes of it.
    joiner.google.lock().unwrap().push_back(Ok(SessionStatus::Done(Account { name: "Ada".into(), ..ada() })));
    app.signup_google_wait();
    assert_eq!(stage(&app), Some(Stage::Writing));
    assert_eq!(news(&app), News::Unanswered);
}

#[test]
fn a_missing_name_or_an_address_that_is_not_one_is_said_on_the_form_and_nothing_goes() {
    let joiner = Arc::new(Pretend::default());
    let (mut app, _dir) = first_run_in(joiner.clone());
    app.signup_open();
    for (name, email, says) in [
        ("", "", "Write your name and email address to sign up."),
        ("", "ada@example.org", "Write your name to sign up."),
        ("Ada", "  ", "Write your email address to sign up."),
        ("Ada", "ada@example", "That email address doesn't look right. Check it and try again."),
        ("Ada", "ada example.org", "That email address doesn't look right. Check it and try again."),
    ] {
        write(&mut app, name, email);
        app.signed_up(SignedUp::Submit);
        assert_eq!(stage(&app), Some(Stage::Writing), "{name:?} {email:?}");
        assert_eq!(problem(&app), says);
    }
    assert!(joiner.sent.lock().unwrap().is_empty());
    assert_eq!(news(&app), News::Unanswered);
}

#[test]
fn a_sign_up_that_did_not_go_keeps_what_was_typed_says_why_and_can_be_tried_again_or_skipped() {
    let joiner = Arc::new(Pretend { fails: Some("Too many in an hour. Try again later.".into()), ..Pretend::default() });
    let (mut app, _dir) = first_run_in(joiner);
    app.signup_open();
    write(&mut app, "Ada", "ada@example.org");
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    let sheet = app.signups.sheet.as_ref().expect("still open, to try again");
    assert_eq!((sheet.name.as_str(), sheet.email.as_str(), sheet.stage.clone()), ("Ada", "ada@example.org", Stage::Writing));
    assert_eq!(problem(&app), "Too many in an hour. Try again later.", "the site's sentence, as it is");
    assert_eq!(news(&app), News::Unanswered);
    // Offline: the engine's sentence, as a person reads it.
    app.signups.given.joiner = Some(Arc::new(Pretend {
        fails: Some("the sign-up did not get through to usebios.bio: the connection failed; is this computer online?".into()),
        ..Pretend::default()
    }));
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    assert!(problem(&app).starts_with("The sign-up did not get through"), "{}", problem(&app));
    app.signed_up(SignedUp::Skip);
    assert_eq!(news(&app), News::Skipped);
}

#[test]
fn help_reopens_the_first_screen_and_not_now_there_keeps_a_sign_up_made_before() {
    let (mut app, _dir) = first_run_in(Arc::default());
    app.signup_open();
    write(&mut app, "Ada", "ada@example.org");
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    app.signed_up(SignedUp::Continue);
    app.command(menus::SIGN_UP);
    let sheet = app.signups.sheet.as_ref().expect("Help > Sign Up for News… opens it");
    assert_eq!((sheet.name.as_str(), sheet.stage.clone()), ("", Stage::Writing), "a fresh form");
    write(&mut app, "Half", "");
    app.command(menus::SIGN_UP);
    assert_eq!(app.signups.sheet.as_ref().map(|s| s.name.as_str()), Some("Half"), "a second open keeps what was typed");
    app.signed_up(SignedUp::Skip);
    assert_eq!(news(&app), News::SignedUp);
}

#[test]
fn a_picture_or_a_window_without_settings_does_not_open_the_first_screen_by_itself() {
    let mut app = App::new(Some("out.png".into()), Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app.signup_arrive();
    assert!(!app.signups.is_open(), "a picture");
    let mut app = App::new(None, Duration::ZERO);
    app.signup_arrive();
    assert!(!app.signups.is_open(), "no settings");
    app.command(menus::SIGN_UP);
    assert!(app.signups.is_open(), "Help still opens it");
    app.signed_up(SignedUp::Skip);
    assert!(!app.signups.is_open());
}

#[test]
fn what_became_of_the_sign_up_is_written_to_the_settings_file_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = SettingsStore::<Prefs>::open(Location::Dir(dir.path().to_path_buf()));
    assert_eq!(store.get().news, News::Unanswered);
    store.update(|prefs| prefs.news = News::Skipped);
    store.flush().unwrap();
    let written = std::fs::read_to_string(dir.path().join("config.toml")).unwrap();
    assert!(written.contains("news = \"skipped\""), "{written}");
    let (again, report) = SettingsStore::<Prefs>::open(Location::Dir(dir.path().to_path_buf()));
    assert!(!report.has_problems());
    assert_eq!(again.get().news, News::Skipped);
}

#[test]
fn the_link_clicked_while_the_screen_waits_signs_this_computer_in_and_says_so() {
    let joiner = Arc::new(Pretend::default());
    let (mut app, dir) = first_run_in(joiner.clone());
    app.signup_open();
    write(&mut app, "Ada Lovelace", "ada@example.org");
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::CheckEmail("ada@example.org".into()))));
    let pending = account_file(&dir).read().pending;
    assert_eq!(pending.len(), 1, "the session waits for its link");
    assert_eq!(Some(pending[0].session.clone()), joiner.sent.lock().unwrap()[0].session, "the one that went with the sign-up");
    // Not clicked yet: the screen still says to check the email.
    app.signup_check_now();
    app.signup_check_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::CheckEmail("ada@example.org".into()))));
    // Clicked.
    joiner.google.lock().unwrap().push_back(Ok(SessionStatus::Done(ada())));
    app.signup_check_now();
    app.signup_check_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::SignedIn("Ada".into()))));
    assert_eq!(account_file(&dir).read().account, Some(ada()), "kept, token and all");
    assert_eq!(app.signups.account, Some(("Ada Lovelace".into(), "ada@example.org".into())), "what Settings shows: no token");
}

#[test]
fn an_address_already_signed_up_is_sent_a_sign_in_link() {
    let (mut app, _dir) = first_run_in(Arc::new(Pretend { joined: Some(Joined { already: true, confirm: true }), ..Pretend::default() }));
    app.signup_open();
    write(&mut app, "Ada", "ada@example.org");
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::SignInLink("ada@example.org".into()))));
    let (title, says) = Done::SignInLink("ada@example.org".into()).says();
    assert_eq!(title, "Check your email");
    assert_eq!(says, "You're already signed up. We sent a sign-in link to ada@example.org \u{2014} click it to sign in this computer.");
}

#[test]
fn a_link_clicked_after_the_screen_closed_signs_this_computer_in_at_the_next_launch() {
    let joiner = Arc::new(Pretend::default());
    let (mut app, dir) = first_run_in(joiner.clone());
    app.signup_open();
    write(&mut app, "Ada Lovelace", "ada@example.org");
    app.signed_up(SignedUp::Submit);
    app.signup_wait();
    app.signed_up(SignedUp::Continue);
    assert!(!app.signups.is_open());
    assert_eq!(account_file(&dir).read().pending.len(), 1, "still waiting, on this computer");
    // The link is clicked; the window is opened again later.
    joiner.google.lock().unwrap().push_back(Ok(SessionStatus::Done(ada())));
    let mut next = App::new(None, Duration::ZERO);
    next.prefs = app.prefs.take();
    next.signups.given = app.signups.given.clone();
    next.signin_resume();
    next.signup_check_wait();
    assert!(!next.signups.is_open(), "no screen: it happens without a word");
    assert_eq!(account_file(&dir).read().account, Some(ada()));
    assert!(account_file(&dir).read().pending.is_empty());
    assert_eq!(next.signups.account, Some(("Ada Lovelace".into(), "ada@example.org".into())));
}

#[test]
fn a_launch_with_nothing_waiting_asks_nothing_and_a_picture_never_asks() {
    let joiner = Arc::new(Pretend::default());
    let (mut app, _dir) = first_run_in(joiner.clone());
    app.signin_resume();
    app.signup_check_wait();
    let (mut picture, dir) = first_run_in(joiner);
    account_file(&dir).wait_for(Pending::new("aa", "ada@example.org", chrono::Utc::now())).unwrap();
    picture.shot = Some("out.png".into());
    picture.signin_resume();
    picture.signup_check_wait();
    assert_eq!(account_file(&dir).read().pending.len(), 1, "a picture leaves it waiting");
}

#[test]
fn google_signs_this_computer_in_and_sign_out_forgets_it_here() {
    let joiner = Arc::new(Pretend::default());
    joiner.google.lock().unwrap().push_back(Ok(SessionStatus::Done(ada())));
    let (mut app, dir) = first_run_in(joiner);
    app.signup_open();
    app.signed_up(SignedUp::Google);
    app.signup_google_wait();
    assert_eq!(stage(&app), Some(Stage::Done(Done::SignedIn("Ada".into()))));
    assert_eq!(account_file(&dir).read().account, Some(ada()));
    assert_eq!(app.signups.account, Some(("Ada Lovelace".into(), "ada@example.org".into())));
    app.sign_out();
    assert_eq!(account_file(&dir).read().account, None);
    assert_eq!(app.signups.account, None, "Settings > About says not signed in");
    assert_eq!(news(&app), News::SignedUp, "signing out leaves the sign-up for news as it is");
}
