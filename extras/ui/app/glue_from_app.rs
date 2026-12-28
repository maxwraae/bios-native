//! Glue cut out of apps/bios (the window) when Build, Verify, sharing and sign-up were parked.
//! Each block names the file it came from. It does not compile on its own: it is the wiring a
//! plugin would need to put back (see extras/README.md).

// ---- from apps/bios/src/editor.rs 
    /// Stands the editor on bases that have no file behind them: a fragment a build would buy.
    ///
    /// A SECOND WAY OF DRAWING DNA IS A SECOND WAY OF BEING WRONG ABOUT IT (Max, 2026-12-08:
    /// "just the native editor render the insert"). So something bought goes through the map,
    /// the rows and the annotation drawing every other sequence in Bios goes through, as a
    /// construct that was never written down.
    ///
    /// It cannot be typed in: the caret, the selection and Save all belong to a plasmid with an
    /// id, and this has none. It is deliberately NOT given a made-up one to switch them on —
    /// Save and every edit command would then be aimed at a plasmid that is not there.
    pub(crate) fn show_bases(&mut self, name: &str) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let Some(sequence) = self.build.insert_bases(session, &self.listing, name) else {
            self.problem = Some(format!("\"{name}\" could not be read."));
            return;
        };
        // What was typed into the plasmid being left is saved before anything takes its place.
        if !self.save() {
            return;
        }
        self.let_go_of_opened();
        self.loose = Some(bios_core::Construct { name: name.to_string(), sequence, ..Default::default() });
        self.revision += 1;
    }

// ---- from apps/bios/src/editor.rs 
    /// Stands the editor on the plasmid a child would come out as.
    ///
    /// A CHILD ALREADY WRITTEN DOWN IS A REAL PLASMID, so that one is opened: the caret, Find,
    /// the history and Save all work, because there is something on disk for them to work on.
    /// Only a plan that has not been frozen falls back to the plan's own answer, which draws
    /// the same way and cannot be typed into.
    pub(crate) fn show_made(&mut self, child: &str) {
        if let Some(found) = self.listing.iter().find(|listed| listed.name == child) {
            let id = found.id.clone();
            self.go_to(&id, None);
            return;
        }
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let Some(made) = self.build.made_construct(session, child) else {
            self.problem = Some(format!("The plan does not say what \"{child}\" would come out as."));
            return;
        };
        if !self.save() {
            return;
        }
        self.let_go_of_opened();
        self.loose = Some(made);
        self.revision += 1;
    }

// ---- from apps/bios/src/modes.rs 
    /// Puts Build and Verify back where the project at `root` left them. A build or a run that
    /// is gone since is skipped in silence.
    pub(crate) fn restore_modes(&mut self, root: &Path) {
        let key = key_of(root);
        let Some(saved) = self.prefs.as_ref().and_then(|store| store.get().projects.modes.get(&key).cloned()) else {
            return;
        };
        if let Some(folder) = saved.build.filter(|f| self.folder_kinds.iter().any(|(k, kind)| k == f && (kind == "job" || kind == "build"))) {
            self.show_build(&folder);
        }
        if let Some(run) = saved.verify {
            // `verify_open` reads every verification first and goes back to the front door when
            // the one named is not among them.
            self.verify_open(&run);
            let folder = run.split_once("::").map_or(run.as_str(), |(f, _)| f);
            let here = matches!(&self.verify.screen, Screen::Board(f) | Screen::Alignment { folder: f, .. } if f == folder);
            if !here {
                self.verify.screen = Screen::Front;
            }
        }
    }

// ---- from apps/bios/src/lib.rs
        self.shared_on = None;
        self.conflicts.clear();

// ---- from apps/bios/src/lib.rs
            server: self.session.as_ref().is_some_and(|s| s.server().is_some()),
            shared: self.shared_on.is_some(),
            conflict: self.opened.as_ref().is_some_and(|o| self.conflicts.contains(&o.id)),
            place: match self.place {
                Place::Edit => 0,
                Place::Build => 1,
                Place::Verify => 2,
            },

// ---- from apps/bios/src/lib.rs
            places: self.session.is_some() || self.last_project().is_some(),

// ---- from apps/bios/src/lib.rs
                || self.docs.is_some()
                || self.signups.is_open(),

// ---- from apps/bios/src/lib.rs
            (menus::SHARE, _) => {
                let name = self.session.as_ref().map(|s| s.project().name().to_string()).unwrap_or_default();
                self.prompt = Some((Asked::ShareAs, ask::Prompt::new("Share this project on the server as", name, "Share")));
            }
            (menus::JOIN, _) => self.prompt = Some((Asked::Join, ask::Prompt::new("Join the shared project called", "", "Join"))),
            (menus::SYNC, _) => self.sync(),
            (menus::KEEP_MINE | menus::TAKE_THEIRS, Some((id, _))) => {
                let keep = if command == menus::KEEP_MINE { "mine" } else { "theirs" };
                if let Some(result) = self.run("settle_conflict", json!({ "plasmid": id.as_str(), "keep": keep })) {
                    self.told(&result["report"]);
                }
            }

// ---- from apps/bios/src/lib.rs
            // As the dock's places: from the projects page, into the project opened last.
            (menus::PLACE_EDIT, _) => self.dock_pressed(bios_ui::dock::Item::Place(Place::Edit)),
            (menus::PLACE_BUILD, _) => self.dock_pressed(bios_ui::dock::Item::Place(Place::Build)),
            (menus::PLACE_VERIFY, _) => self.dock_pressed(bios_ui::dock::Item::Place(Place::Verify)),

// ---- from apps/bios/src/lib.rs
            // A sheet already open stays as it is, with what was typed in it.
            (menus::SIGN_UP, _) if !self.signups.is_open() => self.signup_open(),

// ---- from apps/bios/src/lib.rs
            (Then::Verify(pick), Answer::Paths(paths)) => self.verify_picked(pick, paths),
            (Then::BuildFiles, Answer::Paths(paths)) => self.build.take_files(&paths),

// ---- from apps/bios/src/lib.rs
            (Then::OrderSheet(job), Answer::Paths(paths)) => {
                if let Some(path) = paths.first() {
                    // The save panel has already asked before replacing a file that is there.
                    self.run("save_order_sheet", json!({ "job": job, "file": path.display().to_string(), "overwrite": true }));
                }
            }

// ---- from apps/bios/src/lib.rs
                // Every place starts again from this project's own memory: the editors Build
                // and Verify kept, the build open and the run open were the last project's.
                self.place = Place::Edit;
                self.shelves.clear();
                self.build.backbone_changed();
                self.verify.screen = verify::Screen::Front;

// ---- from apps/bios/src/lib.rs
                self.restore_modes(&root);

// ---- from apps/bios/src/lib.rs
                self.folder_kinds =
                    project.folder_metas().unwrap_or_default().into_iter().map(|(path, meta)| (label(&path.with_extension("")), meta.kind)).collect();
                self.shared_on = bios_sync::connection(project).ok().flatten().map(|c| c.server);
                // A job's page is read from the files, so a change to any of them is a change to
                // it: read it again, and a plan worked out from what it said before says so.
                self.build.project_changed();
                // WHAT MAKES A FOLDER A JOB IS THE TABLE IN IT, not a record, so the command is
                // what knows. A build Bios started does also carry a record — the method it was
                // started with, which an empty table cannot hold — and that record must not list
                // the folder a second time.
                if let Ok(jobs) = session.execute("list_jobs", &json!({})) {
                    for job in jobs["jobs"].as_array().into_iter().flatten() {
                        if let Some(folder) = job["job"].as_str().filter(|f| *f != ".") {
                            if let Some(known) = self.folder_kinds.iter_mut().find(|(f, _)| f == folder) {
                                known.1 = "job".to_string();
                            } else {
                                self.folder_kinds.push((folder.to_string(), "job".to_string()));
                            }
                        }
                    }
                }

// ---- from apps/bios/src/lib.rs
        self.verify_refresh();

// ---- from apps/bios/src/lib.rs (Build: put into, build_for, start_build_on, put_in_open_build)
    /// Does what was asked for in the sidebar's list, through the commands.
    /// What "put this into the plasmid in front" would do, said in full: the parent it would open
    /// and the place it would open at. `None` when nothing is in front, or when there is nowhere
    /// chosen in it — a build has to say where, and a guess here is a guess about money.
    fn build_into_says(&self) -> Option<String> {
        let opened = self.opened.as_ref()?;
        let name = &opened.construct.name;
        Some(format!("Put into {name} at {}", self.build_into_place()?))
    }

    /// Where the caret or the selection in the plasmid in front says to open it, written the way
    /// a build's table writes it: a selection is the stretch that leaves, a caret is a point
    /// between two bases. A caret before the first base is the point after the last, which is
    /// the same place on a ring and the only way to write it.
    fn build_into_place(&self) -> Option<String> {
        let opened = self.opened.as_ref()?;
        let len = opened.construct.sequence.len();
        if let Some((from, to)) = self.ed.cursor.selection {
            return Some(format!("{}..{}", from + 1, to + 1));
        }
        let caret = self.ed.cursor.caret?;
        Some(if caret == 0 { format!("{len}|1") } else { format!("{caret}|{}", caret + 1) })
    }

    /// Puts `id` into the plasmid in front, where the caret or the selection says: a build named
    /// after the parent, made if it is not there, with one line added to it. Then the window goes
    /// and stands in front of that build, which is the half of the hop a person can see.
    fn build_into(&mut self, id: &ConstructId) {
        let (Some(parent), Some(place)) = (self.opened.as_ref().map(|o| o.id.clone()), self.build_into_place()) else {
            self.problem = Some("Open the plasmid this goes into first, and put the caret where it belongs.".to_string());
            return;
        };
        let Some(parent_path) = self.listing.iter().find(|l| l.id == parent).map(|l| label(&l.path)) else {
            return;
        };
        let Some(insert_path) = self.listing.iter().find(|l| l.id == *id).map(|l| label(&l.path)) else {
            return;
        };
        // One build per parent, so putting a second thing into the same plasmid joins the first
        // rather than starting a folder of its own: that table IS the panel of variants.
        // THE BUILD IS STARTED WITH WHAT THIS HOP ALREADY KNOWS: the plasmid in front and the
        // place in it. So a second thing into the same opening is one name, here and for an agent.
        let Some(folder) = self.build_for(&parent_path, Some(&place)) else {
            return;
        };
        let Some(added) = self.run("add_build_line", json!({ "job": folder, "parent": parent_path, "where": place, "insert": insert_path })) else {
            return;
        };
        self.go_to_place(Place::Build);
        self.build.show_job(&folder);
        // No notice: the page it lands on IS the answer - the build, its parent, its insert and
        // where it opens - and the bar that would say so is drawn across the foot, over the Run
        // button it would be telling them to press.
        let _ = &added;
    }

    /// The build that opens this parent, made if there is none, and what it is called.
    ///
    /// ONE BUILD PER PARENT. Putting a second thing into the same plasmid joins the first rather
    /// than starting a folder of its own, because that table IS the panel of variants — and a
    /// person who has to remember which of four folders holds which variant has lost the plot.
    fn build_for(&mut self, parent_path: &str, place: Option<&str>) -> Option<String> {
        let name = parent_path.rsplit('/').next().unwrap_or(parent_path);
        let folder = format!("{name} builds");
        if self.folder_kinds.iter().any(|(f, kind)| *f == folder && kind == "job") {
            return Some(folder);
        }
        let mut args = json!({ "folder": folder, "parent": parent_path });
        if let (Some(place), Some(map)) = (place, args.as_object_mut()) {
            map.insert("where".into(), json!(place));
        }
        self.run("create_build", args).map(|_| folder)
    }

    /// NEW BUILD ASKS WHAT IT OPENS. A build is one parent opened one way, so the first thing it
    /// needs is the parent — and the Build place lists builds, not plasmids, so there is nothing
    /// standing in front of you to assume. Where it opens comes afterwards, off the caret in the
    /// parent itself, because a guess there is a guess about money.
    fn start_build_on(&mut self, id: &ConstructId) {
        let Some(parent_path) = self.listing.iter().find(|l| l.id == *id).map(|l| label(&l.path)) else {
            return;
        };
        let Some(folder) = self.build_for(&parent_path, None) else {
            return;
        };
        self.go_to_place(Place::Build);
        self.build.show_job(&folder);
        // The parent stands beside its own page, which is where the caret that says how it opens
        // has to go, and what the page draws the build upon.
        self.open_construct(id);
    }

    /// One more thing into the build whose page is open, at the opening the build already has.
    fn put_in_open_build(&mut self, id: &ConstructId) {
        let (Some(job), Some(insert_path)) =
            (self.build.job_open().map(str::to_string), self.listing.iter().find(|l| l.id == *id).map(|l| label(&l.path)))
        else {
            return;
        };
        if self.run("add_build_line", json!({ "job": job, "insert": insert_path })).is_some() {
            self.build.show_job(&job);
        }
    }

// ---- from apps/bios/src/lib.rs
            Chosen::ShowFolder(folder) => {
                self.go_to_place(Place::Build);
                let job = self.folder_kinds.iter().any(|(f, kind)| *f == folder && kind == "job");
                if job {
                    self.build.show_job(&folder);
                } else {
                    self.build.show_folder(&folder);
                }
            }
            Chosen::BuildInto(id) => self.build_into(&id),
            // A BUILD STARTS BY SAYING WHAT IT OPENS. This used to land on the console, which
            // builds into "the plasmid in front" — and in a place whose column lists builds
            // there is no plasmid in front and no way to open one, so it told you to do
            // something you could not do from where you were standing.
            Chosen::NewBuild => {
                self.go_to_place(Place::Build);
                self.quick_open = Some(bios_ui::quick_open::QuickOpen::asking(bios_ui::quick_open::Purpose::BuildFrom));
            }

// ---- from apps/bios/src/lib.rs
    /// The sidebar: its head (the toggle and the project's name), the place's own list, its foot
    /// (the place's own actions), then its divider and drag edge.

// ---- from apps/bios/src/lib.rs
        // Each place's own actions, at the sidebar's foot: Edit makes plasmids and folders, Build
        // makes builds, Verify makes runs. A new plasmid in the Build place would land in a list
        // that holds no plasmids of its own. The way out to all projects is the dock's, and
        // Search is the island's (the v1 redesign, 2026-12-10).
        use bios_ui::lucide;
        let act = |glyph, label| sidebar::Act { glyph, label, active: false };
        let foot: Vec<sidebar::Act<'_>> = match self.place {
            Place::Verify => vec![act(lucide::PLUS, "Verify a new run")],
            Place::Build => vec![act(lucide::PLUS, "New build")],
            Place::Edit => {
                vec![act(lucide::PLUS, "New"), sidebar::Act { glyph: lucide::TRASH_2, label: "Recently deleted", active: self.nav.showing_deleted() }]
            }
        };

// ---- from apps/bios/src/lib.rs
        if self.place == Place::Verify {
            self.verify_panel(ui, body);
        } else if self.place == Place::Build {
            self.build_nav_panel(ui, body);
        } else if self.session.is_some() {
            let build_into = self.build_into_says();
            let model

// ---- from apps/bios/src/lib.rs
                folder_kinds: &self.folder_kinds,
                build_into: build_into.as_deref(),
                building: self.place == Place::Build,

// ---- from apps/bios/src/lib.rs
            Some(sidebar::Pressed::Act(i, row)) => match (self.place, i) {
                (Place::Verify, _) => self.verify.screen = verify::Screen::Front,
                (Place::Build, _) => self.nav_chose(session_nav::Chosen::NewBuild),
                (Place::Edit, 0) => self.nav.open_new_menu(row),
                (Place::Edit, _) => self.nav.toggle_deleted(),
            },

// ---- from apps/bios/src/lib.rs
            || self.signups.is_open()
            || self.connecting.is_open()

// ---- from apps/bios/src/lib.rs
    /// Shows what a sync said, and remembers which plasmids wait for a decision.
    fn told(&mut self, report: &Value) {
        let waiting: Vec<&str> = report["conflicts"].as_array().into_iter().flatten().filter_map(|c| c["plasmid"].as_str()).collect();
        self.conflicts = self.listing.iter().filter(|l| waiting.contains(&l.name.as_str())).map(|l| l.id.clone()).collect();
        let said: Vec<&str> = report["said"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let shown = match said.as_slice() {
            [] => None,
            [one] => Some((*one).to_string()),
            [first, rest @ ..] => Some(format!("{first} (and {} more)", rest.len())),
        };
        // A conflict is something to act on, so it is said the way a problem is.
        if self.conflicts.is_empty() {
            self.notice = shown;
        } else {
            self.problem = shown;
        }
    }

// ---- from apps/bios/src/lib.rs
            Asked::ShareAs => {
                if let Some(result) = self.run("share_project", json!({ "title": text })) {
                    self.told(&result["report"]);
                }
            }
            Asked::Join => {
                if let Some(result) = self.run("join_shared_project", json!({ "project": text })) {
                    self.told(&result["report"]);
                }
            }

// ---- from apps/bios/src/lib.rs
        // A BUILD'S OVERLAY BELONGS TO THE BUILD PLACE. The same plasmid opened in Edit is just
        // itself: carrying the wash, the band and the junctions across would be telling someone
        // editing a plasmid that a stretch of it is leaving, which is true of a job they are not
        // looking at and may have opened a fortnight ago.
        let built_on = self.opened.as_ref().map(|o| &o.id).filter(|_| self.place == Place::Build);
        // The junctions a build will make on this plasmid, if it is a build's parent and open
        // beside the panel. They ride the primer lane, so they reach the strip and the rows
        // alike: the band on the map says a junction is there, and down on the letters these say
        // which bases it is and how hot it runs.
        let joins = self.build.joins_on(built_on);
        // The same opening the map washes, as the letters count it: half-open round the ring,
        // inclusive on the bases.
        let leaving = self
            .build
            .opening_on(built_on)
            .map(|(up, down)| (up.rem_euclid(c.len() as i64) as usize, (down - 1).rem_euclid(c.len() as i64) as usize));

// ---- from apps/bios/src/lib.rs
                // In Build, the plasmid beside the panel is drawn with what this build does to
                // it: the stretch the opening takes out, washed, the features leaving with it
                // drawn dim, and WHAT GOES IN standing over the opening as a band, one run per
                // piece, each junction carrying the temperature it was solved to. It is the same
                // overlay the Build console puts on its own map, from the job's plan instead of
                // the console's.

// ---- from apps/bios/src/lib.rs
map::Overlay { bands: self.build.bands_on(built_on), dim: self.build.opening_on(built_on), lit_cuts: &lit_cuts, marks: &marks };

// ---- from apps/bios/src/lib.rs
    /// What was dropped on the window this frame. Verify takes every file of a drop, a run being
    /// many files; on the projects page sequence files start a project; anywhere else each is opened.

// ---- from apps/bios/src/lib.rs
        if self.place == Place::Verify && self.session.is_some() {
            // Verify takes every file of a drop: a run is many files.
            self.verify_dropped(dropped);
        } else if self.place == Place::Build && self.session.is_some() && self.build.folder_open().is_none() && !dropped.is_empty() {
            // IN BUILD, A DROPPED FILE IS AN INSERT. Everywhere else it is a plasmid joining the
            // project: the same gesture, read by where it lands, which is what the web does too.
            self.build.take_files(&dropped);
        } else {

// ---- from apps/bios/src/lib.rs
            let shown = if self.signups.is_open() {
                "first screen".to_string()
            } else {

// ---- from apps/bios/src/lib.rs
        // The first screen stands in front of everything: on a first launch, before the app.
        self.signup_layer(ui, full);

// ---- from apps/bios/src/lib.rs
        // Build always keeps the band, open tabs or not: its panel stands under it, and a strip
        // appearing when the first plasmid opens would drop the panel 38 points under the pointer
        // — so the row you pressed is not the row you were looking at.
        let band = has_project && self.place != Place::Verify && (!self.ed.tabs.is_empty() || self.place == Place::Build);

// ---- from apps/bios/src/lib.rs
            (true, Place::Build) => self.build_place(ui, work_rect, columns.tabs),
            (true, Place::Verify) => {
                let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
                self.verify_work(ui, work_rect, hovering);
            }
            (true, place) if place != Place::Edit => empty_place(ui, work_rect, place),

// ---- from apps/bios/src/lib.rs

        // Elsewhere than Edit the strip still shows the tabs of the editor being worked on. Build
        // draws its own, over its editor column alone: the air above its panel belongs to nothing.
        let strip_elsewhere = !self.work_hidden && !matches!(self.place, Place::Edit | Place::Build);
        if let Some(tabs_rect) = columns.tabs.filter(|_| strip_elsewhere) {
            self.tab_row(ui, tabs_rect, lead, true);
        }

// ---- from apps/bios/src/lib.rs (the Build place: build_place, build_stage, build_panel, build_requests, save_order_sheet, build_nav_panel, chose_child, show_build_step, show_build; many(), empty_place())
impl App {
    /// The Build place: the editor on the left, the build in a panel on its right, and the few
    /// things Build cannot do for itself — opening a plasmid, the clipboard, saying what went wrong.
    ///
    /// THE BUILD STAYS PUT (native only: Max asked for it, 2026-11-26). The build is a narrow panel
    /// on the left and the plasmid you are checking fills the rest, so the window reads sidebar,
    /// build, plasmid. What you press in the panel — a parent, an insert, a plasmid a design made —
    /// opens in the editor beside it, and the panel does not move: checking one never costs you the
    /// build you were reading. The column is cut by the same [`app_layout::sides`] the editor's own
    /// split uses.
    ///
    /// Only a job's page stands in the panel. The ported console is drawn for a whole column — its
    /// map answers "where do we cut" and wants the room — so it keeps one, and the web's Build is
    /// unchanged until a job is open.
    fn build_place(&mut self, ui: &mut egui::Ui, rect: Rect, tabs: Option<Rect>) {
        if self.session.is_none() {
            return;
        }
        if self.build_panel_rect(rect).is_none() {
            self.build_panel(ui, rect);
            if let Some(tabs) = tabs.filter(|_| !self.work_hidden) {
                self.tab_row(ui, tabs, 0.0, true);
            }
            return;
        }
        let column = tabs.map_or(rect, |t| t.union(rect));
        // THE PANEL STANDS ON THE LEFT, and the plasmid takes the rest (Max, asked and answered
        // 2026-11-28; he had said so in conversation before that). His written design for the
        // places says the panel goes on the RIGHT, so this looks like a mistake and is not:
        // do not swap it back without asking him again.
        //
        // Why this way round: Edit and Verify both put what you press on the left and what you
        // are looking at on the right, and the build panel is a thing you press — a parent, an
        // insert, a child — each of which opens beside it. The cost, which he took knowingly, is
        // that the plasmid shifts across when you come here from Edit.
        let (panel, work) = app_layout::sides(column, self.build.divider);
        let top = self.build_top(rect);
        // The page's white over both sides, as in Edit and Verify: what shows of it while the
        // sidebar is away and both stand under it reads as one page across the window.
        ui.painter().rect_filled(column, 0.0, theme::TOKENS.color.cell);
        // The tabs belong over the plasmid they open, so the strip starts where the panel ends. The
        // air above the panel is the head band: the traffic lights sit there when the sidebar is
        // away, which is why the editor's own lead is not wanted on this side.
        // BUILD'S OWN SURFACE STANDS HERE, not a plasmid editor. The questions asked in this
        // place are about pieces — where does this open, what am I replacing, what am I buying —
        // and a view that knows only whole molecules answers them with a four-pixel band on a
        // ring. An editor comes back only when a plasmid was asked for by name, the way Verify
        // puts its own board here rather than borrowing one.
        if self.build.editor_on {
            self.editors(ui, rect.intersect(work), tabs.map(|t| t.intersect(work)), 0.0);
        } else {
            // The stage has no tab strip, and starts where the panel does, so its head and the
            // panel's are one row.
            self.build_stage(ui, Rect::from_min_max(pos2(work.left(), top), work.max));
        }
        self.build_panel(ui, Rect::from_min_max(pos2(panel.left(), top), panel.max));
        if let Some((frac, _)) = app_layout::split_divider(ui, column, work) {
            self.build.divider = frac;
        }
    }

    /// BUILD'S OWN DRAWING SURFACE: one stage, drawn as linear DNA at one scale.
    ///
    /// Its own function because `build_place` is already at clippy's complexity limit, and
    /// because what a stage is made of is Build's business rather than the window's.
    fn build_stage(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(session) = &self.session else {
            return;
        };
        let about = self.build.method_about(session);
        match self.build.stage.clone() {
            build::Stage::Method => {
                bios_ui::build_stage::method(ui, rect, &self.build.method_makes(), &about, &self.build.method_lines());
            }
            build::Stage::Parent { name, step } => {
                // AN EMPTY NAME MEANS "THE ONE THIS BUILD OPENS", worked out here and not when
                // the stage was chosen: a stage can be asked for before the job's page has been
                // read, and the page is where the parents are named.
                let name = if name.is_empty() { self.build.first_parent().unwrap_or_default() } else { name };
                let shown = self.build.parent_stage(session, &self.listing, &name, step);
                let caption = shown.as_ref().map(|s| s.caption.clone()).unwrap_or_default();
                // 1-based from the plan, 0-based on the piece as everything drawn is.
                let tips: Vec<String> =
                    shown.iter().flat_map(|s| &s.primers).map(|p| p.tm.map(|tm| format!("{:.1} °C", tm)).unwrap_or_default()).collect();
                let primers: Vec<bios_ui::build_stage::Mark<'_>> = shown
                    .iter()
                    .flat_map(|s| &s.primers)
                    .zip(&tips)
                    .map(|(p, tip)| bios_ui::build_stage::Mark { name: &p.name, from: p.from - 1, to: p.to - 1, forward: p.forward, note: tip })
                    .collect();
                let pieces: Vec<bios_ui::build_stage::Piece<'_>> = shown
                    .iter()
                    .map(|shown| bios_ui::build_stage::Piece {
                        dna: &shown.dna,
                        at: 0,
                        tier: Some(0),
                        dim: shown.dim,
                        ink: bios_ui::theme::TOKENS.color.ink,
                        // One molecule on the stage, so it is named by the stage's caption
                        // rather than on its own lane, where the primers and the cut are drawn.
                        label: "",
                        note: "",
                        primers: &primers,
                        // The parent stands still: it is what the motion is measured against.
                        closes: 0,
                        ruler: true,
                    })
                    .collect();
                // A stage that could not work its parent out still says so, rather than leaving
                // half the window empty and meaning nothing by it.
                let says = match &shown {
                    Some(shown) => shown.says.clone(),
                    None if name.is_empty() => "This build has no parent yet.".to_string(),
                    None => format!("\"{name}\" could not be read."),
                };
                let model = bios_ui::build_stage::Model {
                    about: &about,
                    heading: "How it opens",
                    says: &says,
                    caption: &caption,
                    pieces: &pieces,
                    seams: &[],
                    costs: "",
                    steps: shown.as_ref().map_or(1, |s| s.steps),
                    t: 1.0,
                    window: self.build.looking_at(bios_ui::build_stage::whole(&pieces)),
                };
                match bios_ui::build_stage::show(ui, rect, &model) {
                    // Stepping walks the other ways this parent could be opened.
                    Some(bios_ui::build_stage::Action::Step(by)) => {
                        let total = shown.as_ref().map_or(1, |s| s.steps) as i64;
                        let next = (step as i64 + by).rem_euclid(total.max(1)) as usize;
                        self.build.look = None;
                        self.build.stage = build::Stage::Parent { name, step: next };
                    }
                    Some(bios_ui::build_stage::Action::Look(at)) => self.build.look = Some(at),
                    _ => {}
                }
            }
            build::Stage::Assembly { child } => {
                let motion = self.build.motion_at(ui.input(|i| i.time));
                // While it is moving the window has to keep coming back for the next frame.
                if motion < 1.0 {
                    ui.ctx().request_repaint();
                }
                self.build.hold_assembly(session, &child);
                let made = self.build.assembly_of(&child);
                let dna: Vec<bios_core::Construct> = made
                    .iter()
                    .flat_map(|a| &a.pieces)
                    .map(|p| bios_core::Construct { sequence: p.bases.clone(), circular: false, ..Default::default() })
                    .collect();
                let pieces: Vec<bios_ui::build_stage::Piece<'_>> = made
                    .iter()
                    .flat_map(|a| &a.pieces)
                    .zip(&dna)
                    .map(|(piece, dna)| bios_ui::build_stage::Piece {
                        dna,
                        at: piece.at,
                        // Let the stage pack them: an arm lying over the backbone must not land
                        // on the same tier as the backbone, or the overlap reads as a smear.
                        tier: None,
                        dim: None,
                        ink: bios_ui::build_console::frag_color(piece.hue),
                        label: &piece.label,
                        note: &piece.note,
                        primers: &[],
                        closes: piece.closes,
                        // The ruler here is the child's, not any one piece's, so a piece drawing
                        // its own numbering would be answering a question nobody asked.
                        ruler: false,
                    })
                    .collect();
                let seams: Vec<bios_ui::build_stage::Seam> = made
                    .iter()
                    .flat_map(|a| &a.seams)
                    .map(|s| bios_ui::build_stage::Seam { at: s.at, bp: s.bp, tm: s.tm, reads: &s.reads })
                    .collect();
                let says = made.as_ref().map(|a| a.says.clone()).unwrap_or_else(|| format!("\"{child}\" could not be worked out."));
                let model = bios_ui::build_stage::Model {
                    about: &about,
                    heading: "What goes in the tube",
                    says: &says,
                    caption: "",
                    pieces: &pieces,
                    window: self.build.looking_at(match &made {
                        // Half the stretch again either side: enough backbone to see the arms
                        // lying over DNA that stays, without the rest of the plasmid shouting.
                        Some(made) => {
                            let at =
                                bios_layout::overview::stage::window_on(made.focus.0, made.focus.1, (made.focus.1 - made.focus.0) as f64 / 2.0, 60.0);
                            // The view travels with the pieces. Held still, the motion would
                            // carry the very thing being looked at off the side of the screen.
                            bios_layout::overview::stage::Window { at: at.at + f64::from(made.closes as f32) * f64::from(1.0 - motion), ..at }
                        }
                        None => bios_ui::build_stage::whole(&pieces),
                    }),
                    seams: &seams,
                    costs: made.as_ref().map_or("", |m| m.costs.as_str()),
                    steps: 1,
                    t: motion,
                };
                if let Some(bios_ui::build_stage::Action::Look(at)) = bios_ui::build_stage::show(ui, rect, &model) {
                    self.build.look = Some(at);
                }
            }
            build::Stage::Insert { name } => {
                // An empty name means "the first thing this build puts in", worked out here and
                // not when the stage was chosen: a stage can be asked for before the job's page
                // has been read, and the page is where the inserts are named.
                let name = if name.is_empty() { self.build.first_insert().unwrap_or_default() } else { name };
                // ONE INSERT, AS DNA. The panel beside this already lists them; a list on both
                // sides of the window answers the same question twice and the actual bases —
                // the thing with nowhere else to be read — appear on neither.
                let bases = self.build.insert_bases(session, &self.listing, &name);
                let says = match &bases {
                    Some(bases) => format!("{} going into this build", many(bases.len(), "base")),
                    None => format!("\"{name}\" could not be read."),
                };
                let dna = bases.map(|bases| bios_core::Construct { name: name.clone(), sequence: bases, circular: false, ..Default::default() });
                if let Some(copy) = bios_ui::build_stage::letters_of(ui, rect, &name, &says, dna.as_ref()) {
                    self.to_clipboard = Some(copy);
                }
            }
            build::Stage::Made => {
                let list = self.build.made_rows(session, &self.listing);
                let rows: Vec<bios_ui::build_stage::Row<'_>> = list
                    .iter()
                    .map(|r| bios_ui::build_stage::Row {
                        press: true,
                        warn: r.warn,
                        left: &r.left,
                        right: &r.right,
                        n: r.n,
                        kind: &r.kind,
                        name: &r.name,
                        bp: r.bp,
                        note: &r.note,
                        sequence: &r.sequence,
                    })
                    .collect();
                let says = match rows.len() {
                    0 => "Nothing has been built from this yet.".to_string(),
                    n => format!("{} on disk · press one to see what it was made of", many(n, "plasmid")),
                };
                // THE WALK BACK: from a plasmid that exists to the assembly that made it.
                let pressed = bios_ui::build_stage::rows(ui, rect, "What was built", &says, &rows);
                if let Some(child) = pressed.and_then(|i| list.get(i)).map(|r| r.name.clone()) {
                    self.build.restart_motion();
                    self.build.stage = build::Stage::Assembly { child };
                }
            }
            build::Stage::Order => {
                let list = self.build.order_rows(session);
                let rows: Vec<bios_ui::build_stage::Row<'_>> = list
                    .iter()
                    .map(|r| bios_ui::build_stage::Row {
                        press: false,
                        warn: r.warn,
                        left: &r.left,
                        right: &r.right,
                        n: r.n,
                        kind: &r.kind,
                        name: &r.name,
                        bp: r.bp,
                        note: &r.note,
                        sequence: &r.sequence,
                    })
                    .collect();
                let bp: i64 = list.iter().map(|r| r.bp).sum();
                let says = format!("{} to buy · {bp} bp in all", many(rows.len(), "thing"));
                // An order list is read here and bought somewhere else, so it has to leave well.
                match bios_ui::build_stage::order_table(ui, rect, "What to order", &says, &rows) {
                    Some(bios_ui::build_stage::Took::Copy(tsv)) => self.to_clipboard = Some(tsv),
                    Some(bios_ui::build_stage::Took::Save) => self.save_order_sheet(),
                    None => {}
                }
            }
        }
    }

    /// Where the build's own panel stands in the work column `rect`, when it has one of its own.
    /// `None` means the build has the whole column, which is how the ported console is drawn.
    pub(crate) fn build_panel_rect(&self, rect: Rect) -> Option<Rect> {
        if self.place != Place::Build || self.build.job_open().is_none() {
            return None;
        }
        let panel = app_layout::sides(rect, self.build.divider).0;
        Some(Rect::from_min_max(pos2(panel.left(), self.build_top(rect)), panel.max))
    }

    /// How high Build's panel and stage reach over the work cell `rect`, which Build always keeps
    /// under the head band (see `window_ui`).
    ///
    /// UP THROUGH THE BAND while the sidebar is shown: nothing else stands in it over the work
    /// column then — the traffic lights and the toggle are both in the sidebar's head —
    /// so the panel's head and the stage's are the band, one row across the window, as a Mac
    /// window's columns carry their titles in the toolbar. An empty strip over both, the panel's a
    /// shade apart from it, read as a gap between the window's top and its content.
    ///
    /// UNDER IT while the sidebar is away, when the traffic lights and the toggle stand at the
    /// band's left end, over the panel's name.
    fn build_top(&self, rect: Rect) -> f32 {
        if self.panel_hidden { rect.top() } else { rect.top() - theme::TOKENS.size.head_h }
    }

    /// The build itself: the map that answers "where do we cut", the console that asks "what goes
    /// in", and the folder's page once something has been built.
    fn build_panel(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(session) = &self.session else {
            return;
        };
        // On a folder's page the backbone in front is nobody's business: the page is about the
        // folder's own frozen copy.
        let construct = self.build.folder_open().is_none().then(|| self.opened.as_ref().map(|o| o.construct.clone())).flatten();
        let plasmid = self.opened.as_ref().and_then(|o| self.listing.iter().find(|l| l.id == o.id)).map(|l| label(&l.path));
        let root = session.project().root().to_path_buf();
        let at = self.build_into_place();
        let ctx = build::Ctx { backbone: construct.as_ref(), plasmid, at, listing: &self.listing, folders: &self.folders, root: &root };
        // Kept inside its own column: a chip or a floating row that runs past the panel's edge
        // stops there rather than standing over the plasmid beside it.
        let requests = ui
            .scope_builder(egui::UiBuilder::new().id_salt("build-panel").max_rect(rect), |ui| {
                ui.set_clip_rect(rect);
                self.build.show(ui, rect, session, &ctx)
            })
            .inner;
        self.build_requests(requests);
    }

    /// What the build asked the window for, from its page or from its own column.
    fn build_requests(&mut self, requests: Vec<build::Request>) {
        for request in requests {
            match request {
                build::Request::Refresh => self.refresh(),
                build::Request::OpenAt(id, from, to) => self.go_to(&id, Some((from, to))),
                build::Request::Open(path) => {
                    if let Some(id) = self.listing.iter().find(|l| label(&l.path) == path).map(|l| l.id.clone()) {
                        self.open_construct(&id);
                        if !self.ed.tabs.contains(&id) {
                            self.ed.tabs.push(id);
                        }
                    }
                }
                // After the Open above, so they are held against the plasmid now in front.
                build::Request::Hold(oligos) => self.hold_oligos(&oligos),
                build::Request::Copy(text) => self.to_clipboard = Some(text),
                // The loop closes: Build hands its plasmids to Verify as that run's maps, and the
                // window goes and stands in front of it rather than saying where it put it.
                build::Request::GoVerify(folder) => {
                    self.verify.screen = verify::Screen::Board(folder);
                    self.go_to_place(Place::Verify);
                }
                build::Request::Say(said) => self.problem = Some(said),
                build::Request::AskForFiles => self.ask(FileDialog::open_many().title("Sequences to put in"), Then::BuildFiles),
                // The palette, not Build's own column: what goes into a build is a
                // plasmid of the project, and the Build place lists builds.
                build::Request::NewBuild => self.nav_chose(session_nav::Chosen::NewBuild),
                build::Request::AskWhatGoesIn => {
                    self.quick_open = Some(bios_ui::quick_open::QuickOpen::asking(bios_ui::quick_open::Purpose::PutIn));
                }
                build::Request::ShowBases(name) => self.show_bases(&name),
                build::Request::ShowMade(child) => self.show_made(&child),
                build::Request::ShowFolder(folder) => {
                    self.run("show_folder", json!({ "folder": folder }));
                }
            }
        }
    }

    /// Asks where to write the open job's order sheet, and writes it there.
    ///
    /// A PLAN IS FOR BUYING AND DOING, somewhere that is not Bios. Max, 2026-12-08: "it is not
    /// clear how I actually get all the things for the project, how I export that." Freezing had
    /// been writing four csv files into the order's folder all along and nothing in the window
    /// said so; this is the same four, as one workbook, wherever he wants it, before or after.
    fn save_order_sheet(&mut self) {
        let Some(job) = self.build.job_open().map(str::to_string) else {
            return;
        };
        let last = job.rsplit('/').next().unwrap_or(&job);
        let named = if job == "." { "Order".to_string() } else { format!("{last} order") };
        self.ask(FileDialog::save().title("Save the order sheet").file_name(format!("{named}.xlsx")), Then::OrderSheet(job));
    }

    /// Build's own column: the project's builds, each with what it makes under it.
    fn build_nav_panel(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let root = session.project().root().to_path_buf();
        let ctx = build::Ctx { backbone: None, plasmid: None, at: None, listing: &self.listing, folders: &self.folders, root: &root };
        let here = self.build.job_open().or_else(|| self.build.folder_open()).map(str::to_string);
        let children = self.build.nav_children(&ctx);
        let builds: Vec<bios_ui::build_nav::NavBuild> = self
            .folder_kinds
            .iter()
            .filter(|(_, kind)| kind == "job" || kind == "build")
            .map(|(folder, kind)| bios_ui::build_nav::NavBuild {
                name: folder.rsplit('/').next().unwrap_or(folder).to_string(),
                job: kind == "job",
                // Only the one whose page is open knows what it makes: reading a table and
                // resolving every line of it is the job's own work.
                children: if here.as_deref() == Some(folder.as_str()) { children.clone() } else { Vec::new() },
                folder: folder.clone(),
            })
            .collect();
        let open = match (&here, self.build.chosen_child()) {
            (Some(folder), Some(name)) => bios_ui::build_nav::NavOpen::Child { folder: folder.clone(), name: name.to_string() },
            (Some(folder), None) => bios_ui::build_nav::NavOpen::Build(folder.clone()),
            (None, _) => bios_ui::build_nav::NavOpen::Nothing,
        };
        let chosen = self.build_nav.show(ui, rect, &builds, &open);
        for choice in chosen {
            match choice {
                bios_ui::build_nav::NavChosen::Build(folder) => self.show_build(&folder),
                bios_ui::build_nav::NavChosen::Child { folder, name } => self.chose_child(&folder, &name),
            }
        }
    }

    /// Looks at one of the things a build makes: the row in the column and the picture on the
    /// page are the same press, and before Run it is the press that works that child out.
    fn chose_child(&mut self, folder: &str, name: &str) {
        // Into its build first when it belongs to another; within the same build the child's own
        // press decides what stands on the right.
        if self.build.job_open() != Some(folder) && self.build.folder_open() != Some(folder) {
            self.show_build(folder);
        }
        let Some(session) = self.session.as_ref() else { return };
        let root = session.project().root().to_path_buf();
        let ctx = build::Ctx { backbone: None, plasmid: None, at: None, listing: &self.listing, folders: &self.folders, root: &root };
        let requests = self.build.choose_child(session, &ctx, name);
        self.build_requests(requests);
    }

    /// Stand the right-hand side on one act of the chosen child's recipe, by its place in it.
    pub(crate) fn show_build_step(&mut self, at: usize) {
        let Some(session) = self.session.as_ref() else { return };
        let root = session.project().root().to_path_buf();
        let ctx = build::Ctx { backbone: None, plasmid: None, at: None, listing: &self.listing, folders: &self.folders, root: &root };
        let requests = self.build.show_step(session, &ctx, at);
        self.build_requests(requests);
    }

    /// Opens a build's page: a job's table, or one of the console's build folders. Pressing the
    /// one already open shows its page again on the right, whatever was standing there.
    fn show_build(&mut self, folder: &str) {
        if self.folder_kinds.iter().any(|(f, kind)| f == folder && kind == "job") {
            self.build.show_job(folder);
        } else {
            self.build.show_folder(folder);
        }
    }
}

/// "one thing", "three things": a count said the way a person says it.
fn many(n: usize, thing: &str) -> String {
    if n == 1 { format!("1 {thing}") } else { format!("{n} {thing}s") }
}

/// What the work column says in a place that is not built here yet: one sentence, rather than a
/// place that silently does nothing.
fn empty_place(ui: &egui::Ui, rect: Rect, place: Place) {
    ui.painter().rect_filled(rect, 0.0, theme::TOKENS.color.cell);
    let said = match place {
        Place::Edit => return,
        Place::Build => "Build is not in this version of Bios yet.",
        Place::Verify => "Verify is not in this version of Bios yet.",
    };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, said, theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.muted);
}

// ---- from apps/bios/src/lib.rs (--build-* flags for pictures)
#[derive(Default)]
struct BuildStart {
    inserts: Option<String>,
    file: Option<String>,
    compute: bool,
    fill: bool,
    after: bool,
    folder: Option<String>,
    job: Option<String>,
    child: Option<String>,
    /// Which of Build's own stages to stand on, for a picture of it.
    stage: Option<String>,
    /// Which act of the chosen child's recipe to stand on, counted from 1 as the page numbers
    /// them, for a picture of it.
    step: Option<usize>,
    /// How many bases the stage's window spans, for a picture of it zoomed in.
    zoom: Option<i64>,
}

/// The Build place as a picture can reach it: what to put in, whether to design it, which half of
/// the screen the map has, and a folder's page.
fn start_build(app: &mut App, start: BuildStart) {
    if let Some(file) = start.inserts {
        match std::fs::read_to_string(&file) {
            Ok(text) => app.build.seed(&text, start.compute),
            Err(e) => app.problem = Some(format!("{file}: {e}")),
        }
    }
    if let Some(file) = start.file {
        // The same door a dropped file goes through.
        app.build.take_files(&[PathBuf::from(file)]);
    }
    if start.fill {
        app.build.fill();
    }
    if start.after {
        app.build.show_product();
    }
    if let Some(folder) = start.folder {
        app.build.show_folder(&folder);
    }
    if let Some(job) = start.job {
        app.build.show_job(&job);
        // Pressing one of the things it makes, which before Run is also what works that child
        // out. The job has to be open first, so this comes after it and not with the flags.
        if let Some(child) = start.child {
            app.chose_child(&job, &child);
        }
    }
    // An act of the recipe, which decides the right-hand side for itself — so it comes after the
    // child and before the stage, which a picture may still override.
    if let Some(step) = start.step {
        app.show_build_step(step.saturating_sub(1));
    }
    // Narrows whatever the stage chose, about its own middle, so a zoomed picture is of the
    // same thing and not of somewhere else.
    app.build.zoom_to = start.zoom.map(|bp| bp as f64);
    match start.stage.as_deref() {
        None => {}
        Some("method") => app.build.stage = build::Stage::Method,
        Some("inserts") => app.build.stage = build::Stage::Insert { name: app.build.first_insert().unwrap_or_default() },
        Some("made") => app.build.stage = build::Stage::Made,
        Some("order") => app.build.stage = build::Stage::Order,
        Some("assembly") => {
            let child = app.build.chosen_child().map(str::to_string).or_else(|| app.build.first_child()).unwrap_or_default();
            app.build.stage = build::Stage::Assembly { child };
        }
        Some("parent") => {
            // The parent the job opens, which is the one a picture of this stage wants.
            let parent = app.build.first_parent().unwrap_or_default();
            app.build.stage = build::Stage::Parent { name: parent, step: 0 };
        }
        Some(other) => app.problem = Some(format!("--build-stage is method, parent, inserts, assembly, order or made, not \"{other}\"")),
    }
}

// ---- from apps/bios/src/lib.rs
  --place    start in this place: edit, build or verify
  --build-inserts  with --place build: take the sequences in this file as the inserts
  --build-file     with --place build: take this file as an insert, as dropping it does
  --build-compute  with --build-inserts: design them before the picture is taken
  --build-fill     with --place build: answer the cut and give the list the screen
  --build-after    with --build-compute: draw what the design makes, not the backbone
  --build-folder   with --place build: open this build folder's page
  --build-job      with --place build: open this job folder's page
  --build-stage    with --place build: stand on one of Build's own stages: method, parent, inserts, assembly, order, made
  --build-zoom     with --build-stage: how many bases the stage's window spans
  --build-child    with --build-job: press one of the things it makes, by name

// ---- from apps/bios/src/lib.rs
  --intro    start with a sheet open: build, verify or welcome (how things work), or signup (news)

// ---- from apps/bios/src/lib.rs
  --verify-open    with --place verify: open this verification's board, or folder::sample for an alignment (@N on its Nth change)

// ---- from apps/bios/src/lib.rs
    bios_engine::join::set_up();

// ---- from apps/bios/src/lib.rs
    let (mut place, mut build_inserts, mut build_folder, mut build_compute) = (None, None, None, false);
    let mut build_job: Option<String> = None;
    let mut build_child: Option<String> = None;
    let mut build_stage: Option<String> = None;
    let mut build_step: Option<usize> = None;
    let mut build_zoom: Option<i64> = None;
    let (mut build_fill, mut build_after) = (false, false);
    let mut build_file = None;

// ---- from apps/bios/src/lib.rs
    let mut verify_open: Option<String> = None;

// ---- from apps/bios/src/lib.rs
            "--place" => place = args.next(),
            "--verify-open" => verify_open = args.next(),

// ---- from apps/bios/src/lib.rs
            "--build-inserts" => build_inserts = args.next(),
            "--build-folder" => build_folder = args.next(),
            "--build-job" => build_job = args.next(),
            "--build-child" => build_child = args.next(),
            "--build-stage" => build_stage = args.next(),
            "--build-step" => build_step = args.next().and_then(|n| n.parse().ok()),
            "--build-zoom" => build_zoom = args.next().and_then(|n| n.parse().ok()),
            "--build-compute" => build_compute = true,
            "--build-file" => build_file = args.next(),
            "--build-fill" => build_fill = true,
            "--build-after" => build_after = true,

// ---- from apps/bios/src/lib.rs
    app.signup_arrive();
    app.signin_resume();

// ---- from apps/bios/src/lib.rs
    // The Build place, as a picture can reach it: the place itself, what to put in, whether to
    // design it, and a folder's page.
    match place.as_deref() {
        Some("build") => app.go_to_place(Place::Build),
        Some("verify") => app.go_to_place(Place::Verify),
        Some("edit") | None => {}
        Some(other) => app.problem = Some(format!("--place is edit, build or verify, not \"{other}\"")),
    }
    app.panel_hidden |= hide_panel;
    // Verify's board or an alignment, for a picture.
    verify_open.iter().for_each(|what| app.verify_open(what));
    start_build(
        &mut app,
        BuildStart {
            inserts: build_inserts,
            file: build_file,
            compute: build_compute,
            fill: build_fill,
            after: build_after,
            folder: build_folder,
            job: build_job,
            child: build_child,
            stage: build_stage,
            step: build_step,
            zoom: build_zoom,
        },
    );

// ---- from apps/bios/src/lib.rs
        Some("build") => {
            app.go_to_place(Place::Build);
            app.intro_toggle();
        }
        Some("verify") => {
            app.go_to_place(Place::Verify);
            app.intro_toggle();
        }
        Some("welcome") => app.welcome_open(),
        Some("signup") => app.signup_open(),
        Some(other) => app.problem = Some(format!("--intro takes build, verify, welcome or signup, not {other}")),

// ---- from apps/bios/src/intro_sheet.rs
        Place::Build => Some(&intro::BUILD),
        Place::Verify => Some(&intro::VERIFY),
        Place::Edit => None,

// ---- from apps/bios/src/intro_sheet.rs
        Place::Edit => "edit",
        Place::Build => "build",
        Place::Verify => "verify",

// ---- from apps/bios/src/intro_sheet.rs
        self.intro = None;
        // One sheet at a time. A sign-up not answered yet follows the welcome sheet again.
        self.signups.sheet = None;
        self.welcome

// ---- from apps/bios/src/intro_sheet.rs
            let commands = [menus::PLACE_EDIT, menus::PLACE_BUILD, menus::PLACE_VERIFY, menus::NEXT_TAB, menus::INTRO];

// ---- from apps/bios/src/connecting.rs
    /// Done or Cancel on the Connect sheet. Opened from the welcome sheet, it hands on to the
    /// sign-up for news, which follows the welcome sheet: welcome, sign-up, then the app.
    pub(crate) fn close_connect(&mut self) {
        if self.connecting.close() {
            self.signup_after_welcome();
        }
    }

// ---- from apps/bios/src/lib.rs
    /// Brings in what others saved on the server and sends what was saved here.
    fn sync(&mut self) {
        if let Some(result) = self.run("sync_project", json!({})) {
            self.told(&result);
        }
    }

// ---- from apps/bios/src/island.rs
    /// Verify's run: Stop cancels it.
    Verifying,
    /// Build's designs being worked out: Stop lets go of them.
    Designing,
    /// Open goes to a verification's board.
    OpenVerification(String),

// ---- from apps/bios/src/island.rs
    ("share_project", menus::SHARE, "Share this project"),
    ("join_shared_project", menus::JOIN, "Join a shared project"),
    ("sync_project", menus::SYNC, "Sync with the server"),

// ---- from apps/bios/src/island.rs
    ("create_build", menus::PLACE_BUILD, "Go to Build"),
    ("create_verification", menus::PLACE_VERIFY, "Go to Verify"),

// ---- from apps/bios/src/island.rs
        if let Some(said) = self.verify_progress() {
            self.isle.island.progress(said, None);
            self.isle.act = Some(Act::Verifying);
        } else if let Some((done, total)) = self.build.progress() {
            let fraction = done as f32 / total.max(1) as f32;
            self.isle.island.progress(format!("Designing {} of {total}", (done + 1).min(total)), Some(fraction));
            self.isle.act = Some(Act::Designing);
        } else if matches!(self.isle.act, Some(Act::Verifying | Act::Designing))
            && matches!(self.isle.island.message(), Some(Message::Progress { .. }))
        {
            self.isle.island.done();
            self.isle.act = None;

// ---- from apps/bios/src/island.rs
            (Some(_), Place::Build, _) => "Search builds, or type what to do".to_string(),
            (Some(_), Place::Verify, _) => "Search runs, or type what to do".to_string(),

// ---- from apps/bios/src/island.rs
            Press::Stop => match self.isle.act {
                Some(Act::Verifying) => self.verify_stop(),
                Some(Act::Designing) => self.build.stop(),
                _ => {}
            },
            Press::Open => {
                if let Some(Act::OpenVerification(folder)) = self.isle.act.clone() {
                    self.isle.island.done();
                    self.go_to_place(Place::Verify);
                    self.verify_open(&folder);
                }
            }

// ---- from apps/bios/src/island.rs
        if self.isle.act.is_none() && matches!(self.isle.island.message(), Some(Message::Progress { .. })) {
            // Progress on the island is a long job's (Build's designs and Verify's runs, parked
            // in extras/); with none running, a stale bar goes.
            self.isle.island.done();
        }

// ---- from apps/bios/src/settings_window.rs
        let account = self.signups.account.clone();
        let account = account.as_ref().map(|(name, email)| (name.as_str(), email.as_str()));
        let model = Model { rows: &rows, groups: &keys::GROUPS, changed, version: env!("CARGO_PKG_VERSION"), account };

// ---- from apps/bios/src/snapshot.rs
    Setup { name: "build", about: "Build, with a new build started on the open plasmid.", set: build_on_front },
    Setup {
        name: "build-front",
        about: "Build with no build open: its title, one sentence and New build.",
        set: |app, _| app.go_to_place(Place::Build),
    },
    Setup { name: "verify", about: "The Verify place, waiting for sequencing.", set: |app, _| app.go_to_place(Place::Verify) },

// ---- from apps/bios/src/snapshot.rs
    Setup {
        name: "builds",
        about: "Build's list with builds in it: the open one making three children whose names differ only at the end, and one that makes nothing yet.",
        set: builds_listed,
    },
    Setup {
        name: "verifications",
        about: "Verify's list with verifications in it: a long-named one with two maps and two alignments, its board open, and an empty one.",
        set: verifications_listed,
    },

// ---- from apps/bios/src/snapshot.rs
    Setup {
        name: "dock-build",
        about: "Build in a project with no builds yet: what a build is and New build, the dock at the foot with Build lit.",
        set: |app, _| app.go_to_place(Place::Build),
    },
    Setup {
        name: "dock-verify",
        about: "Verify with nothing run yet, the dock at the foot with Verify lit.",
        set: |app, _| app.go_to_place(Place::Verify),
    },

// ---- from apps/bios/src/snapshot.rs (pictures of Build and Verify)
/// Two builds in Build's list. The open one, on the open plasmid, has three lines in its table,
/// so it makes three children whose names are the same until their last few characters, one of
/// them too long for the column; the other, on a second plasmid, makes nothing yet.
fn builds_listed(app: &mut App, _: &[PathBuf]) {
    let front = app.opened.as_ref().map(|o| o.id.clone());
    if let Some(other) = app.listing.iter().find(|l| Some(&l.id) != front.as_ref()).map(|l| l.id.clone()) {
        app.start_build_on(&other);
    }
    build_on_front_of(app, front.as_ref());
    let Some(job) = app.build.job_open().map(str::to_string) else {
        return;
    };
    for (name, bases) in [
        ("GFP-e1-into-pUC19", "ATGGTAGCTGGGATGTTAGGGCTCAGG"),
        ("GFP-e2-into-pUC19", "GAGAGAGAAGAGAGAAAGAAGAGG"),
        ("GFP-e1-e2-fusion-codon-optimised-into-pUC19", "ATGGTGGCCGGCATGCTGGGCCTGCGG"),
    ] {
        app.run("add_build_line", serde_json::json!({ "job": job.as_str(), "where": "EcoRI..HindIII", "insert": bases, "name": name }));
    }
    app.build.show_job(&job);
}

/// Verify's list with verifications in it: one named too long for the column, holding two maps,
/// one with two alignments under it, its board open; and one with nothing in it yet.
fn verifications_listed(app: &mut App, _: &[PathBuf]) {
    const LONG: &str = "260416 Tn5 plate 3, GFP second round minipreps";
    let Some(root) = app.session.as_ref().map(|s| s.project().root().to_path_buf()) else {
        return;
    };
    // The reads are written beside the project, as they would come off a sequencer.
    let Some(reads) = root.parent().map(|p| p.join("reads")) else {
        return;
    };
    if std::fs::create_dir_all(&reads).is_err() {
        return;
    }
    // Read pairs taken from the open plasmid itself, so they map; the second sample's come from
    // a copy with one base changed, so it is found to differ.
    let Some(bases) = app.opened.as_ref().map(|o| o.construct.sequence.to_ascii_uppercase()) else {
        return;
    };
    let mut changed = bases.clone();
    if let Some(was) = changed.get(1200..1201).map(str::to_string) {
        changed.replace_range(1200..1201, if was == "A" { "G" } else { "A" });
    }
    let read = 150;
    let mut files = Vec::new();
    for (sample, from) in [("pUC19_P001_A1_S1", &bases), ("pUC19_P001_A2_S2", &changed)] {
        let len = from.len();
        let window = |at: usize| -> String { (0..read).filter_map(|i| from.as_bytes().get((at + i) % len).map(|&b| b as char)).collect() };
        let quality = "I".repeat(read);
        let mut pairs = [String::new(), String::new()];
        for (n, at) in (0..len).step_by(40).enumerate() {
            let two = bios_core::seq::revcomp(&window(at + 250));
            pairs[0] += &format!("@M1:1:FC:1:1101:{}:100 1:N:0:ACGT\n{}\n+\n{quality}\n", 1000 + n, window(at));
            pairs[1] += &format!("@M1:1:FC:1:1101:{}:100 2:N:0:ACGT\n{two}\n+\n{quality}\n", 1000 + n);
        }
        for (r, text) in pairs.iter().enumerate() {
            let path = reads.join(format!("{sample}_R{}_001.fastq", r + 1));
            if std::fs::write(&path, text).is_ok() {
                files.push(path.display().to_string());
            }
        }
    }
    app.run("create_verification", serde_json::json!({ "name": LONG }));
    for plasmid in ["pUC19", "pMINI"] {
        app.run("add_verification_map", serde_json::json!({ "folder": LONG, "plasmid": plasmid }));
    }
    app.run("add_reads", serde_json::json!({ "folder": LONG, "files": files }));
    app.run("run_verification", serde_json::json!({ "folder": LONG }));
    app.run("create_verification", serde_json::json!({ "name": "Plate 4" }));
    app.go_to_place(Place::Verify);
    app.verify_open(LONG);
}

/// A build started on the open plasmid, as New build does once it is answered.
fn build_on_front(app: &mut App, _: &[PathBuf]) {
    let front = app.opened.as_ref().map(|o| o.id.clone());
    build_on_front_of(app, front.as_ref());
}

fn build_on_front_of(app: &mut App, front: Option<&bios_project::ConstructId>) {
    app.go_to_place(Place::Build);
    if let Some(front) = front {
        app.start_build_on(front);
    }
}

// ---- from apps/bios/src/oligos.rs
    /// Holds a build's own oligos against the open plasmid, by name and bases.
    ///
    /// This is how the primers that open a parent are shown sitting on it: a plan says what to
    /// order and never where it lands, so where each one sits is asked of the parent's own
    /// sequence, which is the question a binder is. A name already held is left alone, so
    /// pressing the same parent again shows what is there rather than a second copy of it.
    pub(crate) fn hold_oligos(&mut self, oligos: &[(String, String)]) {
        let Some(id) = self.opened.as_ref().map(|o| o.id.clone()) else {
            return;
        };
        for (name, bases) in oligos {
            if self.ed.oligos.binders_of(&id).any(|held| held.name == *name) {
                continue;
            }
            let number = self.ed.oligos.next();
            if let Some(binder) = binder_from_bases(bases, Some(name), number) {
                self.ed.oligos.hold(&id, binder);
            }
        }
    }

// ---- from apps/bios/src/snapshot.rs
use bios_ui::sidebar::Place;

// ---- from apps/bios/src/keys.rs
            let shared = matches!(*command, menus::SHARE | menus::JOIN | menus::SYNC | menus::KEEP_MINE | menus::TAKE_THEIRS | menus::ABOUT);

// ---- from apps/bios/src/tests/shell.rs
            folder_kinds: &app.folder_kinds,
            build_into: None,
            building: app.place == bios_ui::sidebar::Place::Build,

// ---- from crates/bios-ui/src/settings.rs (About's account row and Sign out; Model.account, Outcome::SignOut)
    let Some((name, email)) = model.account else {
        let y = settings_row(ui, left, right, y + 8.0, "Account", "Not signed in");
        note(ui, left, y, "Signing up for news (Help \u{203a} Sign Up for News\u{2026}) signs this computer in.");
        return;
    };
    let y = settings_row(ui, left, right, y + 8.0, "Account", &format!("Signed in as {name} \u{b7} {email}"));
    let words = "Sign out of this computer";
    let w = primitives::text_width(ui, words, theme::sans(theme::TOKENS.text.body)) + 20.0;
    let button = Rect::from_min_size(pos2(right - w, y + 12.0), vec2(w, 28.0));
    let response = ui.interact(button, ui.scope_id().with("settings-sign-out"), Sense::click());
    ui.painter().rect_stroke(button, r(theme::TOKENS.radius.sm), Stroke::new(1.0, theme::TOKENS.color.hairline_strong), StrokeKind::Inside);
    if response.hovered() {
        ui.painter().rect_filled(button, r(theme::TOKENS.radius.sm), theme::alpha(theme::TOKENS.color.ink, 0.04));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    ui.painter().text(button.center(), Align2::CENTER_CENTER, words, theme::sans(theme::TOKENS.text.body), theme::TOKENS.color.ink);
    note(ui, left, y + 12.0 - 4.0, "Only forgets the account here.");
    if response.clicked() {
        out.push(Outcome::SignOut);
    }

// ---- from crates/bios-ui/src/settings.rs
    /// Who this computer is signed in as: name and email address.
    pub account: Option<(&'a str, &'a str)>,

// ---- from crates/bios-ui/src/settings.rs
    /// Sign out of this computer, on About.
    SignOut,

// ---- from apps/bios/src/settings_window.rs
            // An account to sign out of came with the sign-up, parked in extras/: there is none.
            Outcome::SignOut => return,

// ---- from apps/bios/src/settings_window.rs
, account: None };

// ---- from apps/bios/src/prefs.rs (Prefs.news). A settings file an older Bios wrote keeps a `news` key, which is ignored.
    /// What became of the sign-up for news (`signup.rs`). Until it is answered it opens by itself
    /// at each launch; signed up or skipped, only Help > Sign Up for News… brings it back.
    pub news: News,

/// The sign-up for news, as the person left it.
#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum News {
    /// Never answered, or the window closed while it was up.
    #[default]
    Unanswered,
    SignedUp,
    Skipped,
}


