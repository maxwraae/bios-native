//! The editor's top right: Contents and "•••" (`bios_ui::editor_top`), "•••"'s menu, and what the
//! map shows, which the menu opens. Here is what each choice does.

use bios_layout::pane::MapStyle;
use bios_ui::editor_top::{self, Action, Entry, Picked, Popover};
use bios_ui::sidebar::Place;
use bios_ui::view_tab;
use egui::Rect;

use crate::{App, menus};

/// What the menu's entries do, in the order it lists them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Shape(MapStyle),
    MapShows,
    Undo,
    Redo,
    Export,
    Help,
}

impl App {
    /// The two buttons, right-aligned in `band` and centred on it: the tab strip's band over an
    /// editor, or a band along the top of the editor where there are no tabs.
    pub(crate) fn editor_top(&mut self, ui: &mut egui::Ui, band: Rect) {
        let Some(c) = self.opened.as_ref().map(|o| &o.construct).or(self.loose.as_ref()) else {
            return;
        };
        let key = self.opened.as_ref().map_or_else(|| "loose".to_string(), |o| o.id.as_str().to_string());
        let style = self.ed.pane.view(&key, c).map_style;
        let splice_hits = c.features.iter().filter(|f| bios_layout::overview::display::is_splice_scan(&f.name)).count();
        let t = &bios_ui::theme::TOKENS.contents;
        let open = self.ed.pane.side.is_some();
        let menu_open = self.ed.pane.panel == Some(Popover::Menu);
        let (action, placed) = editor_top::show(ui, band.right() - t.inset, band.center().y, open, menu_open);
        match action {
            Some(Action::Contents) => self.ed.pane.toggle_contents(),
            Some(Action::Menu) => self.ed.pane.panel = if menu_open { None } else { Some(Popover::Menu) },
            None => {}
        }
        match self.ed.pane.panel {
            Some(Popover::Menu) => self.dots_menu(ui, placed.dots, &key, style),
            Some(Popover::Layers) => match view_tab::show_under(ui, placed.dots, self.ed.pane.layers, splice_hits) {
                Some(view_tab::Outcome::Changed(layers)) => self.set_layers(layers),
                Some(view_tab::Outcome::Close) => self.ed.pane.panel = None,
                None => {}
            },
            None => {}
        }
    }

    /// "•••"'s menu, hanging under its button.
    fn dots_menu(&mut self, ui: &mut egui::Ui, dots: Rect, key: &str, style: MapStyle) {
        let (shape, shape_label) = match style {
            MapStyle::Linear => (MapStyle::Circular, "Show as a circle"),
            _ => (MapStyle::Linear, "Show as a line"),
        };
        let state = self.menu_state();
        let keys = self.shortcuts();
        let platform = craft_keymap::egui::platform(ui.ctx());
        let said = |command: &str| keys.chord(command).map(|chord| chord.display(platform));
        let (undo, redo, export) = (said(menus::UNDO), said(menus::REDO), said(menus::EXPORT));
        // Help is how the place works where it has a sheet, and how Bios works in Edit, which has none.
        let help = if self.place == Place::Edit { menus::WELCOME } else { menus::INTRO };
        let help_keys = said(help);
        let mut entries = vec![
            (Some(Choice::Shape(shape)), Entry::Item { label: shape_label, keys: None, enabled: true }),
            (Some(Choice::MapShows), Entry::Item { label: "What the map shows…", keys: None, enabled: true }),
            (None, Entry::Separator),
            (Some(Choice::Undo), Entry::Item { label: "Undo", keys: undo.as_deref(), enabled: state.undo }),
            (Some(Choice::Redo), Entry::Item { label: "Redo", keys: redo.as_deref(), enabled: state.redo }),
            (None, Entry::Separator),
        ];
        if self.opened.is_some() {
            entries.push((Some(Choice::Export), Entry::Item { label: "Export…", keys: export.as_deref(), enabled: state.plasmid }));
        }
        entries.push((Some(Choice::Help), Entry::Item { label: "Help", keys: help_keys.as_deref(), enabled: true }));
        let lines: Vec<Entry> = entries.iter().map(|(_, e)| *e).collect();
        let picked = editor_top::menu(ui, dots, &lines);
        let choice = match picked {
            Some(Picked::Entry(n)) => entries.get(n).and_then(|(c, _)| *c),
            Some(Picked::Close) => {
                self.ed.pane.panel = None;
                return;
            }
            None => return,
        };
        self.ed.pane.panel = None;
        match choice {
            Some(Choice::Shape(style)) => self.ed.pane.set_style(key, style),
            Some(Choice::MapShows) => self.ed.pane.panel = Some(Popover::Layers),
            Some(Choice::Undo) => self.command(menus::UNDO),
            Some(Choice::Redo) => self.command(menus::REDO),
            Some(Choice::Export) => self.command(menus::EXPORT),
            Some(Choice::Help) => self.command(help),
            None => {}
        }
    }
}
