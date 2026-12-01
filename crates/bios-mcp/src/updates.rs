//! Telling an agent that a newer Bios is out without being asked.
//!
//! A person who opens Bios is offered a new version; an agent connected to it was not, and asked
//! to "update Bios" it went looking for something else to update. So a connection asks, off the
//! thread that answers the agent, with the engine's own `check_for_update`, and the answer is put
//! where an agent reads at the start of every conversation: the instructions it gets on
//! connecting, and the answers of `what_is_open` and `list_projects`, the calls it starts with.
//!
//! A client may keep one connection for days and a release can come out in between, so an answer
//! counts for an hour and is then asked again, still in the background. Nothing here installs
//! anything: that stays `update_bios`, once the person agrees.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use bios_engine::Session;
use bios_project::Who;
use serde_json::{Value, json};

/// How long one answer counts before it is asked again.
const FRESH: Duration = Duration::from_secs(60 * 60);

/// What has been learned so far.
#[derive(Default)]
struct State {
    /// When the last question was put, answered or not.
    asked: Option<Instant>,
    /// A question is out and has not come back.
    asking: bool,
    /// What to tell the agent, while a newer version is out.
    notice: Option<String>,
    /// This connection installed the newer version: it says nothing more about it.
    installed: bool,
}

/// One connection's knowledge of whether a newer Bios is out.
pub(crate) struct Updates {
    state: Arc<(Mutex<State>, Condvar)>,
    who: Who,
}

impl Updates {
    pub(crate) fn new(who: Who) -> Updates {
        Updates { state: Arc::new((Mutex::new(State::default()), Condvar::new())), who }
    }

    /// Asks again in the background when there is no answer yet, or the last one is older than
    /// an hour, and no question is already out.
    pub(crate) fn refresh(&self) {
        let (lock, _) = &*self.state;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        if state.asking || state.installed || state.asked.is_some_and(|at| at.elapsed() < FRESH) {
            return;
        }
        state.asking = true;
        state.asked = Some(Instant::now());
        drop(state);
        let shared = Arc::clone(&self.state);
        let who = self.who.clone();
        let started = std::thread::Builder::new().name("bios-update-check".into()).spawn(move || {
            let notice = ask(who);
            let (lock, answered) = &*shared;
            let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
            state.asking = false;
            if !state.installed {
                state.notice = notice;
            }
            answered.notify_all();
        });
        if started.is_err() {
            lock.lock().unwrap_or_else(PoisonError::into_inner).asking = false;
        }
    }

    /// What to tell the agent, waiting up to `up_to` for a question that is out to come back.
    pub(crate) fn notice(&self, up_to: Duration) -> Option<String> {
        let (lock, answered) = &*self.state;
        let state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let (state, _) = answered.wait_timeout_while(state, up_to, |s| s.asking).unwrap_or_else(PoisonError::into_inner);
        state.notice.clone()
    }

    /// `update_bios` put the newer version in place: this connection's copy is still the old one,
    /// so asking again would only say the same thing.
    pub(crate) fn installed(&self) {
        let (lock, _) = &*self.state;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        state.installed = true;
        state.notice = None;
    }
}

/// Asks the engine, as `who`, and words the answer for an agent when a newer version is out.
fn ask(who: Who) -> Option<String> {
    let answer = Session::for_app(who).ok()?.execute("check_for_update", &json!({})).ok()?;
    notice(&answer)
}

/// The sentence an agent is given about `check_for_update`'s answer, when it has something to say.
fn notice(answer: &Value) -> Option<String> {
    if answer["update_available"] != json!(true) {
        return None;
    }
    let said = answer["said"].as_str()?;
    Some(format!(
        "{said} Tell the person near the start of this conversation, in a line, and offer to install it with update_bios; install it only once they agree."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_is_worth_saying() {
        let newer = json!({"update_available": true, "said": "Bios 0.1.9 is out; this is 0.1.8."});
        let said = notice(&newer).unwrap_or_default();
        assert!(said.starts_with("Bios 0.1.9 is out; this is 0.1.8."), "{said}");
        assert!(said.contains("update_bios") && said.contains("once they agree"), "{said}");
        assert_eq!(notice(&json!({"update_available": false, "said": "Bios 0.1.8 is the newest version."})), None);
        assert_eq!(notice(&json!({})), None);
    }
}
