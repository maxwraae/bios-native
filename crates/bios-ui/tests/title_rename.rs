//! The plasmid's name in the editor's corner is retyped in place (Max, 2026-12-11): a click opens
//! it with the name in it, ⏎ gives the new name back, Escape leaves it as it was, and a picture's
//! title (not renamable) takes no click.

use bios_core::Construct;
use bios_ui::{plasmid_title, theme};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

const SIZE: egui::Vec2 = vec2(1200.0, 800.0);

fn construct() -> Construct {
    Construct { name: "pUC19".into(), sequence: "ACGT".repeat(100), circular: true, ..Construct::default() }
}

/// One frame of the title over the whole window, and the name it gave back.
fn frame(ctx: &egui::Context, c: &Construct, renamable: bool, events: Vec<Event>) -> Option<String> {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), events, ..RawInput::default() };
    let mut out = None;
    ctx.run_ui(input, |ui| out = plasmid_title::show(ui, Rect::from_min_size(Pos2::ZERO, SIZE), c, renamable)).drop_without_applying_deltas();
    out
}

/// A click on the name, which stands at the corner's top left.
fn click() -> Vec<Vec<Event>> {
    let at = pos2(36.0, 18.0);
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    vec![vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]]
}

fn key(key: Key) -> Vec<Event> {
    vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]
}

#[test]
fn a_click_retypes_the_name_and_return_gives_the_new_one() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let c = construct();
    for events in click() {
        assert_eq!(frame(&ctx, &c, true, events), None);
    }
    assert_eq!(frame(&ctx, &c, true, vec![Event::Text("_v2".into())]), None, "typing gives nothing back yet");
    assert_eq!(frame(&ctx, &c, true, key(Key::Enter)), Some("pUC19_v2".into()));
}

#[test]
fn escape_leaves_the_name_and_a_picture_takes_no_click() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let c = construct();
    for events in click() {
        frame(&ctx, &c, true, events);
    }
    frame(&ctx, &c, true, vec![Event::Text("_v2".into())]);
    assert_eq!(frame(&ctx, &c, true, key(Key::Escape)), None);
    assert_eq!(frame(&ctx, &c, true, key(Key::Enter)), None, "the field is gone");

    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    for events in click() {
        frame(&ctx, &c, false, events);
    }
    assert_eq!(frame(&ctx, &c, false, vec![Event::Text("x".into())]), None);
    assert_eq!(frame(&ctx, &c, false, key(Key::Enter)), None);
}
