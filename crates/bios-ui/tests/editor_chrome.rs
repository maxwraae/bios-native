//! The editor pane's chrome, run without a window: the top right's two buttons and "•••"'s menu
//! answer presses where they are drawn, the navigator moves and zooms the map's window, and the
//! wheel pans the map.

use bios_core::Construct;
use bios_layout::overview::navigate;
use bios_layout::overview::viewport::{Projection, Viewport};
use bios_ui::editor_top::{self, Action, Entry, Picked};
use bios_ui::map::{self, MapCursor, MapView};
use bios_ui::{navigator, theme};
use egui::{Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

const SCREEN: egui::Vec2 = vec2(800.0, 600.0);

fn input(events: Vec<Event>) -> RawInput {
    RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), events, ..RawInput::default() }
}

fn press(at: Pos2) -> Vec<Event> {
    vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]
}

fn release(at: Pos2) -> Vec<Event> {
    vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]
}

/// The buttons stand right-aligned to x 780, centred on y 30.
const RIGHT: f32 = 780.0;
const MID: f32 = 30.0;

/// Runs frames of the top right, one per batch of events, and gives back what each asked for.
fn top(batches: Vec<Vec<Event>>) -> Vec<Option<Action>> {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let mut asked = Vec::new();
    for events in std::iter::once(Vec::new()).chain(batches) {
        let mut action = None;
        let out = ctx.run_ui(input(events), |ui| action = editor_top::show(ui, RIGHT, MID, false).0);
        out.drop_without_applying_deltas();
        asked.push(action);
    }
    asked
}

/// Where the top right draws its buttons, asked of the top right itself rather than worked out
/// again here, so the test cannot drift from the geometry it is checking.
fn placed() -> editor_top::Placed {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let mut placed = None;
    let out = ctx.run_ui(input(Vec::new()), |ui| placed = Some(editor_top::show(ui, RIGHT, MID, false).1));
    out.drop_without_applying_deltas();
    placed.expect("the top right draws its buttons on every frame")
}

#[test]
fn the_top_right_holds_the_way_back_to_the_projects_and_the_dots() {
    let at = placed();
    let dots = at.dots.center();
    let asked = top(vec![press(dots), release(dots)]);
    assert!(asked.contains(&Some(Action::Menu)), "{asked:?}");
    let projects = at.projects.center();
    let asked = top(vec![press(projects), release(projects)]);
    assert!(asked.contains(&Some(Action::Projects)), "{asked:?}");
    // Past the two buttons nothing answers. The Contents pill that once stood here is still gone:
    // the island opens what is on the plasmid, and what is in the corner now is the way out to the
    // projects, which is a door, not Contents coming back.
    let beyond = pos2(at.projects.left() - 20.0, MID);
    for miss in [beyond, pos2(RIGHT + 10.0, MID), pos2(dots.x, MID + at.dots.height()), pos2(300.0, MID)] {
        assert!(top(vec![press(miss), release(miss)]).iter().all(Option::is_none), "a press at {miss:?} asked for something");
    }
}

#[test]
fn the_dots_menu_answers_an_item_and_not_a_greyed_one_and_closes_on_a_press_elsewhere() {
    let t = &theme::TOKENS.contents;
    let s = &theme::TOKENS.space;
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let trigger = Rect::from_center_size(pos2(RIGHT - t.button_h / 2.0, MID), vec2(t.button_h, t.button_h));
    let entries =
        [Entry::Item { label: "Show as a line", keys: None, enabled: true }, Entry::Item { label: "Undo", keys: Some("⌘Z"), enabled: false }];
    let run = |events: Vec<Event>| {
        let mut picked = None;
        let out = ctx.run_ui(input(events), |ui| picked = editor_top::menu(ui, trigger, &entries));
        out.drop_without_applying_deltas();
        picked
    };
    run(Vec::new());
    run(Vec::new());
    let top = trigger.bottom() + s.md + s.sm;
    let first = pos2(trigger.right() - 60.0, top + t.menu_item_h / 2.0);
    assert_eq!([run(press(first)), run(release(first))].into_iter().flatten().next(), Some(Picked::Entry(0)));
    let second = pos2(first.x, first.y + t.menu_item_h);
    assert!([run(press(second)), run(release(second))].iter().all(Option::is_none));
    assert_eq!(run(press(pos2(100.0, 500.0))), Some(Picked::Close));
}

/// The seam over the bottom 68px; its track runs from x 44 to 756 (712 wide), 13px below its top.
fn seam(vp: &mut Viewport, batches: Vec<Vec<Event>>) {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let rect = Rect::from_min_max(pos2(0.0, 532.0), pos2(800.0, 600.0));
    for events in std::iter::once(Vec::new()).chain(batches) {
        let out = ctx.run_ui(input(events), |ui| navigator::show(ui, rect, 6000, navigator::Rail::default(), vp, false));
        out.drop_without_applying_deltas();
    }
}

#[test]
fn a_press_on_the_rail_sends_the_window_there() {
    let mut vp = Viewport { center: 0.2, width: 0.4, projection: Projection::Line };
    // Three quarters of the way along the rail, below the window box.
    let at = pos2(44.0 + 712.0 * 0.75, 532.0 + 13.0 + 30.0);
    seam(&mut vp, vec![press(at), release(at)]);
    assert!((vp.center - 0.75).abs() < 1e-6, "{vp:?}");
}

#[test]
fn dragging_the_right_grip_zooms_out_from_the_left_end() {
    let mut vp = Viewport { center: 0.2, width: 0.4, projection: Projection::Line };
    let grip = pos2(44.0 + 712.0 * 0.4, 532.0 + 13.0 + 8.0);
    let to = grip + vec2(71.2, 0.0);
    seam(&mut vp, vec![press(grip), vec![Event::PointerMoved(to)], release(to)]);
    assert!((vp.width - 0.5).abs() < 1e-6, "{vp:?}");
    assert!((vp.center - 0.25).abs() < 1e-6, "{vp:?}");
}

#[test]
fn the_wheel_slides_a_line_map() {
    let c = Construct { name: "t".into(), circular: false, sequence: "ACGT".repeat(1500), ..Construct::default() };
    let mut view = MapView { vp: navigate::style_jump(navigate::OPENING, false), ring: false };
    assert!((view.vp.center - 0.2).abs() < 1e-12);
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 400.0));
    let over = pos2(400.0, 200.0);
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -80.0),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    };
    for events in [vec![Event::PointerMoved(over)], vec![wheel], Vec::new(), Vec::new(), Vec::new()] {
        let out = ctx.run_ui(input(events), |ui| {
            map::show_view(ui, rect, &c, &MapCursor::default(), &mut view, &[], Default::default());
        });
        out.drop_without_applying_deltas();
    }
    assert!(view.vp.center > 0.2, "{:?}", view.vp);
    assert_eq!(view.vp.width, 0.4);
}

#[test]
fn the_limit_narrows_what_is_drawn_and_a_name_puts_one_on_or_takes_one_off() {
    use bios_core::enzyme_list::EnzymeFilter;
    use bios_ui::cut_view::{CutsiteView, cut_sites, cut_sites_with};
    // EcoRI once, BamHI twice, in a stretch of filler that neither cuts.
    let filler = "ACACACACACACACACACAC";
    let sequence = format!("{filler}GAATTC{filler}GGATCC{filler}GGATCC{filler}");
    let c = Construct { name: "t".into(), circular: false, sequence, ..Construct::default() };
    let view = |limit| CutsiteView { limit, set: EnzymeFilter::Common };
    let once = cut_sites(&c, view(Some(1)));
    assert!(once.iter().all(|s| s.enzyme != "BamHI") && once.iter().any(|s| s.enzyme == "EcoRI"));
    let twice = cut_sites(&c, view(Some(2)));
    assert_eq!(twice.iter().filter(|s| s.enzyme == "BamHI").count(), 2);
    assert!(cut_sites(&c, view(Some(0))).is_empty());
    let named = cut_sites_with(&c, view(Some(1)), &["BamHI".into()], &["EcoRI".into()]);
    assert_eq!(named.iter().map(|s| s.enzyme).collect::<Vec<_>>(), ["BamHI", "BamHI"]);
}

#[test]
fn the_layers_popover_switches_enzyme_names_and_closes_on_a_press_elsewhere() {
    use bios_ui::view_tab::{self, Layers, Outcome};
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    // The popover is 590 tall and opens 6 above its button, so with the button at y 700 its top is
    // at 104; the rows start under the 25px title at 135, each 32 tall. "Primers" is the second of
    // them (y 167..199) and "Enzyme names" the third (199..231).
    let trigger = Rect::from_min_size(pos2(500.0, 700.0), vec2(30.0, 30.0));
    let screen = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 900.0))), ..RawInput::default() };
    let run = |events: Vec<Event>| {
        let mut outcome = None;
        let out = ctx.run_ui(RawInput { events, ..screen.clone() }, |ui| outcome = view_tab::show(ui, trigger, Layers::default()));
        out.drop_without_applying_deltas();
        outcome
    };
    run(Vec::new()); // an Area is laid out unseen on its first frame
    run(Vec::new()); // an Area is laid out unseen on its first frame
    let row = pos2(300.0, 215.0);
    let outcomes = [run(press(row)), run(release(row))];
    assert!(outcomes.contains(&Some(Outcome::Changed(Layers { cut_names: false, ..Layers::default() }))), "{outcomes:?}");
    // Primers is native's own row, on at rest, and switches like any other.
    let row = pos2(300.0, 183.0);
    let outcomes = [run(press(row)), run(release(row))];
    assert!(outcomes.contains(&Some(Outcome::Changed(Layers { primers: false, ..Layers::default() }))), "{outcomes:?}");
    assert_eq!(run(press(pos2(100.0, 850.0))), Some(Outcome::Close));
}

#[test]
fn the_layers_popover_picks_the_base_colour() {
    use bios_ui::view_tab::{self, BaseStyle, Layers, Outcome};
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    // As above, the popover's top is at 104. The base colour pills follow the title and ten
    // 32px rows: Calm and Muted side by side at y 482..511, Muted from x 403 to 516.
    let trigger = Rect::from_min_size(pos2(500.0, 700.0), vec2(30.0, 30.0));
    let screen = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 900.0))), ..RawInput::default() };
    let run = |events: Vec<Event>| {
        let mut outcome = None;
        let out = ctx.run_ui(RawInput { events, ..screen.clone() }, |ui| outcome = view_tab::show(ui, trigger, Layers::default()));
        out.drop_without_applying_deltas();
        outcome
    };
    run(Vec::new());
    run(Vec::new());
    let muted = pos2(450.0, 495.0);
    let outcomes = [run(press(muted)), run(release(muted))];
    assert!(outcomes.contains(&Some(Outcome::Changed(Layers { base_style: BaseStyle::Muted, ..Layers::default() }))), "{outcomes:?}");
}
