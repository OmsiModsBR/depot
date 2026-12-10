//! The Vehicles page: the library of buses, the chosen one's preview, what is known about it
//! (and whether its files were found), its paints, and the bus to use for the next start from
//! Maps - optional: in the game the ALT menu adds and changes vehicles as always. The catalog
//! is read by the launcher core on a thread of its own, so the window never waits for the disk.

use crate::kit::{self, card, clipped, right, shorten, subheading, text, Status};
use crate::look::*;
use crate::shell::BODY_TOP;
use crate::window::domain::drive::depot_physics_notice;
use omsi_launcher_lib::VehicleInfo;
use omsi_ui::paint::Align;
use omsi_ui::widgets::{matches, ButtonKind, Ui};
use omsi_ui::{Rect, Weight};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

enum Catalog {
    NotStarted,
    Loading(Receiver<Result<Vec<VehicleInfo>, String>>),
    Ready(Rc<Vec<VehicleInfo>>),
    Failed(String),
}

pub struct VehiclesView {
    catalog: Catalog,
    query: String,
    selected: usize,
    /// The paint chosen among the bus's paints; `None` is the bus's own default livery.
    paint: Option<usize>,
    /// A bus (its file) and paint to show once the catalog is there (`select`).
    pending: Option<(String, String)>,
    /// "Use this bus" was clicked (`take_use`).
    used: Option<UseBus>,
    /// The "Use for the next start" card's choices, for the bus `prep_for` (its file): the
    /// depot file (0: automatic, else the bus's list from 1), the fleet number and the plate.
    prep_for: String,
    garage: usize,
    number: usize,
    plate: String,
    /// Those were just chosen afresh for another bus (`fresh_bus`).
    fresh: bool,
    /// The bus and paint the page shows (its file and the paint's name), for the host to draw.
    current: Option<(String, String)>,
    /// What the host drew of that bus for the preview (`set_picture`), and where the preview
    /// was this frame.
    picture: Option<Picture>,
    preview_area: Option<Rect>,
    /// The paint tiles in view this frame, as (bus file, paint name), and the small pictures
    /// the host made for them (`set_paint_thumb`).
    visible_paints: Vec<(String, String)>,
    paint_thumbs: std::collections::HashMap<(String, String), usize>,
    /// The host's drawing of the pictures, and what the buttons asked for (`take_prerender`).
    prerender: PrerenderStatus,
    prerender_asked: Option<PrerenderRequest>,
    /// The manufacturers whose models the library keeps folded away (a search shows all).
    folded: std::collections::HashSet<String>,
    /// The host found no OMSI 2 folder (`set_no_folder`): the page says to choose one.
    no_folder: bool,
    /// The host is reading the content lists itself (`set_host_reading`): the page waits for
    /// its list instead of reading the whole folder a second time at once.
    host_reading: bool,
    /// The host's list the catalog was last taken from (`follow_host`; 0: none yet).
    host_gen: u64,
    /// "Open Setup" was clicked (`take_open_setup`).
    open_setup: bool,
}

/// How the background drawing of the vehicles' pictures stands (the host's, shown beside the
/// page's heading).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PrerenderPhase {
    #[default]
    Idle,
    /// Reading the content again for new vehicles.
    Looking,
    Running,
    /// The last run ended: every picture is made (or could not be).
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PrerenderStatus {
    pub phase: PrerenderPhase,
    pub done: usize,
    pub total: usize,
    pub failed: usize,
}

/// What the button and the cancel button asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrerenderRequest {
    Start,
    Cancel,
}

/// The bus to start with from Maps, as the "Use for the next start" card has it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct UseBus {
    /// The bus's file.
    pub file: String,
    /// The paint's name, empty for the bus's own livery.
    pub paint: String,
    /// The depot file (`None`: chosen as the map and the date say).
    pub hof: Option<String>,
    /// The fleet number from the bus's list (`None`: it has none).
    pub number: Option<String>,
    /// The number plate typed (empty: as the content says).
    pub plate: String,
}

/// The bus's picture in the preview, as the host has it: drawn by a helper process (live) or
/// kept from an earlier time.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// The texture and its width over its height; None while there is none.
    pub texture: Option<(usize, f32)>,
    pub from_cache: bool,
    pub live: bool,
    pub busy: bool,
    /// Why there is none (shown instead of the picture).
    pub error: Option<String>,
}

impl Default for VehiclesView {
    fn default() -> Self {
        VehiclesView {
            catalog: Catalog::NotStarted,
            query: String::new(),
            selected: 0,
            paint: None,
            pending: None,
            used: None,
            prep_for: String::new(),
            garage: 0,
            number: 0,
            plate: String::new(),
            fresh: false,
            current: None,
            picture: None,
            preview_area: None,
            visible_paints: Vec::new(),
            paint_thumbs: Default::default(),
            prerender: PrerenderStatus::default(),
            prerender_asked: None,
            folded: Default::default(),
            no_folder: false,
            host_reading: false,
            host_gen: 0,
            open_setup: false,
        }
    }
}

impl VehiclesView {
    /// Whether no OMSI 2 folder is chosen (the host's check, each frame): the page then asks
    /// for one instead of showing why its list could not be read.
    pub fn set_no_folder(&mut self, none: bool) {
        self.no_folder = none;
    }

    /// Whether the host is reading the content lists now (each frame). Until it is done the
    /// page reads nothing of its own; it reads its list only if the host's came without any
    /// buses (an empty or unreadable folder), as before.
    pub fn set_host_reading(&mut self, reading: bool) {
        self.host_reading = reading;
    }

    /// Whether "Open Setup" was clicked since the last call.
    pub fn take_open_setup(&mut self) -> bool {
        std::mem::take(&mut self.open_setup)
    }

    /// A page showing `list` (screenshots and tests).
    pub fn with_catalog(list: Vec<VehicleInfo>) -> VehiclesView {
        VehiclesView {
            catalog: Catalog::Ready(Rc::new(list)),
            ..Default::default()
        }
    }

    /// The bus and paint shown (file, paint name), once the catalog is read.
    pub fn current(&self) -> Option<&(String, String)> {
        self.current.as_ref()
    }

    /// Where the preview's picture goes this frame (in interface points), once drawn.
    pub fn preview_area(&self) -> Option<Rect> {
        self.preview_area
    }

    /// The paint tiles in view, as (bus file, paint name; empty for the bus's own livery): the
    /// host makes a small picture for each from the picture it kept of that paint.
    pub fn visible_paints(&self) -> &[(String, String)] {
        &self.visible_paints
    }

    /// The small picture (texture) of a bus's paint; None takes it away.
    pub fn set_paint_thumb(&mut self, file: &str, paint: &str, tex: Option<usize>) {
        let key = (file.to_string(), paint.to_string());
        match tex {
            Some(t) => {
                self.paint_thumbs.insert(key, t);
            }
            None => {
                self.paint_thumbs.remove(&key);
            }
        }
    }

    /// How the drawing of the pictures stands, for the page to show.
    pub fn set_prerender(&mut self, s: PrerenderStatus) {
        self.prerender = s;
    }

    /// What the page's button asked for, once.
    pub fn take_prerender(&mut self) -> Option<PrerenderRequest> {
        self.prerender_asked.take()
    }

    /// What the host has to show of `current` (None: the page says the Drive page shows it).
    pub fn set_picture(&mut self, p: Option<Picture>) {
        self.picture = p;
    }

    /// The vehicle chosen in the library, and its paint (`None`: the default livery).
    pub fn chosen(&self) -> (usize, Option<usize>) {
        (self.selected, self.paint)
    }

    /// Take `list` as the catalog (the host's, which it reads again after Setup or an
    /// install). The bus shown stays the one it was when it is still in the list.
    pub fn set_catalog(&mut self, list: Vec<VehicleInfo>) {
        let keep = match &self.catalog {
            Catalog::Ready(old) => old
                .get(self.selected)
                .map(|v| (v.file.clone(), self.paint_name(v))),
            _ => None,
        };
        self.catalog = Catalog::Ready(Rc::new(list));
        if let (Some(keep), None) = (keep, &self.pending) {
            self.pending = Some(keep);
        }
        self.selected = 0;
        self.paint = None;
        self.apply_pending();
    }

    /// Take the host's list `list`, numbered `gen` (it counts every change of the list), when
    /// it is another than the one the page shows: a reading again that found as many buses
    /// but other paints or other buses changes the page too. An empty list leaves the page
    /// as it is (an empty or unreadable folder: the page reads its own, as before).
    pub fn follow_host(&mut self, gen: u64, list: &[VehicleInfo]) {
        if gen == self.host_gen || list.is_empty() {
            return;
        }
        self.host_gen = gen;
        self.set_catalog(list.to_vec());
    }

    /// How many buses the catalog holds, once it is read.
    pub fn catalog_len(&self) -> Option<usize> {
        match &self.catalog {
            Catalog::Ready(list) => Some(list.len()),
            _ => None,
        }
    }

    /// Read the catalog again on the next frame when reading it failed (the OMSI 2 folder
    /// may have been chosen since).
    pub fn retry_if_failed(&mut self) {
        if matches!(self.catalog, Catalog::Failed(_)) {
            self.catalog = Catalog::NotStarted;
        }
    }

    /// The chosen paint's name for `v`, empty for the default livery.
    fn paint_name(&self, v: &VehicleInfo) -> String {
        self.paint
            .and_then(|i| v.paints.get(i))
            .cloned()
            .unwrap_or_default()
    }

    /// Show the bus whose file is `file`, in `paint` (empty: its first), when it is in the
    /// catalog; one not yet read is shown once it is.
    pub fn select(&mut self, file: &str, paint: &str) {
        self.pending = Some((file.to_string(), paint.to_string()));
        // (the card starts over from what the next start uses: edits never applied with
        // "Use for the next start" do not stay on it)
        self.prep_for.clear();
        self.apply_pending();
    }

    fn apply_pending(&mut self) {
        let Catalog::Ready(list) = &self.catalog else {
            return;
        };
        let Some((file, paint)) = self.pending.take() else {
            return;
        };
        if let Some(i) = list.iter().position(|v| v.file.eq_ignore_ascii_case(&file)) {
            self.selected = i;
            self.paint = list[i].paints.iter().position(|p| *p == paint);
            self.query.clear();
        }
    }

    /// The bus "Use this bus" was clicked for, once.
    pub fn take_use(&mut self) -> Option<UseBus> {
        self.used.take()
    }

    /// The bus (its file) the "Use for the next start" card has just started over for, once:
    /// when it is the one the next start uses, the host fills the card in with `prepare`.
    pub fn fresh_bus(&mut self) -> Option<String> {
        std::mem::take(&mut self.fresh).then(|| self.prep_for.clone())
    }

    /// Fill the "Use for the next start" card with what the next start uses, when it is the
    /// bus shown: its depot file (None: automatic), fleet number and plate.
    pub fn prepare(&mut self, file: &str, hof: Option<&str>, number: &str, plate: &str) {
        let Catalog::Ready(list) = &self.catalog else {
            return;
        };
        let Some(v) = list
            .get(self.selected)
            .filter(|v| v.file.eq_ignore_ascii_case(file))
        else {
            return;
        };
        self.garage = hof
            .and_then(|h| v.hofs.iter().position(|x| x.eq_ignore_ascii_case(h)))
            .map(|i| i + 1)
            .unwrap_or(0);
        self.number = v.numbers.iter().position(|(n, _)| n == number).unwrap_or(0);
        self.plate = plate.to_string();
        self.prep_for = v.file.clone();
    }

    /// Start reading the catalog if that has not begun (and the host is not reading it).
    pub fn load(&mut self) {
        if self.host_reading || !matches!(self.catalog, Catalog::NotStarted) {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = omsi_launcher_lib::list_vehicles().map_err(|e| format!("{e:#}"));
            let _ = tx.send(r);
        });
        self.catalog = Catalog::Loading(rx);
    }

    /// Take the catalog in when the thread has finished.
    pub fn poll(&mut self) {
        if let Catalog::Loading(rx) = &self.catalog {
            match rx.try_recv() {
                Ok(Ok(list)) => self.catalog = Catalog::Ready(Rc::new(list)),
                Ok(Err(e)) => self.catalog = Catalog::Failed(e),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.catalog = Catalog::Failed("the catalog reader stopped".into())
                }
            }
        }
    }

    /// Whether the page still waits for something (the window keeps drawing).
    pub fn busy(&self) -> bool {
        matches!(self.catalog, Catalog::Loading(_))
    }

    /// Indices of the vehicles the search shows, by manufacturer and then model (the order
    /// the library lists them in, under a heading for each manufacturer).
    fn shown(&self, list: &[VehicleInfo]) -> Vec<usize> {
        let mut out: Vec<usize> = (0..list.len())
            .filter(|&i| {
                let v = &list[i];
                self.query.trim().is_empty()
                    || matches(
                        &format!("{} {} {}", v.name, v.manufacturer, v.type_name),
                        &self.query,
                    )
            })
            .collect();
        out.sort_by(|&a, &b| {
            let (a, b) = (&list[a], &list[b]);
            natural_cmp(&maker_key(a), &maker_key(b))
                .then_with(|| natural_cmp(&model_label(a), &model_label(b)))
                .then_with(|| a.file.cmp(&b.file))
        });
        out
    }

    /// The Vehicles page in the body area `body` (the sidebar is outside it).
    pub fn draw(&mut self, ui: &mut Ui, body: Rect) {
        self.load();
        self.poll();
        let list = match &self.catalog {
            Catalog::Ready(l) => Rc::clone(l),
            Catalog::Failed(e) => {
                // (no folder chosen yet - the first run - is no error: the page says what to
                // do, with the way to Setup)
                let r = Rect::new(body.x, body.y + BODY_TOP, body.w, 300.0);
                let e = e.clone();
                let open = if self.no_folder {
                    kit::empty_state(
                        ui,
                        "vehicles:open-setup",
                        r,
                        "Vehicle library",
                        "o-folder",
                        "No OMSI 2 folder chosen yet",
                        &["Choose the folder of your original OMSI 2 in Setup to see its vehicles here."],
                        "Open Setup",
                    )
                } else {
                    kit::empty_state(
                        ui,
                        "vehicles:open-setup",
                        r,
                        "Vehicles could not be listed",
                        "warning",
                        "Vehicles could not be listed",
                        &[&e, "Check the original installation in Setup."],
                        "Open Setup",
                    )
                };
                self.open_setup |= open;
                return;
            }
            _ => {
                let r = Rect::new(body.x, body.y + BODY_TOP, body.w, 90.0);
                card(ui, r, "Vehicle library", None);
                clipped(
                    ui,
                    "Reading the vehicles\u{2026}",
                    r.x + 19.0,
                    r.y + 62.0,
                    r.w - 38.0,
                    14.0,
                    Weight::Regular,
                    MUTED,
                );
                return;
            }
        };
        self.apply_pending();
        let shown = self.shown(&list);
        if !shown.is_empty() && !shown.contains(&self.selected) {
            self.selected = shown[0];
            self.paint = None;
        }
        // (three columns over two rows: the library, the preview and the details above; the
        // paints under the first two, the bus for the next start under the details)
        let top = body.y + BODY_TOP;
        let rows_h = (body.h - BODY_TOP - 24.0).max(420.0);
        let lower_h = 222.0_f32.min(rows_h * 0.45);
        let upper_h = rows_h - lower_h - 14.0;
        let lib = Rect::new(body.x, top, kit::fit(330.0, body.w), upper_h);
        let side_w = kit::fit(340.0, body.w);
        let details = Rect::new(body.right() - side_w, top, side_w, upper_h);
        let preview = Rect::new(
            lib.right() + 14.0,
            top,
            details.x - lib.right() - 28.0,
            upper_h,
        );
        self.prerender_bar(ui, body);
        self.library(ui, lib, &list, &shown);
        let chosen = kit::chosen(&list, &shown, self.selected);
        self.current = chosen.map(|v| (v.file.clone(), self.paint_name(v)));
        if let Some(v) = chosen.filter(|v| !v.file.eq_ignore_ascii_case(&self.prep_for)) {
            // (another bus: its own depot files and numbers, chosen afresh)
            self.prep_for = v.file.clone();
            (self.garage, self.number) = (0, 0);
            self.plate.clear();
            self.fresh = true;
        }
        self.preview(ui, preview);
        self.details(ui, details, chosen);
        let y2 = top + upper_h + 14.0;
        let paints = Rect::new(body.x, y2, preview.right() - body.x, lower_h);
        let next = Rect::new(details.x, y2, side_w, lower_h);
        self.paints(ui, paints, chosen);
        self.next_start(ui, next, chosen);
    }

    /// The button that looks for new vehicles and draws the pictures still missing, or while
    /// that runs how far it is, with Cancel, at the right of the page's heading.
    fn prerender_bar(&mut self, ui: &mut Ui, body: Rect) {
        let st = self.prerender;
        let y = body.y + 56.0;
        let right_edge = body.right();
        let cancel = |ui: &mut Ui, x_right: f32, asked: &mut Option<PrerenderRequest>| {
            let label = omsi_ui::tr("Cancel");
            let w = ui.width(&label, 13.0 * TEXT_SCALE, Weight::Medium) + 36.0;
            let r = Rect::new(x_right - w, y, w, 34.0);
            if ui.button(
                "vehicles:prerender-cancel",
                r,
                "Cancel",
                None,
                ButtonKind::Normal,
            ) {
                *asked = Some(PrerenderRequest::Cancel);
            }
            r.x
        };
        match st.phase {
            PrerenderPhase::Idle | PrerenderPhase::Done => {
                let label = "Detect new vehicles and pre-render images";
                let w = ui.width(&omsi_ui::tr(label), 13.0 * TEXT_SCALE, Weight::Medium) + 44.0;
                let r = Rect::new(right_edge - w, y, w, 34.0);
                if st.phase == PrerenderPhase::Done {
                    let note = omsi_ui::tr("All vehicle pictures are ready");
                    right(
                        ui,
                        &note,
                        r.x - 14.0,
                        y + 17.0,
                        12.5,
                        Weight::Regular,
                        MUTED,
                    );
                }
                if ui.button("vehicles:prerender", r, label, None, ButtonKind::Normal) {
                    self.prerender_asked = Some(PrerenderRequest::Start);
                }
                ui.tooltip(
                    r,
                    "Reads the content again for new vehicles and draws the pictures that are missing. The pictures already made are kept.",
                );
            }
            PrerenderPhase::Looking | PrerenderPhase::Running => {
                let x = cancel(ui, right_edge, &mut self.prerender_asked);
                let text_s = if st.phase == PrerenderPhase::Looking {
                    omsi_ui::tr("Looking for new vehicles\u{2026}").into_owned()
                } else {
                    omsi_ui::tr("Pre-rendering %{done} of %{total}")
                        .replace("%{done}", &st.done.to_string())
                        .replace("%{total}", &st.total.to_string())
                };
                right(
                    ui,
                    &text_s,
                    x - 14.0,
                    y + 10.0,
                    12.5,
                    Weight::Regular,
                    MUTED,
                );
                let bar = Rect::new(x - 14.0 - 220.0, y + 22.0, 220.0, 4.0);
                let frac = if st.total > 0 {
                    st.done as f32 / st.total as f32
                } else {
                    0.0
                };
                ui.progress(bar, frac, st.phase == PrerenderPhase::Looking);
            }
        }
    }

    fn library(&mut self, ui: &mut Ui, r: Rect, list: &[VehicleInfo], shown: &[usize]) {
        card(
            ui,
            r,
            "Vehicle library",
            Some(
                &omsi_ui::tr("%{shown} of %{total}")
                    .replace("%{shown}", &shown.len().to_string())
                    .replace("%{total}", &list.len().to_string()),
            ),
        );
        let search = Rect::new(r.x + 15.0, r.y + 44.0, r.w - 30.0, 36.0);
        ui.text_input(
            "vehicles:search",
            search,
            &mut self.query,
            "Search vehicles...",
            Some("o-search"),
        );
        let area = Rect::new(r.x + 8.0, r.y + 92.0, r.w - 16.0, r.h - 100.0);
        let mut picked = None;
        let selected = self.selected;
        let searching = !self.query.trim().is_empty();
        let folded = &mut self.folded;
        let mut toggled = None;
        ui.scroll_area("vehicles:list", area, &mut |ui, view| {
            let mut y = view.y;
            let mut group = String::new();
            for &i in shown {
                let v = &list[i];
                // (a heading over the first model of each manufacturer, with how many it has)
                let key = maker_key(v);
                if key != group {
                    let head = Rect::new(view.x, y, view.w - 8.0, GROUP_H);
                    // (a click on the heading folds the manufacturer's models away or back)
                    let is_folded = !searching && folded.contains(&key);
                    if ui.row(&format!("vehicles:group:{key}"), head, false) {
                        toggled = Some(key.clone());
                    }
                    if ui.rect_visible(head) {
                        ui.icon(
                            if is_folded {
                                "chevron_right"
                            } else {
                                "expand_more"
                            },
                            glam::Vec2::new(head.x + 20.0, head.y + GROUP_H - 15.0),
                            16.0,
                            MUTED,
                        );
                        let n = shown
                            .iter()
                            .filter(|&&j| maker_key(&list[j]) == key)
                            .count();
                        let name = maker_label(v);
                        right(
                            ui,
                            &n.to_string(),
                            head.right() - 16.0,
                            head.y + GROUP_H - 12.0,
                            12.0,
                            Weight::Regular,
                            MUTED,
                        );
                        clipped(
                            ui,
                            &omsi_ui::tr(&name).to_uppercase(),
                            head.x + 36.0,
                            head.y + GROUP_H - 12.0,
                            head.w - 76.0,
                            11.5,
                            Weight::Bold,
                            MUTED,
                        );
                        ui.p().rect(
                            Rect::new(head.x + 12.0, head.bottom() - 2.0, head.w - 24.0, 1.0),
                            LINE,
                        );
                    }
                    y += GROUP_H;
                    group = key;
                }
                if !searching && folded.contains(&group) {
                    continue;
                }
                // (the name alone, on a second line when it is long - the row grows for it -
                // so it is read whole; whether it is original content, a mod or needs a pack
                // is on the dot of the details card)
                let name = model_label(v);
                let (px, lh) = (LIB_PX * TEXT_SCALE, LIB_LH);
                // (a bus that runs Project Depot Physics when driven says so beside its name)
                let physics = depot_physics_notice(v.depot_physics)
                    .map(|(badge, notice)| (omsi_ui::tr(badge), notice));
                let badge_w = physics.as_ref().map_or(0.0, |(badge, _)| {
                    ui.width(badge, BADGE_PX * TEXT_SCALE, Weight::Bold) + 12.0
                });
                let name_w = view.w - 8.0 - 40.0 - badge_w;
                let lines = ui.lines_as_is(&name, name_w, px, Weight::Bold, 2).0.len();
                let row_h = ROW_H + LIB_LH * (lines as f32 - 1.0);
                let row = Rect::new(view.x, y, view.w - 8.0, row_h);
                if ui.row(&format!("vehicles:row:{i}"), row, i == selected) {
                    picked = Some(i);
                }
                if ui.rect_visible(row) {
                    let first = row.center().y - lh * (lines as f32 - 1.0) * 0.5;
                    ui.text_lines_as_is(
                        &name,
                        row.x + 16.0,
                        first,
                        name_w,
                        px,
                        Weight::Bold,
                        FG,
                        2,
                        lh,
                    );
                    if let Some((badge, notice)) = &physics {
                        let x = row.right() - 32.0;
                        right(ui, badge, x, row.center().y, BADGE_PX, Weight::Bold, OK);
                        let tip = Rect::new(x - badge_w, row.y, badge_w, row.h);
                        ui.tooltip(tip, &omsi_ui::tr(notice));
                    }
                    ui.icon(
                        "o-chevron",
                        glam::Vec2::new(row.right() - 16.0, row.center().y),
                        14.0,
                        MUTED,
                    );
                }
                y += row_h;
            }
            y - view.y
        });
        if let Some(k) = toggled {
            if !self.folded.remove(&k) {
                self.folded.insert(k);
            }
        }
        if let Some(i) = picked {
            self.selected = i;
            self.paint = None;
        }
    }

    fn preview(&mut self, ui: &mut Ui, r: Rect) {
        let pic = self.picture.clone();
        let note = pic
            .as_ref()
            .filter(|p| p.texture.is_some() && p.from_cache)
            .map(|_| "image from cache \u{b7} live view while this page is open");
        card(ui, r, "Preview", note);
        let inner = Rect::new(r.x + 1.0, r.y + 44.0, r.w - 2.0, r.h - 45.0);
        self.preview_area = Some(inner);
        ui.p().rect(inner, PANEL_2);
        let Some(pic) = pic else {
            ui.text_in(
                "Choose a map on Maps: the bus is shown in its light.",
                inner.inset(24.0),
                14.0 * TEXT_SCALE,
                Weight::Regular,
                MUTED,
                Align::Center,
            );
            return;
        };
        match pic.texture {
            Some((tex, aspect)) => ui.image_cover(inner, tex, aspect, 1.0),
            None => {
                let t = if pic.error.is_some() {
                    "No preview"
                } else {
                    "Loading\u{2026}"
                };
                ui.text_in(
                    t,
                    inner.inset(24.0),
                    14.0 * TEXT_SCALE,
                    Weight::Regular,
                    MUTED,
                    Align::Center,
                );
            }
        }
        if pic.live {
            // (as the concept: a green dot and the words, top right over the picture)
            let t = "preview helper: running";
            let w = ui.width(t, 12.0 * TEXT_SCALE, Weight::Regular);
            let x = inner.right() - 14.0 - w;
            ui.p()
                .circle(glam::Vec2::new(x - 9.0, inner.y + 18.0), 4.0, OK);
            // (`text` scales the size itself)
            text(ui, t, x, inner.y + 18.0, 12.0, Weight::Regular, OK);
        }
        if pic.busy && pic.texture.is_some() {
            let c = glam::Vec2::new(inner.x + 18.0, inner.y + 18.0);
            let a = ui.time * 5.0;
            ui.p().arc(c, 6.0, 8.0, a, a + 4.2, MUTED);
        }
    }

    fn details(&mut self, ui: &mut Ui, r: Rect, v: Option<&VehicleInfo>) {
        card(ui, r, "Vehicle details", None);
        let Some(v) = v else {
            clipped(
                ui,
                "No vehicle matches the search.",
                r.x + 19.0,
                r.y + 62.0,
                r.w - 38.0,
                14.0,
                Weight::Regular,
                MUTED,
            );
            return;
        };
        // (whether its files were found: the worst of them, all of them under the mouse)
        let files = file_status(v);
        let worst = if files.iter().any(|f| f.1 == Status::Missing) {
            (Status::Missing, "Files missing")
        } else if files.iter().any(|f| f.1 == Status::Warning) {
            (Status::Warning, "Check files")
        } else {
            (Status::Found, "Files found")
        };
        // (a small dot in the status's colour at the right, so the model's name has the room;
        // the words and every file are under the mouse)
        let badge = Rect::new(r.right() - 17.0 - 20.0, r.y + 60.0, 20.0, 20.0);
        let dot = glam::Vec2::new(badge.x + badge.w / 2.0, badge.y + badge.h / 2.0);
        ui.p().circle(dot, 7.0, worst.0.color().alpha(0.25));
        ui.p().circle(dot, 4.5, worst.0.color());
        // (the library rows no longer say whether it is original content or a mod: the dot
        // does, first line of its tooltip)
        let tip: Vec<String> = [
            omsi_ui::tr(vehicle_status(v).1).into_owned(),
            omsi_ui::tr(worst.1).into_owned(),
        ]
        .into_iter()
        .chain(
            files
                .iter()
                .map(|(label, _, note)| format!("{label}: {note}")),
        )
        .collect();
        ui.tooltip(badge, &tip.join("\n"));
        // (the model in bold - on two lines when it is long, the card moving down for it - the
        // maker under it; the whole name, the folder and the file are under the mouse)
        let name = model_label(v);
        let name_w = badge.x - 12.0 - (r.x + 19.0);
        let lines = ui.text_lines_as_is(
            &name,
            r.x + 19.0,
            r.y + 62.0,
            name_w,
            16.0 * TEXT_SCALE,
            Weight::Bold,
            FG,
            2,
            TITLE_LH,
        );
        let more = TITLE_LH * (lines as f32 - 1.0);
        let title = Rect::new(r.x + 19.0, r.y + 46.0, name_w, 50.0 + more);
        clipped(
            ui,
            &omsi_ui::tr(&maker_label(v)),
            r.x + 19.0,
            r.y + 84.0 + more,
            name_w,
            12.5,
            Weight::Regular,
            MUTED,
        );
        let whole = if name == v.name {
            String::new()
        } else {
            format!("{name}\n")
        };
        ui.tooltip(
            title,
            &format!(
                "{whole}{}\n{}\n{}",
                v.name,
                v.folder,
                v.file.rsplit('/').next().unwrap_or("")
            ),
        );
        // (a bus that borrows from a pack that is not installed says so before anything else)
        let mut top = r.y + 104.0 + more;
        if !v.missing_packs.is_empty() {
            top = detail_rows(
                ui,
                r.x,
                r.w,
                top,
                &[("Missing packs", v.missing_packs.join(", "))],
            );
        }
        // (a bus that runs Project Depot Physics when driven, whatever the setting says)
        if let Some((_, notice)) = depot_physics_notice(v.depot_physics) {
            let row = Rect::new(r.x, top, r.w, ROW);
            top = detail_rows(
                ui,
                r.x,
                r.w,
                top,
                &[("Physics", omsi_ui::tr("Project Depot Physics").into_owned())],
            );
            ui.tooltip(row, &omsi_ui::tr(notice));
        }
        // the author's description is what the card is for: the rest of it, whole, scrolling
        let desc = v.description.trim();
        let desc = if desc.is_empty() {
            "The author wrote no description.".to_string()
        } else {
            desc.to_string()
        };
        ui.p().rect(Rect::new(r.x + 1.0, top, r.w - 2.0, 1.0), LINE);
        subheading(
            ui,
            Rect::new(r.x + 18.0, top + 16.0, r.w - 36.0, 20.0),
            "Author's description",
        );
        let box_ = Rect::new(r.x + 15.0, top + 40.0, r.w - 30.0, r.bottom() - top - 48.0);
        let id = format!("vehicles:about:{}", v.file);
        ui.scroll_area(&id, box_, &mut |ui, view| {
            let h = ui.paragraph(
                &desc,
                glam::Vec2::new(view.x + 4.0, view.y + 6.0),
                view.w - 18.0,
                13.0 * TEXT_SCALE,
                Weight::Regular,
                FG,
            );
            h + 20.0
        });
    }

    fn paints(&mut self, ui: &mut Ui, r: Rect, v: Option<&VehicleInfo>) {
        // the bus's own livery and its repaints, as the chips show them
        let n = v.map(|v| v.paints.len() + 1).unwrap_or(0);
        card(
            ui,
            r,
            "Paints",
            Some(&omsi_ui::tr("%{n} found").replace("%{n}", &n.to_string())),
        );
        self.visible_paints.clear();
        let Some(v) = v else { return };
        let area = Rect::new(r.x + 12.0, r.y + 44.0, r.w - 24.0, r.h - 52.0);
        let mut picked = None;
        let chosen = self.paint;
        let mut seen = Vec::new();
        let thumbs = &self.paint_thumbs;
        ui.scroll_area("vehicles:paints", area, &mut |ui, view| {
            let (mut x, mut y) = (view.x + 2.0, view.y + 2.0);
            let tiles = std::iter::once((None, default_livery(v).to_string())).chain(
                v.paints
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (Some(i), p.clone())),
            );
            for (i, label) in tiles {
                if x + TILE_W > view.right() - 6.0 && x > view.x + 2.0 {
                    x = view.x + 2.0;
                    y += TILE_H + 10.0;
                }
                let tile = Rect::new(x, y, TILE_W, TILE_H);
                x += TILE_W + 10.0;
                if !ui.rect_visible(tile) {
                    continue;
                }
                let paint = i.and_then(|i| v.paints.get(i)).cloned().unwrap_or_default();
                let id = match i {
                    Some(i) => format!("vehicles:paint:{i}"),
                    None => "vehicles:paint:default".to_string(),
                };
                if ui.row(&id, tile, i == chosen) {
                    picked = Some(i);
                }
                // (the picture the preview kept of this paint, or an empty frame with its initial
                // until the paint has been looked at)
                let pic = Rect::new(tile.x + 4.0, tile.y + 4.0, TILE_W - 8.0, THUMB_H);
                match thumbs.get(&(v.file.clone(), paint.clone())) {
                    Some(&tex) => ui.image(pic, tex, 4.0),
                    None => {
                        ui.p().rounded(pic, 4.0, PANEL_2);
                        let initial: String = label.chars().next().into_iter().collect();
                        ui.text_in(
                            &initial.to_uppercase(),
                            pic,
                            22.0 * TEXT_SCALE,
                            Weight::Bold,
                            MUTED.alpha(0.5),
                            Align::Center,
                        );
                    }
                }
                clipped(
                    ui,
                    &label,
                    tile.x + 8.0,
                    pic.bottom() + 17.0,
                    TILE_W - 16.0,
                    12.5,
                    Weight::Medium,
                    if i == chosen { FG } else { MUTED },
                );
                ui.tooltip(tile, &label);
                seen.push((v.file.clone(), paint));
            }
            y + TILE_H + 8.0 - view.y
        });
        self.visible_paints = seen;
        if let Some(i) = picked {
            self.paint = i;
        }
    }

    /// The bus to start with from Maps: its paint, depot file, fleet number and plate, and
    /// "Use this bus". Optional: in the game the ALT menu adds and changes vehicles as always.
    fn next_start(&mut self, ui: &mut Ui, r: Rect, v: Option<&VehicleInfo>) {
        card(ui, r, "Use for the next start", None);
        let Some(v) = v else { return };
        let gap = 10.0;
        let col = (r.w - 34.0 - gap) / 2.0;
        let (x1, x2) = (r.x + 17.0, r.x + 17.0 + col + gap);
        let mut y = r.y + 50.0;
        field_label(ui, "Paint", Some(v.paints.len() + 1), x1, y, col);
        field_label(ui, "Garage", Some(v.hofs.len()), x2, y, col);
        y += 10.0;
        let paints: Vec<String> = std::iter::once(default_livery(v).to_string())
            .chain(v.paints.iter().cloned())
            .collect();
        let mut paint = self.paint.map(|i| i + 1).unwrap_or(0);
        if ui.select(
            "vehicles:next-paint",
            Rect::new(x1, y, col, 30.0),
            &mut paint,
            &paints,
        ) {
            self.paint = paint.checked_sub(1);
        }
        let garages: Vec<String> = std::iter::once("Automatic".to_string())
            .chain(v.hofs.iter().cloned())
            .collect();
        ui.select(
            "vehicles:next-garage",
            Rect::new(x2, y, col, 30.0),
            &mut self.garage,
            &garages,
        );
        y += 46.0;
        field_label(
            ui,
            "Fleet number",
            Some(v.numbers.len()).filter(|&n| n > 0),
            x1,
            y,
            col,
        );
        field_label(ui, "Plate", None, x2, y, col);
        y += 10.0;
        let numbers: Vec<String> = if v.numbers.is_empty() {
            vec!["None listed".to_string()]
        } else {
            v.numbers.iter().map(|(n, _)| n.clone()).collect()
        };
        ui.select(
            "vehicles:next-number",
            Rect::new(x1, y, col, 30.0),
            &mut self.number,
            &numbers,
        );
        // (the plate the number comes with, unless one is typed)
        let shown_plate = v
            .numbers
            .get(self.number)
            .map(|(_, p)| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "Automatic".to_string());
        ui.text_input(
            "vehicles:next-plate",
            Rect::new(x2, y, col, 30.0),
            &mut self.plate,
            &shown_plate,
            None,
        );
        let b = Rect::new(r.x + 17.0, y + 42.0, r.w - 34.0, 32.0);
        let note_y = b.bottom() + 18.0;
        if ui.button("vehicles:use", b, "Use this bus", None, ButtonKind::Primary) {
            self.used = Some(UseBus {
                file: v.file.clone(),
                paint: self.paint_name(v),
                hof: self
                    .garage
                    .checked_sub(1)
                    .and_then(|i| v.hofs.get(i))
                    .cloned(),
                number: v.numbers.get(self.number).map(|(n, _)| n.clone()),
                plate: self.plate.trim().to_string(),
            });
        }
        clipped(
            ui,
            "Optional. The ALT menu works as always.",
            r.x + 17.0,
            note_y,
            r.w - 34.0,
            12.0,
            Weight::Regular,
            MUTED,
        );
    }
}

/// The label over a field of `col` points at `x`, and in its corner how many the list has
/// (`count`). The label is cut, with its whole text under the mouse, to leave the count its
/// room; when the label would be left too short the count is not drawn (a long translation on
/// the narrowest window), so the two never overlap.
fn field_label(ui: &mut Ui, label: &str, count: Option<usize>, x: f32, y: f32, col: f32) {
    let px = 12.0 * TEXT_SCALE;
    let shown = count.map(|n| omsi_ui::tr("%{n} found").replace("%{n}", &n.to_string()));
    let mut room = col;
    if let Some(s) = &shown {
        let cw = ui.width(s, px, Weight::Regular);
        let left = col - cw - 10.0;
        // (under about eight characters of the label there is no point in keeping the count)
        if left >= 8.0 * px * 0.55 {
            room = left;
            right(ui, s, x + col, y, 12.0, Weight::Regular, MUTED);
        }
    }
    let name = omsi_ui::tr(label);
    clipped(ui, &name, x, y, room, 12.0, Weight::Regular, MUTED);
    if ui.width(&name, px, Weight::Regular) > room {
        ui.tooltip(Rect::new(x, y - px, room, px * 2.0), &name);
    }
}

/// The name of a bus's own livery (no repaint), as the Drive page names it.
fn default_livery(v: &VehicleInfo) -> &str {
    match v.default_paint.trim() {
        "" => "Default paint",
        name => name,
    }
}

/// The status line of a library row.
fn vehicle_status(v: &VehicleInfo) -> (Status, &'static str) {
    if !v.missing_packs.is_empty() {
        (Status::Warning, "Needs a missing pack")
    } else if v.installed {
        (Status::Found, "Installed mod")
    } else {
        (Status::Found, "Original content")
    }
}

/// What the catalog tells of a vehicle's files. Scripts, textures and sounds are not opened
/// by the catalog, so they are `Unverified`, never "found".
fn file_status(v: &VehicleInfo) -> Vec<(&'static str, Status, String)> {
    let mut rows = vec![(
        "Vehicle file",
        if v.file.is_empty() {
            Status::Missing
        } else {
            Status::Found
        },
        v.file.rsplit('/').next().unwrap_or("").to_string(),
    )];
    // (a bus without repaints still has its own livery: nothing is missing then)
    rows.push(if v.paints.is_empty() {
        ("Repaints", Status::Found, "none".into())
    } else {
        (
            "Repaints",
            Status::Found,
            omsi_ui::tr("%{n} found").replace("%{n}", &v.paints.len().to_string()),
        )
    });
    rows.push(if v.hofs.is_empty() {
        (
            "Depot files",
            Status::Warning,
            "not found next to bus".into(),
        )
    } else {
        (
            "Depot files",
            Status::Found,
            omsi_ui::tr("%{n} found").replace("%{n}", &v.hofs.len().to_string()),
        )
    });
    rows.push(if v.missing_packs.is_empty() {
        ("Vehicle packs", Status::Found, "none missing".into())
    } else {
        (
            "Vehicle packs",
            Status::Warning,
            shorten(&v.missing_packs.join(", "), 24),
        )
    });
    rows.push(("Other files", Status::Unverified, "not checked yet".into()));
    rows
}

/// A detail row's height.
const ROW: f32 = 29.0;
/// A library row's height (one whose name takes one line) and a manufacturer heading's.
const ROW_H: f32 = 44.0;
const GROUP_H: f32 = 36.0;
/// The size of a name in the library, and the step between its two lines when it needs them.
const LIB_PX: f32 = 13.5;
/// The size of the DEPOT PHYSICS badge of a library row.
const BADGE_PX: f32 = 10.5;
const LIB_LH: f32 = 18.0;
/// The step between the two lines of a long model name over the details card.
const TITLE_LH: f32 = 22.0;
/// A paint tile's size, and the picture in it (the shape of the small pictures the host makes).
const TILE_W: f32 = 148.0;
const THUMB_H: f32 = 84.0;
const TILE_H: f32 = THUMB_H + 8.0 + 30.0;

/// The manufacturer a bus is listed under, to group by (case and spaces do not matter).
fn maker_key(v: &VehicleInfo) -> String {
    omsi_launcher_lib::display_bus_name(&v.manufacturer).to_lowercase()
}

/// The manufacturer's name as the library shows it.
fn maker_label(v: &VehicleInfo) -> String {
    match omsi_launcher_lib::display_bus_name(&v.manufacturer) {
        m if m.is_empty() => "Unknown manufacturer".to_string(),
        m => m,
    }
}

/// The model's name (its type, as the bus file gives it; the full name when there is none).
fn model_label(v: &VehicleInfo) -> String {
    match omsi_launcher_lib::display_bus_name(&v.type_name) {
        t if t.is_empty() => omsi_launcher_lib::display_bus_name(&v.name),
        t => t,
    }
}

/// Order by text with numbers by value, ignoring case ("Citaro 2" before "Citaro 10").
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let num = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut n: u128 = 0;
                    while let Some(d) = it.peek().and_then(|c| c.to_digit(10)) {
                        n = n.saturating_mul(10).saturating_add(d as u128);
                        it.next();
                    }
                    n
                };
                let o = num(&mut a).cmp(&num(&mut b));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The detail rows (name and value, a line above each) of a card at `x` `w` wide, the first
/// line at `y`; returns where the last row ends.
fn detail_rows(ui: &mut Ui, x: f32, w: f32, y: f32, rows: &[(&str, String)]) -> f32 {
    let mut y = y;
    for (k, val) in rows {
        ui.p().rect(Rect::new(x + 1.0, y, w - 2.0, 1.0), LINE);
        text(ui, k, x + 19.0, y + 20.0, 12.5, Weight::Regular, MUTED);
        clipped(
            ui,
            val,
            x + 140.0,
            y + 20.0,
            w - 160.0,
            12.5,
            Weight::Regular,
            FG,
        );
        y += ROW;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn a_missing_pack_is_a_warning_and_the_catalog_never_claims_the_rest() {
        let list = sample::vehicles();
        let rows = file_status(&list[2]);
        let packs = rows.iter().find(|r| r.0 == "Vehicle packs").unwrap();
        assert_eq!(packs.1, Status::Warning);
        let depots = rows.iter().find(|r| r.0 == "Depot files").unwrap();
        assert_eq!(depots.1, Status::Warning);
        let rest = rows.last().unwrap();
        assert_eq!(rest.1, Status::Unverified);
        assert_eq!(vehicle_status(&list[2]).0, Status::Warning);
        assert_eq!(vehicle_status(&list[1]).1, "Installed mod");
        assert_eq!(vehicle_status(&list[0]).1, "Original content");
    }

    #[test]
    fn the_search_keeps_the_vehicles_that_match() {
        let list = sample::vehicles();
        let mut v = VehiclesView::with_catalog(list.clone());
        // (by manufacturer, then model: the articulated bus before the city bus of its maker)
        assert_eq!(v.shown(&list), vec![0, 2, 1]);
        v.query = "articulated".into();
        assert_eq!(v.shown(&list), vec![2]);
        v.query = "no such bus".into();
        assert!(v.shown(&list).is_empty());
        // and then no vehicle is chosen, not the first one
        let shown = v.shown(&list);
        assert!(kit::chosen(&list, &shown, v.selected).is_none());
    }

    #[test]
    fn the_library_groups_by_maker_and_orders_models_naturally() {
        let mut list = sample::vehicles();
        list[0].manufacturer = "Zeta".into();
        list[1].manufacturer = "alpha ".into();
        list[2].manufacturer = "Alpha".into();
        list[1].type_name = "Citaro 10".into();
        list[2].type_name = "Citaro 2".into();
        let v = VehiclesView::with_catalog(list.clone());
        // one group for "alpha " and "Alpha", then the other maker; Citaro 2 before Citaro 10
        assert_eq!(v.shown(&list), vec![2, 1, 0]);
        assert_eq!(maker_key(&list[1]), maker_key(&list[2]));
        list[0].manufacturer = " ".into();
        assert_eq!(maker_label(&list[0]), "Unknown manufacturer");
        list[0].type_name.clear();
        assert_eq!(model_label(&list[0]), "Example bus A");
    }

    #[test]
    fn natural_order_reads_numbers_by_value() {
        use std::cmp::Ordering::*;
        assert_eq!(natural_cmp("Citaro 2", "citaro 10"), Less);
        assert_eq!(natural_cmp("a", "A"), Equal);
        assert_eq!(natural_cmp("a1", "a"), Greater);
    }

    #[test]
    fn a_long_description_is_kept_whole() {
        let list = sample::vehicles();
        assert!(list[0].description.chars().count() > 2000);
    }

    #[test]
    fn a_long_label_never_overlaps_the_count_beside_it() {
        // (the label is drawn in the room the count leaves it, however long its translation)
        let mut shell = crate::Shell::new(crate::Page::Vehicles);
        shell.vehicles = VehiclesView::with_catalog(sample::vehicles());
        let mut ui = Ui::new();
        for _ in 0..2 {
            ui.begin(glam::Vec2::new(1280.0, 720.0), 1.0, 0.016);
            shell.draw(&mut ui);
            ui.finish();
        }
        // a very narrow field: the count gives way to the label
        ui.begin(glam::Vec2::new(1280.0, 720.0), 1.0, 0.016);
        field_label(
            &mut ui,
            "Fleet number with a very long name",
            Some(15),
            10.0,
            40.0,
            60.0,
        );
        field_label(&mut ui, "Fleet number", Some(15), 10.0, 80.0, 220.0);
        ui.finish();
    }
}
