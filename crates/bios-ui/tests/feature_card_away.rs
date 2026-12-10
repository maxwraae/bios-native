//! A feature's card goes away when the person presses somewhere else, as a popover does, and
//! writes what was typed in it on the way out. The press that opened it does not close it.

use bios_core::{Construct, Feature, Segment, Strand};
use bios_ui::feature_card::{self, FeatureCard, Outcome};
use egui::{Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

const SIZE: egui::Vec2 = vec2(1200.0, 800.0);
/// Where it was opened: the press on the feature.
const OPENED_AT: Pos2 = pos2(400.0, 300.0);

fn construct() -> Construct {
    let gene = Feature {
        name: "gene".into(),
        kind: "CDS".into(),
        start: 10,
        end: 99,
        strand: Strand::Forward,
        segments: vec![Segment::new(10, 99)],
        notes: Vec::new(),
        start_fuzzy: None,
        end_fuzzy: None,
        location_operator: None,
        location_unsupported: None,
    };
    Construct { name: "t".into(), sequence: "ACGT".repeat(100), features: vec![gene], ..Construct::default() }
}

fn frame(ctx: &egui::Context, card: &mut FeatureCard, events: Vec<Event>) -> Outcome {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), events, ..RawInput::default() };
    let mut outcome = Outcome::default();
    ctx.run_ui(input, |ui| outcome = feature_card::show(ui.ctx(), card, OPENED_AT)).drop_without_applying_deltas();
    outcome
}

fn press(pos: Pos2) -> Vec<Event> {
    vec![Event::PointerMoved(pos), Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]
}

fn release(pos: Pos2) -> Vec<Event> {
    vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]
}

#[test]
fn a_press_off_the_card_closes_it_and_one_on_it_does_not() {
    let (ctx, c) = (egui::Context::default(), construct());
    let mut card = FeatureCard::of(&c, 0).expect("a card for the gene");
    // Opened by a press on the feature: that press is still down on the first frame.
    assert!(!frame(&ctx, &mut card, press(OPENED_AT)).close, "the press that opened it");
    assert!(!frame(&ctx, &mut card, release(OPENED_AT)).close);
    let shown = ctx.memory(|m| m.area_rect(Id::unique("feature-card"))).expect("the card is on screen");

    let inside = shown.left_bottom() + vec2(20.0, -12.0);
    assert!(!frame(&ctx, &mut card, press(inside)).close, "a press on the card is the card's");
    assert!(!frame(&ctx, &mut card, release(inside)).close);

    let away = frame(&ctx, &mut card, press(pos2(SIZE.x - 20.0, SIZE.y - 20.0)));
    assert!(away.close, "a press anywhere else closes it");
    assert!(!away.commit, "nothing was typed, so nothing is written");
}

#[test]
fn what_was_typed_is_written_when_a_press_elsewhere_closes_it() {
    let (ctx, c) = (egui::Context::default(), construct());
    let mut card = FeatureCard::of(&c, 0).expect("a card for the gene");
    frame(&ctx, &mut card, Vec::new());
    card.edit.name = "renamed".into();
    let away = frame(&ctx, &mut card, press(pos2(20.0, SIZE.y - 20.0)));
    assert!(away.close && away.commit, "{away:?}");
}
