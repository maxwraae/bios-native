// Cut from apps/bios/src/tests/connect.rs
    assert!(!app.signups.is_open(), "one sheet at a time: the sign-up waits for this one");

/// A sign-up never answered follows the welcome sheet: Connect on the welcome sheet puts its own
/// sheet in between, and the sign-up comes once that is closed.
#[test]
fn after_connect_from_the_welcome_sheet_done_brings_the_sign_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.connecting.wait();
    app.close_connect();
    assert!(!app.connecting.is_open());
    assert!(app.signups.is_open(), "the sign-up follows, as it would have after the welcome sheet");

    // Cancel, before the connecting has answered, closes it the same way.
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.close_connect();
    assert!(app.signups.is_open());
}


#[test]
fn help_connect_an_agent_never_brings_the_sign_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    assert_eq!(app.prefs.as_ref().unwrap().get().news, crate::prefs::News::Unanswered);
    app.command(menus::CONNECT_AGENT);
    app.connecting.wait();
    app.connecting.run(false);
    app.connecting.wait();
    app.close_connect();
    assert!(!app.connecting.is_open());
    assert!(!app.signups.is_open(), "only the welcome sheet's Connect leads on to it");

    // Nor does it once the welcome sheet's own turn is over: Connect from the welcome sheet,
    // the sign-up skipped, then Help > Connect an Agent later.
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.close_connect();
    app.signed_up(bios_ui::signup::SignedUp::Skip);
    app.command(menus::CONNECT_AGENT);
    app.connecting.wait();
    app.close_connect();
    assert!(!app.signups.is_open());
}

#[test]
fn a_sign_up_already_answered_is_not_asked_again_after_connect() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = first_run(dir.path());
    if let Some(store) = &mut app.prefs {
        store.update(|prefs| prefs.news = crate::prefs::News::Skipped);
    }
    app.welcome_open();
    app.welcomed(Welcomed::Connect);
    app.close_connect();
    assert!(!app.signups.is_open());
}

