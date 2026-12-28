//! Bios signed in on this computer: who signed up for news from it, and the device token
//! usebios.bio gave it then, so that later features of an account need nothing more from the
//! person. No password, ever: signing up by email (once the emailed link is clicked) or with
//! Google signs the computer in.
//!
//! One small JSON file beside `recents.json` in Bios's settings folder, readable by its owner
//! alone (0600 on a Mac and Linux; on Windows the folder is the person's own):
//!
//! ```json
//! { "account": { "uid": "u_…", "name": "Ada Lovelace", "email": "ada@example.org", "device_token": "…" },
//!   "pending": [ { "session": "…32 hex…", "email": "ada@example.org", "since": "2026-12-07T10:00:00Z" } ] }
//! ```
//!
//! A sign-up by email waits for its link to be clicked: its session is kept here as pending, and
//! asked about again at later launches for [`PENDING_DAYS`] days. The device token is never shown
//! and never sent anywhere yet: nothing uses it so far.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use craft_atomic::{NewFilePermissions, WriteOptions};
use serde::{Deserialize, Serialize};

use crate::project::{Error, io};
use crate::recents;

/// The file's name inside Bios's settings folder, beside [`recents::FILE`].
pub const FILE: &str = "account.json";
/// How long a sign-up waits for its emailed link before it is let go.
pub const PENDING_DAYS: i64 = 30;

/// Who this computer is signed in as. Its `Debug` leaves the token out, so it cannot end up in a
/// log by accident.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Account {
    pub uid: String,
    pub name: String,
    pub email: String,
    /// What the site gave this computer to act for the account: a secret, kept here only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let token = self.device_token.as_ref().map(|_| "(kept)");
        f.debug_struct("Account").field("uid", &self.uid).field("name", &self.name).field("email", &self.email).field("device_token", &token).finish()
    }
}

/// A sign-up by email still waiting for its link to be clicked.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    /// What the site knows the sign-up by: 32 lowercase hex digits.
    pub session: String,
    pub email: String,
    /// When it was sent, RFC 3339.
    pub since: String,
}

impl Pending {
    pub fn new(session: &str, email: &str, now: DateTime<Utc>) -> Pending {
        Pending { session: session.to_string(), email: email.to_string(), since: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true) }
    }

    /// Still worth asking about at `now`: sent less than [`PENDING_DAYS`] days before. One whose
    /// time cannot be read is not.
    pub fn live(&self, now: DateTime<Utc>) -> bool {
        DateTime::parse_from_rfc3339(&self.since).is_ok_and(|since| now.signed_duration_since(since) < Duration::days(PENDING_DAYS))
    }
}

/// What the file holds.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Stored {
    pub account: Option<Account>,
    pub pending: Vec<Pending>,
}

/// The account file, wherever it is: Bios's settings folder ([`AccountFile::standard`]), or a
/// test's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountFile {
    path: PathBuf,
}

impl AccountFile {
    /// The file in Bios's settings folder (`BIOS_CONFIG_DIR` moves it, as it moves the rest).
    pub fn standard() -> Option<AccountFile> {
        recents::settings_dir().map(|dir| AccountFile { path: dir.join(FILE) })
    }

    pub fn at(path: impl Into<PathBuf>) -> AccountFile {
        AccountFile { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What the file says. Missing or damaged reads as nothing: not signed in, nothing waiting.
    pub fn read(&self) -> Stored {
        fs::read_to_string(&self.path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Writes `stored`, for its owner's eyes only.
    pub fn write(&self, stored: &Stored) -> Result<(), Error> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
        }
        let text = serde_json::to_string_pretty(stored).map_err(|e| Error::Io(e.to_string()))?;
        WriteOptions::default()
            .with_new_file_permissions(NewFilePermissions::Private)
            .atomic_write(&self.path, text.as_bytes())
            .map_err(|e| io(&self.path, e))?;
        // A file that was there before keeps its own mode through the write; it is made private
        // all the same, since it holds the token.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600)).map_err(|e| io(&self.path, e))?;
        }
        Ok(())
    }

    fn change(&self, f: impl FnOnce(&mut Stored)) -> Result<Stored, Error> {
        let mut stored = self.read();
        f(&mut stored);
        self.write(&stored)?;
        Ok(stored)
    }

    /// This computer is signed in as `account`. What was waiting is answered.
    pub fn sign_in(&self, account: Account) -> Result<(), Error> {
        self.change(|s| {
            s.account = Some(account);
            s.pending.clear();
        })
        .map(|_| ())
    }

    /// Forgets the account on this computer. Nothing is asked of the site.
    pub fn sign_out(&self) -> Result<(), Error> {
        self.change(|s| s.account = None).map(|_| ())
    }

    /// A sign-up by email waits for its link.
    pub fn wait_for(&self, pending: Pending) -> Result<(), Error> {
        self.change(|s| {
            s.pending.retain(|p| p.session != pending.session);
            s.pending.push(pending);
        })
        .map(|_| ())
    }

    /// Lets one sign-up go: it failed, or it is answered.
    pub fn let_go(&self, session: &str) -> Result<(), Error> {
        self.change(|s| s.pending.retain(|p| p.session != session)).map(|_| ())
    }

    /// The sign-ups still worth asking about at `now`; the ones too old to are let go.
    pub fn waiting(&self, now: DateTime<Utc>) -> Result<Vec<Pending>, Error> {
        let stored = self.read();
        if stored.pending.iter().all(|p| p.live(now)) {
            return Ok(stored.pending);
        }
        self.change(|s| s.pending.retain(|p| p.live(now))).map(|s| s.pending)
    }
}

#[cfg(test)]
mod tests {
    use super::{Account, AccountFile, Pending};
    use chrono::{Duration, TimeZone, Utc};

    fn ada() -> Account {
        Account { uid: "u_1".into(), name: "Ada Lovelace".into(), email: "ada@example.org".into(), device_token: Some("tok-secret".into()) }
    }

    #[test]
    fn signing_in_keeps_the_account_for_its_owner_alone_and_signing_out_forgets_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = AccountFile::at(dir.path().join("bios").join("account.json"));
        assert_eq!(file.read().account, None, "nothing yet");
        file.wait_for(Pending::new("00ff", "ada@example.org", Utc::now())).unwrap();
        file.sign_in(ada()).unwrap();
        let stored = file.read();
        assert_eq!(stored.account, Some(ada()));
        assert!(stored.pending.is_empty(), "what was waiting is answered");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(file.path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{mode:o}");
            // Made wide open by someone else, it is private again after the next write.
            std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(0o644)).unwrap();
            file.sign_in(ada()).unwrap();
            assert_eq!(std::fs::metadata(file.path()).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(!format!("{:?}", stored.account).contains("tok-secret"), "the token stays out of logs");
        file.sign_out().unwrap();
        assert_eq!(file.read().account, None);
    }

    #[test]
    fn a_sign_up_waits_thirty_days_for_its_link_and_then_is_let_go() {
        let dir = tempfile::tempdir().unwrap();
        let file = AccountFile::at(dir.path().join("account.json"));
        let then = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap();
        file.wait_for(Pending::new("aa", "ada@example.org", then)).unwrap();
        file.wait_for(Pending::new("bb", "bob@example.org", then + Duration::days(20))).unwrap();
        file.wait_for(Pending::new("aa", "ada@example.org", then)).unwrap();
        assert_eq!(file.read().pending.len(), 2, "the same session is kept once");
        let soon = then + Duration::days(29);
        assert_eq!(file.waiting(soon).unwrap().len(), 2);
        let later = then + Duration::days(31);
        let left: Vec<String> = file.waiting(later).unwrap().into_iter().map(|p| p.session).collect();
        assert_eq!(left, ["bb"]);
        assert_eq!(file.read().pending.len(), 1, "the old one is let go for good");
        file.let_go("bb").unwrap();
        assert!(file.read().pending.is_empty());
    }

    #[test]
    fn a_damaged_file_reads_as_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(AccountFile::at(&path).read(), super::Stored::default());
    }
}
