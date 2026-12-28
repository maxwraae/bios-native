//! The first screen: the sign-up for news beside a welcome, before anything else on the first
//! launch, and again from Help > Sign Up for News… after that. The engine's `sign_up_for_news` and
//! `sign_up_with_google` run off the window's thread, so the window signs a person up exactly as
//! the command line would and never waits on the network or the browser.
//!
//! What became of it is remembered with the window's settings: signed up or skipped, it never opens
//! by itself again. A launch that ended before either shows it again.
//!
//! A sign-up signs this computer in. With Google that is done when Google is; by email it waits
//! for the emailed link, and `check_sign_in` asks about it every few seconds while the screen says
//! to check the email, and once in the background at each later launch. Who is signed in shows in
//! Settings > About, with a way to sign this computer out.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Once, OnceLock};
use std::time::{Duration, Instant};

use bios_engine::Session;
use bios_engine::join::{self, Browser, Joiner};
use bios_engine::verify::Control;
use bios_project::account::AccountFile;
use bios_project::{Actor, Who};
use bios_ui::signup::{self, Done, SignUpSheet, SignedUp, Stage};
use egui::Rect;
use serde_json::{Value, json};

use crate::App;
use crate::prefs::News;

/// How long a thank-you stays before the window is the person's again. Check your email waits
/// for Continue: it has something to do.
const THANKS_FOR: Duration = Duration::from_millis(2500);

/// One whole turn of the welcome panel's ring, in seconds: slow enough to be noticed only by
/// someone looking at it.
const TURN: f64 = 110.0;
/// How often the turning ring is drawn again: under a point of travel at its rim each time, and
/// little work for a window that is otherwise idle.
const TURN_FRAME: Duration = Duration::from_millis(50);

/// The answer of a command run off the window's thread.
type Answer = Receiver<Result<Value, String>>;

/// What the window was given in place of the program's own: the site, the browser and where the
/// account is kept. A test's.
#[derive(Clone, Default)]
pub(crate) struct Given {
    pub(crate) joiner: Option<Arc<dyn Joiner>>,
    pub(crate) browser: Option<Arc<dyn Browser>>,
    pub(crate) account_file: Option<PathBuf>,
}

#[derive(Default)]
pub struct SignUps {
    pub(crate) sheet: Option<SignUpSheet>,
    /// A sign-up by email on its way.
    work: Option<Answer>,
    /// A Google sign-in being waited for, and what stops the wait.
    google: Option<(Answer, Arc<AtomicBool>)>,
    /// A look at the sign-ups waiting for their emailed link, on its way.
    checking: Option<Answer>,
    /// When the next look is due, while the screen says to check the email; and when it began
    /// saying so, since it stops looking after a while (later launches look again).
    next_check: Option<Instant>,
    checks_since: Option<Instant>,
    /// What the window was given in place of the program's own: a test's.
    pub(crate) given: Given,
    /// When the thank-you went up.
    thanked: Option<Instant>,
    /// Who this computer is signed in as, for Settings > About: name and address.
    pub(crate) account: Option<(String, String)>,
    /// When the screen came up, on the interface's clock: where the ring's turn is counted from.
    shown: Option<f64>,
}

impl SignUps {
    pub fn is_open(&self) -> bool {
        self.sheet.is_some()
    }
}

/// What the form says when something is missing, in the order [`missing`] picks them.
pub(crate) const MISSING: [&str; 4] = [
    "Write your name and email address to sign up.",
    "Write your name to sign up.",
    "Write your email address to sign up.",
    "That email address doesn't look right. Check it and try again.",
];

/// What stops a sign-up going, said plainly: `None` once there is a name and an address that
/// looks like one.
pub(crate) fn missing(sheet: &SignUpSheet) -> Option<&'static str> {
    let (name, email) = (sheet.name.trim(), sheet.email.trim());
    match (name.is_empty(), email.is_empty()) {
        (true, true) => Some(MISSING[0]),
        (true, false) => Some(MISSING[1]),
        (false, true) => Some(MISSING[2]),
        (false, false) if !join::email_looks_right(email) => Some(MISSING[3]),
        (false, false) => None,
    }
}

/// Whether the system asks for less motion (on a Mac, Accessibility > Display > Reduce motion):
/// asked once, off the window's thread, and `None` until it has answered. Elsewhere, no.
fn reduce_motion() -> Option<bool> {
    static REDUCE: OnceLock<bool> = OnceLock::new();
    static ASKED: Once = Once::new();
    ASKED.call_once(|| {
        let _ = std::thread::Builder::new().name("bios-reduce-motion".into()).spawn(|| {
            let _ = REDUCE.set(system_reduces_motion());
        });
    });
    REDUCE.get().copied()
}

#[cfg(target_os = "macos")]
fn system_reduces_motion() -> bool {
    std::process::Command::new("/usr/bin/defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "1")
}

#[cfg(not(target_os = "macos"))]
fn system_reduces_motion() -> bool {
    false
}

/// An engine sentence, which starts small for an agent, as a person reads it on the screen.
fn sentence(said: &str) -> String {
    let mut chars = said.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// A command run off the window's thread, as the person, with the session given what the window
/// was given in place of the program's own; its answer arrives on the receiver.
fn run_off_thread(command: &'static str, params: Value, given: Given, cancel: Arc<AtomicBool>) -> Result<Answer, String> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name(format!("bios-{command}"))
        .spawn(move || {
            let who = Who { actor: Actor::Human, source: "window".into(), session: None };
            let session = Session::for_app(who).map(|s| given.apply(s));
            let control = Control::new(cancel, |_| {});
            let _ = tx.send(session.and_then(|s| s.execute_with(command, &params, control)).map_err(|f| f.0));
        })
        .map_err(|e| format!("the sign-up could not be started ({e})"))?;
    Ok(rx)
}

impl Given {
    /// `session`, given what the window was given.
    fn apply(self, mut session: Session) -> Session {
        if let Some(joiner) = self.joiner {
            session = session.with_joiner(joiner);
        }
        if let Some(browser) = self.browser {
            session = session.with_browser(browser);
        }
        if let Some(file) = self.account_file {
            session = session.with_account_file(file);
        }
        session
    }

    fn account_file(&self) -> Option<AccountFile> {
        self.account_file.clone().map(AccountFile::at).or_else(AccountFile::standard)
    }
}

/// The first name, for a thank-you: the first word of the name.
fn first_name(answer: &Value) -> String {
    answer["name"].as_str().and_then(|name| name.split_whitespace().next()).unwrap_or("").to_string()
}

impl App {
    fn news(&self) -> Option<News> {
        self.prefs.as_ref().map(|store| store.get().news)
    }

    /// The window has started, or a sheet that stood in front of the sign-up has closed: the
    /// first screen opens if the sign-up was never answered. A window without remembered
    /// settings, or one taking a picture, does not show it by itself; nor does one with the
    /// welcome sheet up, opened from Help or for a picture.
    pub(crate) fn signup_arrive(&mut self) {
        if self.shot.is_some() || self.welcome.is_some() || self.signups.is_open() || self.news() != Some(News::Unanswered) {
            return;
        }
        self.signup_open();
    }

    /// Connect on the welcome sheet, opened from Help while the sign-up was never answered, has
    /// just been closed: the sign-up comes now, as it would have after the welcome sheet. The
    /// person's own presses brought it, so a picture shows it too.
    pub(crate) fn signup_after_welcome(&mut self) {
        if self.welcome.is_some() || self.signups.is_open() || self.news() != Some(News::Unanswered) {
            return;
        }
        self.signup_open();
    }

    /// Help > Sign Up for News…, `--intro signup`, and the first launch: a fresh form, in front of
    /// whatever sheet was up.
    pub(crate) fn signup_open(&mut self) {
        self.intro = None;
        if self.welcome.take().is_some() {
            self.welcome_seen();
        }
        self.signups.thanked = None;
        let mut sheet = SignUpSheet::default();
        sheet.ready = missing(&sheet).is_none();
        self.signups.sheet = Some(sheet);
    }

    /// Does what was pressed on the screen.
    pub(crate) fn signed_up(&mut self, what: SignedUp) {
        match what {
            SignedUp::Submit => self.signup_send(),
            SignedUp::Google => self.signup_google(),
            SignedUp::Skip => {
                self.signups.sheet = None;
                // Skipping later, from Help, does not undo having signed up.
                if self.news() == Some(News::Unanswered) {
                    self.remember_news(News::Skipped);
                }
            }
            SignedUp::Cancel => {
                if let Some((_, cancel)) = self.signups.google.take() {
                    cancel.store(true, Ordering::Relaxed);
                }
                if let Some(sheet) = self.signups.sheet.as_mut() {
                    sheet.stage = Stage::Writing;
                }
            }
            SignedUp::Continue => {
                self.signups.sheet = None;
                self.signups.thanked = None;
                // The link may still be clicked: later launches look for it.
                self.signups.next_check = None;
                self.signups.checks_since = None;
            }
        }
    }

    fn remember_news(&mut self, news: News) {
        if let Some(store) = &mut self.prefs {
            store.update(|prefs| prefs.news = news);
        }
    }

    fn overrides(&self) -> Given {
        self.signups.given.clone()
    }

    /// Reads who this computer is signed in as, for Settings > About.
    pub(crate) fn account_refresh(&mut self) {
        let account = self.signups.given.account_file().and_then(|file| file.read().account);
        self.signups.account = account.map(|a| (a.name, a.email));
    }

    /// The window has started: a sign-up still waiting for its emailed link is looked at once, in
    /// the background, so a link clicked since signs this computer in without a word. A picture
    /// asks nothing.
    pub(crate) fn signin_resume(&mut self) {
        self.account_refresh();
        if self.shot.is_some() {
            return;
        }
        let waiting = self.signups.given.account_file().is_some_and(|file| !file.read().pending.is_empty());
        if waiting {
            self.signup_check();
        }
    }

    /// One look at the sign-ups waiting for their emailed link, through `check_sign_in`, on its
    /// own thread.
    fn signup_check(&mut self) {
        if self.signups.checking.is_some() {
            return;
        }
        if let Ok(rx) = run_off_thread("check_sign_in", json!({}), self.overrides(), Arc::default()) {
            self.signups.checking = Some(rx);
        }
    }

    /// Settings > About's Sign out of this computer: `sign_out`, which only forgets the account
    /// here.
    pub(crate) fn sign_out(&mut self) {
        let who = Who { actor: Actor::Human, source: "window".into(), session: None };
        let done = Session::for_app(who).and_then(|s| self.signups.given.clone().apply(s).execute("sign_out", &json!({})));
        if let Err(why) = done {
            self.problem = Some(sentence(&why.0));
        }
        self.account_refresh();
    }

    /// A look at the waiting sign-ups came back: signed in, the screen (if it is still saying to
    /// check the email) says so; otherwise it looks again in a few seconds, for a while.
    fn signup_checked(&mut self, done: Result<Value, String>) {
        self.signups.checking = None;
        let Ok(answer) = done else {
            return;
        };
        if answer["signed_in"].as_bool() != Some(true) {
            return;
        }
        self.account_refresh();
        self.signups.next_check = None;
        self.signups.checks_since = None;
        if let Some(sheet) = self.signups.sheet.as_mut().filter(|s| matches!(s.stage, Stage::Done(Done::CheckEmail(_) | Done::SignInLink(_)))) {
            sheet.stage = Stage::Done(Done::SignedIn(first_name(&answer)));
            self.signups.thanked = Some(Instant::now());
        }
    }

    /// Sends what the form holds through `sign_up_for_news`, on its own thread. Nothing goes while
    /// a name or a plausible address is missing, or while one is already on its way.
    pub(crate) fn signup_send(&mut self) {
        let overrides = self.overrides();
        let Some(sheet) = self.signups.sheet.as_mut().filter(|s| s.stage == Stage::Writing) else {
            return;
        };
        if let Some(missing) = missing(sheet) {
            sheet.problem = Some(missing.to_string());
            return;
        }
        sheet.stage = Stage::Sending;
        sheet.problem = None;
        let params = json!({ "email": sheet.email.trim(), "name": sheet.name.trim() });
        match run_off_thread("sign_up_for_news", params, overrides, Arc::default()) {
            Ok(rx) => self.signups.work = Some(rx),
            Err(why) => self.signup_settle(Err(why)),
        }
    }

    /// Continue with Google: `sign_up_with_google` opens Google sign-in in the browser and waits,
    /// on its own thread, while the screen says to finish there. Cancel stops the wait.
    pub(crate) fn signup_google(&mut self) {
        let overrides = self.overrides();
        let Some(sheet) = self.signups.sheet.as_mut().filter(|s| s.stage == Stage::Writing) else {
            return;
        };
        sheet.stage = Stage::Browser;
        sheet.problem = None;
        let cancel = Arc::new(AtomicBool::new(false));
        match run_off_thread("sign_up_with_google", json!({}), overrides, cancel.clone()) {
            Ok(rx) => self.signups.google = Some((rx, cancel)),
            Err(why) => self.signup_google_settle(Err(why)),
        }
    }

    /// A sign-up that went is remembered and its outcome said, even when the screen was skipped
    /// while it was on its way; one that did not keeps what was typed and says why.
    pub(crate) fn signup_settle(&mut self, done: Result<Value, String>) {
        self.signups.work = None;
        match done {
            Ok(answer) => {
                self.remember_news(News::SignedUp);
                let Some(sheet) = self.signups.sheet.as_mut() else {
                    return;
                };
                let email = answer["what_was_sent"]["email"].as_str().map_or_else(|| sheet.email.trim().to_string(), str::to_string);
                let done = match (answer["confirm"].as_bool() == Some(true), answer["already"].as_bool() == Some(true)) {
                    (true, false) => Done::CheckEmail(email),
                    (true, true) => Done::SignInLink(email),
                    (false, true) => Done::Already,
                    (false, false) => Done::SignedUp,
                };
                // Check your email has something to do, so it waits for Continue, and meanwhile
                // looks every few seconds for the link to have been clicked.
                let link = matches!(done, Done::CheckEmail(_) | Done::SignInLink(_));
                self.signups.thanked = (!link).then(Instant::now);
                if link {
                    let now = Instant::now();
                    self.signups.checks_since = Some(now);
                    self.signups.next_check = Some(now + join::EMAIL_EVERY);
                }
                sheet.stage = Stage::Done(done);
            }
            Err(why) => {
                if let Some(sheet) = self.signups.sheet.as_mut() {
                    sheet.stage = Stage::Writing;
                    sheet.problem = Some(sentence(&why));
                }
            }
        }
    }

    /// Google sign-in finished: signed up as the name Google gave, no confirmation needed, since
    /// Google has checked the address. One that failed or timed out is back at the form, saying
    /// why.
    pub(crate) fn signup_google_settle(&mut self, done: Result<Value, String>) {
        self.signups.google = None;
        match done {
            Ok(answer) => {
                self.remember_news(News::SignedUp);
                self.account_refresh();
                if let Some(sheet) = self.signups.sheet.as_mut() {
                    sheet.stage = Stage::Done(Done::SignedIn(first_name(&answer)));
                    self.signups.thanked = Some(Instant::now());
                }
            }
            Err(why) => {
                if let Some(sheet) = self.signups.sheet.as_mut() {
                    sheet.stage = Stage::Writing;
                    sheet.problem = Some(sentence(&why));
                }
            }
        }
    }

    /// The first screen over the whole window, `full`, when it is open, and the answers to what is
    /// on its way.
    pub(crate) fn signup_layer(&mut self, ui: &mut egui::Ui, full: Rect) {
        if let Some(done) = self.signups.work.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.signup_settle(done);
        }
        if let Some(done) = self.signups.google.as_ref().and_then(|(rx, _)| rx.try_recv().ok()) {
            self.signup_google_settle(done);
        }
        if let Some(done) = self.signups.checking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.signup_checked(done);
        }
        // While the screen says to check the email, a look every few seconds, for a while.
        if let (Some(due), Some(since)) = (self.signups.next_check, self.signups.checks_since) {
            let now = Instant::now();
            if now.duration_since(since) >= join::SESSION_WAIT {
                self.signups.next_check = None;
                self.signups.checks_since = None;
            } else if now >= due && self.signups.checking.is_none() {
                self.signup_check();
                self.signups.next_check = Some(now + join::EMAIL_EVERY);
            } else {
                ui.ctx().request_repaint_after(due.saturating_duration_since(now));
            }
        }
        if self.signups.work.is_some() || self.signups.google.is_some() || self.signups.checking.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        if let Some(at) = self.signups.thanked {
            match THANKS_FOR.checked_sub(at.elapsed()) {
                Some(left) if !left.is_zero() => ui.ctx().request_repaint_after(left),
                _ => self.signed_up(SignedUp::Continue),
            }
        }
        let Some(sheet) = self.signups.sheet.as_mut() else {
            self.signups.shown = None;
            return;
        };
        // The ring turns while the screen shows it, unless the system asks for less motion; the
        // window is drawn again only as often as the turn needs, and not at all once it is closed.
        let clock = ui.input(|i| i.time);
        let since = clock - *self.signups.shown.get_or_insert(clock);
        let panel = full.width() >= bios_ui::theme::TOKENS.first_run.split_min;
        let turning = panel && reduce_motion() == Some(false);
        // Clockwise, as a clock turns: the start of the molecule moves right from the top.
        let turn = if turning { -since / TURN } else { 0.0 };
        if turning {
            ui.ctx().request_repaint_after(TURN_FRAME);
        }
        let now = missing(sheet);
        sheet.ready = now.is_none();
        // A plain "write your name" goes once what it asked for is there.
        if sheet.problem.as_deref().is_some_and(|said| MISSING.contains(&said) && now != Some(said)) {
            sheet.problem = None;
        }
        // The window's head stays its drag handle while the screen covers it.
        let mut head = |ui: &mut egui::Ui, band: Rect| {
            craft_window::title_bar::empty_area(ui, band);
        };
        if let Some(what) = signup::show(ui, full, sheet, (join::PRIVACY, turn), &mut head) {
            self.signed_up(what);
        }
    }

    /// Waits for the sign-up on its way, as frames would, and settles it.
    #[cfg(test)]
    pub(crate) fn signup_wait(&mut self) {
        let done = self.signups.work.as_ref().and_then(|rx| rx.recv_timeout(Duration::from_secs(10)).ok());
        if let Some(done) = done {
            self.signup_settle(done);
        }
    }

    /// Waits for a look at the waiting sign-ups, as frames would, and settles it.
    #[cfg(test)]
    pub(crate) fn signup_check_wait(&mut self) {
        let done = self.signups.checking.as_ref().and_then(|rx| rx.recv_timeout(Duration::from_secs(10)).ok());
        if let Some(done) = done {
            self.signup_checked(done);
        }
    }

    /// The look the screen makes every few seconds, made now, for a test that has no frames.
    #[cfg(test)]
    pub(crate) fn signup_check_now(&mut self) {
        self.signup_check();
    }

    /// Waits for Google sign-in, as frames would, and settles it.
    #[cfg(test)]
    pub(crate) fn signup_google_wait(&mut self) {
        let done = self.signups.google.as_ref().and_then(|(rx, _)| rx.recv_timeout(Duration::from_secs(10)).ok());
        if let Some(done) = done {
            self.signup_google_settle(done);
        }
    }
}
