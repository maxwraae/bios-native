//! Signing up for news from the people who make Bios, and this computer signed in by it: the
//! `sign_up_for_news`, `sign_up_with_google`, `check_sign_in`, `account_status` and `sign_out`
//! commands.
//!
//! They act on Bios itself, not on a project, so they run in any session
//! ([`crate::Session::for_app`] when no project is open). The name and address are checked here
//! before anything leaves the computer, so a slip of the keys is caught without being sent. The
//! device token the site gives is kept in the account file and never returned by any of them.
//! Google sign-in needs a person at a browser, and signing the computer in or out is the
//! person's to do, so MCP does not offer those ([`super::is_for_agents`]).

use bios_project::account::{AccountFile, Pending};
use serde_json::{Value, json};

use crate::join::{self, GOOGLE_EVERY, RealPace, SessionEnd, SessionStatus, SignUp};
use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session};

/// The commands that are the person's alone.
pub(crate) const PERSONS: [&str; 3] = ["sign_up_with_google", "check_sign_in", "sign_out"];

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "sign_up_for_news",
        description: "Sign the person up for email from the people who make Bios: new versions and the occasional note. Every email has a way to unsubscribe. Call this only when the person asks to be signed up, with the name and email address they give you for it: never an address found anywhere else, and never anyone else's. The name and address go to usebios.bio with Bios's version and the operating system, and nothing else: no projects, plasmids or sequences. usebios.bio then emails the address a link, and the person is signed up, and this computer signed in to their Bios account, only once they click it: tell them to look for that email (and in spam). This does not wait for the click; Bios notices it by itself.",
        params: &[
            Param { name: "email", kind: Kind::String, required: true, description: "The address to write to, as the person gave it." },
            Param { name: "name", kind: Kind::String, required: true, description: "The person's name, as they gave it, at most 100 characters." },
        ],
        effect: Effect::Write,
        run: Run::Call(sign_up_for_news),
    },
    CommandSpec {
        name: "sign_up_with_google",
        description: "Sign the person up for news from the people who make Bios with their Google account, and this computer in to their Bios account: opens Google sign-in on usebios.bio in their browser, and waits up to ten minutes for them to finish it there. Google gives the site their name and address; Bios's version and the operating system go with the page. Says the name and address it was given.",
        params: &[],
        effect: Effect::Write,
        run: Run::Call(sign_up_with_google),
    },
    CommandSpec {
        name: "check_sign_in",
        description: "Asks usebios.bio once about each sign-up by email made on this computer that is still waiting for its emailed link (for up to 30 days), and signs this computer in when one has been clicked. One the site says failed, or one older than 30 days, is let go. Says whether this computer is signed in now, and as whom.",
        params: &[],
        effect: Effect::Write,
        run: Run::Call(check_sign_in),
    },
    CommandSpec {
        name: "account_status",
        description: "Whether this copy of Bios is signed in to a Bios account, and as whom (name and email address), and which sign-ups by email are still waiting for the person to click the link emailed to them. Reads what is kept on this computer; asks nothing of usebios.bio.",
        params: &[],
        effect: Effect::Read,
        run: Run::Call(account_status),
    },
    CommandSpec {
        name: "sign_out",
        description: "Signs this computer out of its Bios account: forgets the account and its device token here. Nothing is asked of usebios.bio, and the sign-up for news stays as it is.",
        params: &[],
        effect: Effect::Write,
        run: Run::Call(sign_out),
    },
];

fn account_file(session: &Session) -> Result<AccountFile, Failure> {
    session.account_file().ok_or_else(|| Failure("this computer has no settings folder for Bios to keep an account in".into()))
}

fn sign_up_for_news(session: &Session, args: &Args) -> Result<Value, Failure> {
    let id = join::new_session().map_err(Failure)?;
    let sign_up = SignUp::new(&args.str("email")?, &args.str("name")?).map_err(Failure)?.with_session(&id);
    let joiner = session.joiner().ok_or_else(|| Failure("this copy of Bios was built without a way to sign up for news".into()))?;
    let joined = joiner.join(&sign_up).map_err(Failure)?;
    let email = &sign_up.email;
    // The link signs this computer in once it is clicked; the session waits for it here, and is
    // asked about while the screen says to check the email and at later launches.
    if joined.confirm
        && let Ok(file) = account_file(session)
    {
        file.wait_for(Pending::new(&id, email, chrono::Utc::now())).map_err(|e| Failure(e.to_string()))?;
    }
    let said = match (joined.confirm, joined.already) {
        (true, false) => format!(
            "A confirmation email was sent to {email}. The person is signed up, and this computer signed in, only once they click the link in it; if it is not there in a minute, it may be in spam. Bios notices the click by itself."
        ),
        (true, true) => format!(
            "{email} is already signed up. A sign-in link was emailed to it: once the person clicks it, this computer is signed in. Bios notices the click by itself."
        ),
        (false, true) => format!("{email} was already signed up. Nothing changed."),
        (false, false) => format!("{email} is signed up for news about Bios. Thank you."),
    };
    // The session went too, and is left out here: whoever holds it could ask the site for this
    // computer's device token.
    let mut sent = serde_json::to_value(&sign_up).map_err(|e| Failure(format!("the sign-up went, but could not be shown here ({e})")))?;
    if let Some(fields) = sent.as_object_mut() {
        fields.remove("session");
    }
    Ok(json!({ "signed_up": !joined.confirm, "confirm": joined.confirm, "already": joined.already, "said": said, "what_was_sent": sent }))
}

fn sign_up_with_google(session: &Session, _args: &Args) -> Result<Value, Failure> {
    let joiner = session.joiner().ok_or_else(|| Failure("this copy of Bios was built without a way to sign up for news".into()))?;
    let browser = session.browser().ok_or_else(|| Failure("this copy of Bios was built without a way to open a browser".into()))?;
    let file = account_file(session)?;
    let id = join::new_session().map_err(Failure)?;
    let page = joiner.google_page(&id);
    browser.open(&page).map_err(|e| Failure(format!("the browser could not be opened ({e}); to sign in with Google, open {page}")))?;
    let control = session.control();
    control.say("Waiting for Google sign-in to finish in the browser");
    match join::wait_for_session(&|| joiner.session_status(&id), GOOGLE_EVERY, &RealPace::start(), &|| control.cancelled()) {
        SessionEnd::Done(account) => {
            let (name, email) = (account.name.clone(), account.email.clone());
            file.sign_in(account).map_err(|e| Failure(format!("Google sign-in finished, but this computer could not keep it ({e})")))?;
            Ok(json!({
                "signed_up": true,
                "signed_in": true,
                "name": name,
                "email": email,
                "said": format!("{email} is signed up for news about Bios with Google, and this computer is signed in. Thank you."),
            }))
        }
        SessionEnd::Failed(said) => Err(Failure(said)),
        SessionEnd::TimedOut => {
            Err(Failure("Google sign-in was not finished within ten minutes, so Bios stopped waiting. Try again when you are ready.".into()))
        }
        SessionEnd::Cancelled => Err(Failure("Google sign-in was cancelled".into())),
    }
}

/// How the account file stands, as any of these commands says it: never the token.
fn status(file: &AccountFile) -> Value {
    let stored = file.read();
    let waiting: Vec<&str> = stored.pending.iter().map(|p| p.email.as_str()).collect();
    match &stored.account {
        Some(account) => json!({
            "signed_in": true,
            "name": account.name,
            "email": account.email,
            "waiting": waiting,
            "said": format!("This computer is signed in to Bios as {} ({}).", account.name, account.email),
        }),
        None if !waiting.is_empty() => json!({
            "signed_in": false,
            "waiting": waiting,
            "said": format!("This computer is not signed in yet: it waits for the link emailed to {} to be clicked.", waiting.join(", ")),
        }),
        None => json!({ "signed_in": false, "waiting": waiting, "said": "This computer is not signed in to a Bios account." }),
    }
}

fn check_sign_in(session: &Session, _args: &Args) -> Result<Value, Failure> {
    let file = account_file(session)?;
    let joiner = session.joiner().ok_or_else(|| Failure("this copy of Bios was built without a way to sign up for news".into()))?;
    let waiting = file.waiting(chrono::Utc::now()).map_err(|e| Failure(e.to_string()))?;
    for pending in waiting {
        // A question that went unanswered is asked again next time; nothing is lost by it.
        match joiner.session_status(&pending.session) {
            Ok(SessionStatus::Done(account)) => {
                file.sign_in(account).map_err(|e| Failure(e.to_string()))?;
                break;
            }
            Ok(SessionStatus::Failed(_)) => file.let_go(&pending.session).map_err(|e| Failure(e.to_string()))?,
            Ok(SessionStatus::Pending) | Err(_) => {}
        }
    }
    Ok(status(&file))
}

fn account_status(session: &Session, _args: &Args) -> Result<Value, Failure> {
    Ok(status(&account_file(session)?))
}

fn sign_out(session: &Session, _args: &Args) -> Result<Value, Failure> {
    let file = account_file(session)?;
    let was = file.read().account;
    file.sign_out().map_err(|e| Failure(e.to_string()))?;
    let said = match was {
        Some(account) => format!("This computer is signed out of {}'s Bios account.", account.email),
        None => "This computer was not signed in.".to_string(),
    };
    Ok(json!({ "signed_in": false, "said": said }))
}
