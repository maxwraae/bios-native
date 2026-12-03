//! ⌘P's palette in the window: the project's plasmids to choose from, and opening the one chosen
//! in Edit (FilePalette.tsx, `pick`).

use bios_ui::quick_open::{Entry, Outcome, Purpose};
use bios_ui::sidebar::Place;
use egui::Rect;

use crate::App;

impl App {
    /// The plasmids as the palette lists them: each one's name and folder, and whether one of a
    /// build's orders made it.
    pub(crate) fn palette_entries(&self) -> Vec<Entry> {
        let within = |dir: &str, folder: &str| dir == folder || dir.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
        // An order says what it is on its own record; an order folder written without one still
        // sits in its build's `orders`.
        let orders: Vec<String> = self
            .folder_kinds
            .iter()
            .filter_map(|(folder, kind)| match kind.as_str() {
                "order" => Some(folder.clone()),
                "job" | "build" => Some(format!("{folder}/orders")),
                _ => None,
            })
            .collect();
        self.listing
            .iter()
            .map(|l| {
                let dir = l.path.parent().map(crate::label).unwrap_or_default();
                let from_order = orders.iter().any(|o| within(&dir, o));
                Entry { name: l.name.clone(), dir, from_order, found: false }
            })
            .collect()
    }

    /// Draws the palette while it is open, and opens what was picked.
    pub(crate) fn quick_open_palette(&mut self, ui: &mut egui::Ui, area: Rect) {
        if self.quick_open.is_none() {
            return;
        }
        let mut entries = self.palette_entries();
        // Search also lists what the project-wide search finds inside the plasmids, after them.
        if let Some(query) = self.quick_open.as_ref().filter(|p| p.purpose == Purpose::Search).map(|p| p.query.clone()) {
            if query != self.palette_searched {
                self.palette_found = self.found_for(&query).unwrap_or_default().into_iter().filter(|f| f.span.is_some()).collect();
                self.palette_searched = query;
            }
            entries.extend(self.palette_found.iter().map(|f| Entry { name: f.title.clone(), dir: f.detail.clone(), from_order: false, found: true }));
        }
        let project_open = self.session.is_some();
        let Some(palette) = self.quick_open.as_mut() else {
            return;
        };
        let purpose = palette.purpose;
        match palette.show(ui, area, &entries, project_open) {
            Some(Outcome::Pick(i)) => {
                self.quick_open = None;
                self.palette_pick(purpose, i);
            }
            Some(Outcome::Close) => self.quick_open = None,
            None => {}
        }
    }

    /// Does with the `i`th plasmid of the listing whatever the palette was opened to ask for.
    pub(crate) fn palette_pick(&mut self, purpose: Purpose, i: usize) {
        if purpose == Purpose::Search && i >= self.listing.len() {
            if let Some(hit) = self.palette_found.get(i - self.listing.len()).cloned() {
                self.go_to_place(Place::Edit);
                self.go_to(&hit.id, hit.span);
            }
            return;
        }
        let Some(id) = self.listing.get(i).map(|l| l.id.clone()) else {
            return;
        };
        match purpose {
            Purpose::Open | Purpose::Search => {
                self.go_to_place(Place::Edit);
                self.open_construct(&id);
            }
            Purpose::BuildFrom => self.start_build_on(&id),
            Purpose::PutIn => self.put_in_open_build(&id),
        }
    }
}
