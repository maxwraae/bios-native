//! Signing up for news from the people who make Bios: new versions and the occasional note.
//!
//! Two ways, each a command in the registry like every other. `sign_up_for_news` sends a name and
//! an address; the site then mails a link that finishes it (double opt-in). `sign_up_with_google`
//! opens Google sign-in in the person's browser and waits for the site to say it is done; it needs
//! a person at a browser, so it is the person's alone and MCP does not offer it.
//!
//! Either way signs this computer in, with no password: each sign-up carries a session, and when
//! the site says the session is done (the link clicked, or Google finished) it gives the computer
//! its account and a device token, kept in Bios's settings folder (`bios_project::account`). A
//! sign-up by email does not wait for its link: its session is kept as pending, and
//! `check_sign_in` asks about it, while the screen says to check the email and at later launches.
//!
//! Where they go is not the engine's to decide, as with reports: the program running the engine
//! sets up [`Usebios`] and the system's browser once at start ([`set_up`]), and a test hands a
//! session its own [`Joiner`] and [`Browser`] ([`crate::Session::with_joiner`],
//! [`crate::Session::with_browser`]), so no test ever reaches the site or opens a browser.
//! `BIOS_SITE_URL` points [`set_up`] at a stand-in, to try it on one computer, and `BIOS_BROWSER=print`
//! writes the page to open on the standard error in place of opening it.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::report;

pub use bios_project::account::Account;

/// usebios.bio: it keeps the address, and the people who make Bios write from it. Sign-ups go to
/// its `/api/join`, Google sign-in to its `/auth/google`.
pub const SITE: &str = "https://usebios.bio";
/// Names a stand-in for [`SITE`], for trying sign-ups on one computer.
pub const SITE_VAR: &str = "BIOS_SITE_URL";
/// Names an address for the sign-up by email alone, in place of `<site>/api/join`.
pub const JOIN_VAR: &str = "BIOS_JOIN_URL";
/// `print`: the page Google sign-in would open is written to the standard error instead.
pub const BROWSER_VAR: &str = "BIOS_BROWSER";
/// What the people who make Bios do with an address, said in full.
pub const PRIVACY: &str = "https://usebios.bio/privacy";

/// The longest address mail carries (RFC 5321's limit on a path).
pub const EMAIL_LIMIT: usize = 254;
/// The longest name kept, in characters.
pub const NAME_LIMIT: usize = 100;

/// How long Bios waits on a session while the person finishes it: Google sign-in in their
/// browser, or the link in their email while the screen asks them to look for it.
pub const SESSION_WAIT: Duration = Duration::from_secs(10 * 60);
/// How often it asks the site about a Google sign-in.
pub const GOOGLE_EVERY: Duration = Duration::from_secs(2);
/// How often it asks about a sign-up by email while the screen says to check the email.
pub const EMAIL_EVERY: Duration = Duration::from_secs(3);
/// The longest a cancel goes unnoticed while it waits between two questions.
const CANCEL_FELT: Duration = Duration::from_millis(100);

/// One sign-up, exactly as it is sent: what the person typed, Bios's version and the operating
/// system. Nothing else about the person or their work leaves the computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SignUp {
    pub email: String,
    pub name: String,
    /// Where the sign-up was made, as the site counts them: always `app`, for Bios itself.
    pub source: String,
    pub version: String,
    pub os: String,
    /// The session that signs this computer in once the emailed link is clicked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

impl SignUp {
    /// The same sign-up, carrying `session` to sign this computer in.
    pub fn with_session(self, session: &str) -> SignUp {
        SignUp { session: Some(session.to_string()), ..self }
    }

    /// A sign-up for `email` and `name`, trimmed, from this copy of Bios on this computer; or why
    /// it cannot be one, before anything is sent.
    pub fn new(email: &str, name: &str) -> Result<SignUp, String> {
        let (email, name) = (email.trim(), name.trim());
        if name.is_empty() {
            return Err("a name is needed to sign up; nothing was sent".into());
        }
        if name.chars().count() > NAME_LIMIT {
            return Err(format!("the name is longer than {NAME_LIMIT} characters; nothing was sent"));
        }
        if email.is_empty() {
            return Err("an email address is needed to sign up; nothing was sent".into());
        }
        if !email_looks_right(email) {
            return Err(format!("\"{email}\" does not look like an email address; nothing was sent"));
        }
        Ok(SignUp {
            email: email.to_string(),
            name: name.to_string(),
            source: "app".into(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            os: system(),
            session: None,
        })
    }
}

/// What the site said to a sign-up it kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joined {
    /// The address was signed up and confirmed before; nothing changed.
    pub already: bool,
    /// A link was mailed to the address, and the sign-up is finished when it is clicked. A site
    /// that does not say counts as one that signed the address up there and then.
    pub confirm: bool,
}

/// How a session stands, as the site says: a sign-up by email waiting for its link, or a Google
/// sign-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Not finished yet, or not begun: the site says this of a session it has not seen.
    Pending,
    /// Finished: the account, and the device token while the site still gives it (for a few
    /// minutes after it is first asked for).
    Done(Account),
    /// It will not finish: the site's sentence for the person.
    Failed(String),
}

/// The site sign-ups go to.
pub trait Joiner: Send + Sync {
    /// Sends `sign_up`; the error is a sentence for the person.
    fn join(&self, sign_up: &SignUp) -> Result<Joined, String>;
    /// The page that begins Google sign-in for `session`, from this copy of Bios.
    fn google_page(&self, session: &str) -> String;
    /// How `session` stands. An error is a question that went unanswered, which is asked again.
    fn session_status(&self, session: &str) -> Result<SessionStatus, String>;
}

/// Opens a page in the person's browser.
pub trait Browser: Send + Sync {
    fn open(&self, url: &str) -> Result<(), String>;
}

static JOINER: OnceLock<Arc<dyn Joiner>> = OnceLock::new();
static BROWSER: OnceLock<Arc<dyn Browser>> = OnceLock::new();

/// The joiner every session of this process uses unless it was given its own. Set once, at
/// start; a second call changes nothing and returns `false`.
pub fn set_joiner(joiner: Arc<dyn Joiner>) -> bool {
    JOINER.set(joiner).is_ok()
}

/// The browser every session of this process opens pages in unless it was given its own. Set
/// once, at start; a second call changes nothing and returns `false`.
pub fn set_browser(browser: Arc<dyn Browser>) -> bool {
    BROWSER.set(browser).is_ok()
}

/// Sends this process's sign-ups to usebios.bio, or to [`SITE_VAR`]'s stand-in when it is set,
/// and opens Google sign-in in the system's browser. Call once, at start.
pub fn set_up() {
    let set = |name: &str| std::env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
    let site = set(SITE_VAR).unwrap_or_else(|| SITE.to_string());
    let usebios = Usebios::at(&site);
    set_joiner(Arc::new(match set(JOIN_VAR) {
        Some(join) => usebios.joining_at(&join),
        None => usebios,
    }));
    if set(BROWSER_VAR).as_deref() == Some("print") {
        set_browser(Arc::new(Print));
    } else {
        set_browser(Arc::new(SystemBrowser));
    }
}

pub(crate) fn installed() -> Option<Arc<dyn Joiner>> {
    JOINER.get().cloned()
}

pub(crate) fn installed_browser() -> Option<Arc<dyn Browser>> {
    BROWSER.get().cloned()
}

/// The system's own browser.
pub struct SystemBrowser;

impl Browser for SystemBrowser {
    fn open(&self, url: &str) -> Result<(), String> {
        webbrowser::open(url).map_err(|e| e.to_string())
    }
}

/// No browser: the page is written to the standard error, for a test to open by other means.
struct Print;

impl Browser for Print {
    fn open(&self, url: &str) -> Result<(), String> {
        eprintln!("bios: open in a browser: {url}");
        Ok(())
    }
}

/// The site's sign-up endpoints, over HTTP.
pub struct Usebios {
    agent: ureq::Agent,
    site: String,
    join: String,
}

impl Usebios {
    /// The site at `site`: [`SITE`], or a stand-in in a test.
    pub fn at(site: &str) -> Usebios {
        let site = site.trim_end_matches('/').to_string();
        Usebios { agent: report::agent(), join: format!("{site}/api/join"), site }
    }

    /// The same site, sending sign-ups by email to `url` instead.
    pub fn joining_at(self, url: &str) -> Usebios {
        Usebios { join: url.to_string(), ..self }
    }
}

impl Joiner for Usebios {
    fn join(&self, sign_up: &SignUp) -> Result<Joined, String> {
        let text = serde_json::to_string(sign_up).map_err(|e| format!("the sign-up could not be written ({e})"))?;
        let mut response = self.agent.post(&self.join).content_type("application/json").send(text.as_str()).map_err(not_sent)?;
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(report::MAX_ANSWER).read_to_vec().map_err(not_sent)?;
        read_joined(status, &body)
    }

    fn google_page(&self, session: &str) -> String {
        google_page(&self.site, session, env!("CARGO_PKG_VERSION"), &system())
    }

    fn session_status(&self, session: &str) -> Result<SessionStatus, String> {
        let url = format!("{}/api/session?s={}", self.site, encode(session));
        let mut response = self.agent.get(&url).call().map_err(not_sent)?;
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(report::MAX_ANSWER).read_to_vec().map_err(not_sent)?;
        read_session(status, &body)
    }
}

/// What the site answered a sign-up by email: `200 {"ok":true,"already":…,"confirm":…}`, or a
/// status with `{"ok":false,"error":…}`.
pub fn read_joined(status: u16, body: &[u8]) -> Result<Joined, String> {
    let answer: Option<Value> = serde_json::from_slice(body).ok();
    let field = |name: &str| answer.as_ref().and_then(|a| a.get(name));
    // The site's own sentence is written for the person, so it is passed on as it is.
    let said = field("error").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    match (status, field("ok").and_then(Value::as_bool)) {
        (200, Some(true)) => Ok(Joined {
            already: field("already").and_then(Value::as_bool).unwrap_or(false),
            confirm: field("confirm").and_then(Value::as_bool).unwrap_or(false),
        }),
        (200, _) => Err(said.unwrap_or_else(|| "usebios.bio answered without saying it kept the address, so it may not have".into())),
        (_, _) => Err(said.unwrap_or_else(|| format!("usebios.bio did not sign you up (it answered {status})"))),
    }
}

/// What the site answered about a session: `{"status":"pending"}`, `{"status":"done","uid":…,
/// "name":…,"email":…,"device_token":…}` (the token only for a while after it is first asked for)
/// or `{"status":"failed","error":…}`. Anything else is an error, which is asked again.
pub fn read_session(status: u16, body: &[u8]) -> Result<SessionStatus, String> {
    if status != 200 {
        return Err(format!("usebios.bio answered {status}"));
    }
    let answer: Value = serde_json::from_slice(body).map_err(|_| "usebios.bio's answer could not be read".to_string())?;
    let text = |name: &str| answer.get(name).and_then(Value::as_str).map(str::trim).unwrap_or("").to_string();
    match answer.get("status").and_then(Value::as_str) {
        Some("pending") => Ok(SessionStatus::Pending),
        Some("done") if !text("email").is_empty() => Ok(SessionStatus::Done(Account {
            uid: text("uid"),
            name: text("name"),
            email: text("email"),
            device_token: Some(text("device_token")).filter(|t| !t.is_empty()),
        })),
        Some("failed") => {
            let said = text("error");
            Ok(SessionStatus::Failed(if said.is_empty() { "The sign-up did not finish. Try again.".into() } else { said }))
        }
        _ => Err("usebios.bio's answer could not be read".into()),
    }
}

/// A sign-up that got no answer.
fn not_sent(e: ureq::Error) -> String {
    format!("the sign-up did not get through to usebios.bio: {}", report::unanswered(e))
}

/// A new session to tell one sign-up apart by: 128 bits from the system's random source, as 32
/// lowercase hex digits.
pub fn new_session() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("Bios could not make a sign-in session ({e})"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The page at `site` that begins Google sign-in for `session`, saying which Bios asks.
pub fn google_page(site: &str, session: &str, version: &str, os: &str) -> String {
    format!("{}/auth/google?s={}&version={}&os={}", site.trim_end_matches('/'), encode(session), encode(version), encode(os))
}

/// `text` as it may stand in a URL's query: every byte but the unreserved ones percent-encoded.
pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// How a wait on a session ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    Done(Account),
    Failed(String),
    /// [`SESSION_WAIT`] went by without it finishing.
    TimedOut,
    Cancelled,
}

/// The clock a wait keeps: real time in Bios, made-up time in a test.
pub trait Pace {
    /// How long since the wait began.
    fn elapsed(&self) -> Duration;
    fn sleep(&self, how_long: Duration);
}

/// Real time, from when it was made.
pub struct RealPace(Instant);

impl RealPace {
    pub fn start() -> RealPace {
        RealPace(Instant::now())
    }
}

impl Pace for RealPace {
    fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }

    fn sleep(&self, how_long: Duration) {
        std::thread::sleep(how_long);
    }
}

/// Asks `ask` at once and then every `every` until the session is done or has failed,
/// [`SESSION_WAIT`] has gone by, or `cancelled` says to stop, which is felt within a tenth of a
/// second. A question that went unanswered (a blip on the network, the site busy) is asked again.
pub fn wait_for_session(
    ask: &dyn Fn() -> Result<SessionStatus, String>,
    every: Duration,
    pace: &dyn Pace,
    cancelled: &dyn Fn() -> bool,
) -> SessionEnd {
    loop {
        if cancelled() {
            return SessionEnd::Cancelled;
        }
        if pace.elapsed() >= SESSION_WAIT {
            return SessionEnd::TimedOut;
        }
        match ask() {
            Ok(SessionStatus::Done(account)) => return SessionEnd::Done(account),
            Ok(SessionStatus::Failed(said)) => return SessionEnd::Failed(said),
            Ok(SessionStatus::Pending) | Err(_) => {}
        }
        let next = pace.elapsed() + every;
        while pace.elapsed() < next {
            if cancelled() {
                return SessionEnd::Cancelled;
            }
            pace.sleep(CANCEL_FELT.min(next.saturating_sub(pace.elapsed())));
        }
    }
}

/// Whether `email` could be an address: one `@`, something before it, and a domain with a dot
/// and no empty parts, with nothing that cannot be in an address typed by hand. A light check
/// that catches a slip of the keys; the site has the last word.
pub fn email_looks_right(email: &str) -> bool {
    let email = email.trim();
    if email.is_empty() || email.chars().count() > EMAIL_LIMIT {
        return false;
    }
    if email.chars().any(|c| c.is_whitespace() || c.is_control() || "<>()[]\\,;:\"".contains(c)) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let dotted = |part: &str| !part.is_empty() && part.split('.').all(|piece| !piece.is_empty());
    let top = domain.rsplit('.').next().unwrap_or("");
    !domain.contains('@') && local.chars().count() <= 64 && dotted(local) && domain.contains('.') && dotted(domain) && top.chars().count() >= 2
}

/// The operating system and its version as a person names it: `macOS 15.5`, `Windows 11`. Where
/// the version cannot be read, the system's name alone.
pub fn system() -> String {
    #[cfg(target_os = "macos")]
    {
        let plist = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").unwrap_or_default();
        mac_version(&plist).map_or_else(|| "macOS".to_string(), |v| format!("macOS {v}"))
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // `ver` is a command of cmd's own. Without a window of its own, so nothing flashes up.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let said = std::process::Command::new("cmd").args(["/C", "ver"]).creation_flags(CREATE_NO_WINDOW).output();
        said.ok().and_then(|out| windows_name(&String::from_utf8_lossy(&out.stdout))).unwrap_or_else(|| "Windows".to_string())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

/// The version in macOS's `SystemVersion.plist`: the string after `ProductVersion`.
pub fn mac_version(plist: &str) -> Option<String> {
    let after = plist.split_once("<key>ProductVersion</key>")?.1;
    let value = after.split_once("<string>")?.1.split_once("</string>")?.0.trim();
    let plausible = !value.is_empty() && value.len() <= 20 && value.chars().all(|c| c.is_ascii_digit() || c == '.');
    plausible.then(|| value.to_string())
}

/// Windows by the name it is sold under, from what `ver` prints (`Microsoft Windows [Version
/// 10.0.22631.4602]`): Windows 11 still says 10.0, and is told apart by its build, 22000 and up.
pub fn windows_name(ver: &str) -> Option<String> {
    let numbers = ver.split_once("Version")?.1.trim_start().split(|c: char| !(c.is_ascii_digit() || c == '.')).next()?;
    let mut parts = numbers.split('.').map(|n| n.parse::<u32>().ok());
    let (major, minor, build) = (parts.next()??, parts.next()??, parts.next().flatten().unwrap_or(0));
    Some(match (major, minor) {
        (10, 0) if build >= 22000 => "Windows 11".to_string(),
        (10, 0) => "Windows 10".to_string(),
        _ => format!("Windows {major}.{minor}"),
    })
}

#[cfg(test)]
mod tests {
    use super::{email_looks_right, mac_version, windows_name};

    #[test]
    fn an_address_typed_by_hand_is_told_from_a_slip_of_the_keys() {
        for good in ["ada@example.org", "  ada.lovelace+bios@lab.example.ac.uk ", "a@b.io", "ø@例え.jp"] {
            assert!(email_looks_right(good), "{good}");
        }
        for bad in [
            "",
            "ada",
            "ada@",
            "@example.org",
            "ada@example",
            "ada@example.o",
            "ada@@example.org",
            "ada@exa@mple.org",
            "ada@example..org",
            "ada@.example.org",
            "ada@example.org.",
            ".ada@example.org",
            "ad..a@example.org",
            "ada lovelace@example.org",
            "Ada <ada@example.org>",
            "ada@example.org, bob@example.org",
        ] {
            assert!(!email_looks_right(bad), "{bad}");
        }
        assert!(!email_looks_right(&format!("{}@example.org", "a".repeat(65))), "a local part past 64");
        assert!(!email_looks_right(&format!("ada@{}.org", "e".repeat(250))), "an address past 254");
    }

    #[test]
    fn the_mac_version_is_read_from_its_plist() {
        let plist = "<dict>\n\t<key>ProductName</key>\n\t<string>macOS</string>\n\t<key>ProductVersion</key>\n\t<string>15.5</string>\n</dict>";
        assert_eq!(mac_version(plist).as_deref(), Some("15.5"));
        assert_eq!(mac_version("<dict></dict>"), None);
        assert_eq!(mac_version("<key>ProductVersion</key><string>not a version</string>"), None);
    }

    #[test]
    fn windows_is_named_as_it_is_sold() {
        assert_eq!(windows_name("\r\nMicrosoft Windows [Version 10.0.22631.4602]\r\n").as_deref(), Some("Windows 11"));
        assert_eq!(windows_name("Microsoft Windows [Version 10.0.19045.5247]").as_deref(), Some("Windows 10"));
        assert_eq!(windows_name("Microsoft Windows [Version 6.1.7601]").as_deref(), Some("Windows 6.1"));
        assert_eq!(windows_name("something else"), None);
    }
}
