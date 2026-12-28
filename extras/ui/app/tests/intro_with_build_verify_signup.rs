// Tests cut from apps/bios/src/tests/intro.rs
#[test]
fn a_places_sheet_opens_by_itself_the_first_time_only_and_on_the_key_after() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(None, Duration::ZERO);
    app.prefs = Some(SettingsStore::<Prefs>::open(Location::Memory).0);
    app.answered(Then::NewProject, Answer::Paths(vec![dir.path().join("Lab")]));
    app.command(menus::INTRO);
    assert_eq!(app.intro, None, "Edit has no sheet");
    app.command(menus::PLACE_BUILD);
    assert_eq!(app.intro, Some(Place::Build), "first visit");
    app.command(menus::INTRO);
    assert_eq!(app.intro, None, "the key shuts it");
    app.command(menus::PLACE_EDIT);
    app.command(menus::PLACE_BUILD);
    assert_eq!(app.intro, None, "seen once, it waits to be asked");
    app.command(menus::INTRO);
    assert_eq!(app.intro, Some(Place::Build));
    app.command(menus::PLACE_VERIFY);
    assert_eq!(app.intro, Some(Place::Verify), "Verify has its own first time");
    assert_eq!(app.prefs.as_ref().unwrap().get().intro_seen, ["build", "verify"]);
}

/// A first launch opens the first screen, the sign-up beside a welcome; the welcome sheet waits
/// under Help.
#[test]
fn the_welcome_sheet_waits_under_help_and_a_first_run_opens_the_first_screen_instead() {
    let mut app = first_run();
    app.signup_arrive();
    assert!(app.welcome.is_none(), "the four things to know no longer open by themselves");
    assert!(app.signups.is_open(), "the first screen does");
    app.signed_up(bios_ui::signup::SignedUp::Skip);
    app.command(menus::WELCOME);
    assert!(app.welcome.is_some(), "Help > How Bios Works");
    assert!(app.prefs.as_ref().unwrap().get().intro_seen.is_empty(), "opening alone does not mark it seen");
    app.welcomed(Welcomed::Close);
    assert!(app.welcome.is_none());
    assert_eq!(app.prefs.as_ref().unwrap().get().intro_seen, ["welcome"]);
    assert!(!app.signups.is_open(), "the sign-up was answered, so nothing follows");
}

