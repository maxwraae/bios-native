//! Telling the people who make Bios that something in it does not work, or what someone would like.
//!
//! The command (`report_problem`) lives in the registry like every other, so the window, the
//! command line and MCP send a report the same way. Where it goes is not the engine's to decide:
//! the program running the engine sets up [`Usebios`] once at start ([`set_up`]), and a test hands
//! a session its own [`Reporter`] ([`crate::Session::with_reporter`]), so no test ever reaches the
//! site.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Where reports go: usebios.bio keeps each one, and the people who make Bios read them there.
pub const SITE: &str = "https://usebios.bio/api/report";

/// The site answers in a line or two. More is not read.
pub(crate) const MAX_ANSWER: u64 = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

/// One report, exactly as it is sent. Nothing else about the person or their work leaves the
/// computer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// One line: what went wrong, or what the person would like.
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    /// The Bios command that went wrong. The site calls it `tool`, as the web app's agents did.
    #[serde(rename = "tool", skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Who sent it and from where: `Claude Code via mcp`, `a person via window`.
    pub agent: String,
    pub version: String,
    pub os: String,
}

/// Sends reports.
pub trait Reporter: Send + Sync {
    /// Sends `report` and returns the number the site gave it.
    fn send(&self, report: &Report) -> Result<u64, String>;
}

static REPORTER: OnceLock<Arc<dyn Reporter>> = OnceLock::new();

/// The reporter every session of this process uses unless it was given its own. Set once, at
/// start; a second call changes nothing and returns `false`.
pub fn set_reporter(reporter: Arc<dyn Reporter>) -> bool {
    REPORTER.set(reporter).is_ok()
}

/// Sends this process's reports to usebios.bio. Call once, at start.
pub fn set_up() {
    set_reporter(Arc::new(Usebios::new(SITE)));
}

pub(crate) fn installed() -> Option<Arc<dyn Reporter>> {
    REPORTER.get().cloned()
}

/// The site's report endpoint, over HTTP.
pub struct Usebios {
    agent: ureq::Agent,
    url: String,
}

impl Usebios {
    /// Reports posted to `url`: [`SITE`], or a stand-in in a test.
    pub fn new(url: &str) -> Usebios {
        Usebios { agent: agent(), url: url.to_string() }
    }
}

/// How Bios talks to usebios.bio: the operating system's TLS and its own root certificates, as
/// sharing uses, a status read as an answer, and no redirects. The sign-up for news uses it too.
pub(crate) fn agent() -> ureq::Agent {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        // A status is an answer to be read, not an error to be thrown.
        .http_status_as_error(false)
        .max_redirects(0)
        .tls_config(tls)
        .build()
        .into()
}

impl Reporter for Usebios {
    fn send(&self, report: &Report) -> Result<u64, String> {
        let text = serde_json::to_string(report).map_err(|e| format!("the report could not be written ({e})"))?;
        let mut response = self.agent.post(&self.url).content_type("application/json").send(text.as_str()).map_err(not_sent)?;
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(MAX_ANSWER).read_to_vec().map_err(not_sent)?;
        let answer: Option<Value> = serde_json::from_slice(&body).ok();
        let said = answer.as_ref().and_then(|a| a.get("error")).and_then(Value::as_str).map(str::to_string);
        match (status, answer.as_ref().and_then(|a| a.get("id")).and_then(Value::as_u64)) {
            (200, Some(id)) => Ok(id),
            (200, None) => Err("usebios.bio answered without a report number, so it may not have kept it".into()),
            (_, _) => Err(match said {
                Some(said) => format!("usebios.bio did not keep the report: {said}"),
                None => format!("usebios.bio did not keep the report (it answered {status})"),
            }),
        }
    }
}

/// A report that got no answer.
fn not_sent(e: ureq::Error) -> String {
    format!("the report did not get through to usebios.bio: {}", unanswered(e))
}

/// Why usebios.bio gave no answer, in words a person can act on.
pub(crate) fn unanswered(e: ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => "it took too long to answer".to_string(),
        ureq::Error::HostNotFound => "it could not be found; is this computer online?".to_string(),
        ureq::Error::ConnectionFailed | ureq::Error::Io(_) => "the connection failed; is this computer online?".to_string(),
        other => other.to_string(),
    }
}
