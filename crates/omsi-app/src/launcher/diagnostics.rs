//! The Diagnostics page: what to look at, or send along, when something goes wrong - this
//! build, the OMSI 2 folder and whether its essential files are there, the game's log
//! (`omsi_launcher_ui::window::diagnostics_overview`), a check of a map or a vehicle
//! (`window::integrity_check`), a map's AI traffic (`window::ai_traffic_tab`) and, in
//! developer mode, the run records (`window::developer_tab`). Its tabs are drawn here, and
//! the preview of a vehicle the AI traffic tab shows.

use super::{Launcher, Page};
use omsi_launcher_ui::window;
use omsi_ui::Rect;

/// A tab of the Diagnostics page, in the order of its tab bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiagTab {
    #[default]
    Overview,
    Integrity,
    AiTraffic,
    /// The run records of developer mode, listed only in that mode.
    Developer,
}

impl DiagTab {
    /// Every tab, in the order of the bar.
    pub const ALL: [DiagTab; 4] = [
        DiagTab::Overview,
        DiagTab::Integrity,
        DiagTab::AiTraffic,
        DiagTab::Developer,
    ];

    /// The tab as the bar names it.
    pub fn label(self) -> &'static str {
        match self {
            DiagTab::Overview => "Overview",
            DiagTab::Integrity => "Integrity",
            DiagTab::AiTraffic => "AI traffic",
            DiagTab::Developer => "Developer",
        }
    }

    /// What the tab is for, as its tip says.
    pub fn tip(self) -> &'static str {
        match self {
            DiagTab::Overview => "This build, the OMSI 2 folder, the game's log and the games running.",
            DiagTab::Integrity => "A complete check of a map or a vehicle, on request.",
            DiagTab::AiTraffic => "A map's AI lists as the game takes them on a chosen day: car groups, bus fleet, parked cars, people and traffic density.",
            DiagTab::Developer => "The run records of developer mode, and a copy of one to share without your private names.",
        }
    }

    /// The tab a page parameter names (`diagnostics:developer`, `diagnostics:ai-traffic`).
    pub fn named(name: &str) -> Option<DiagTab> {
        DiagTab::ALL
            .into_iter()
            .find(|t| t.label().to_ascii_lowercase().replace(' ', "-") == name)
    }

    /// The tab's place in the bar.
    fn index(self) -> usize {
        DiagTab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// The Diagnostics page's tab and what its tabs keep.
#[derive(Default)]
pub struct DiagView {
    /// The page's tab.
    pub tab: DiagTab,
    /// The Integrity tab (`omsi_launcher_ui::window::integrity_check`).
    pub check: omsi_launcher_ui::window::CheckView,
    /// The AI traffic tab.
    pub(super) ai: window::AiView,
    /// The Developer tab: the run records of developer mode (listed only in that mode).
    pub(super) records: window::RecordsView,
}

impl DiagView {
    /// A window lies over the page (the page sees no mouse meanwhile).
    pub fn dialog_open(&self) -> bool {
        (self.tab == DiagTab::Integrity && self.check.export_open())
            || (self.tab == DiagTab::AiTraffic && self.ai.dialog_open())
    }

    /// The AI traffic tab shows one of its vehicles in the preview.
    pub fn shows_vehicle(&self) -> bool {
        self.tab == DiagTab::AiTraffic && self.ai.shows_vehicle()
    }
}

/// The page in `area` (the sidebar is outside it).
pub fn draw(l: &mut Launcher, area: Rect) {
    // (a phone keeps its compact heading, as the other pages; the trail over the title names
    // the tab that is open, as Settings names its section)
    let page = omsi_launcher_ui::Page::Diagnostics;
    let (place, title, line) = page.heading().unwrap_or((page.title(), page.title(), ""));
    let place = match l.pages.diag.tab {
        DiagTab::Overview => place,
        tab => tab.label(),
    };
    let body = window::page_title_with(&mut l.ui, area, page.title(), (place, title, line));
    let bar = Rect::new(body.x, body.y, body.w, 36.0);
    // (the Developer tab only while developer mode is on in the launcher)
    let developer = window::developer_tab_shown();
    if !developer && l.pages.diag.tab == DiagTab::Developer {
        l.pages.diag.tab = DiagTab::Overview;
    }
    let shown = if developer {
        &DiagTab::ALL[..]
    } else {
        &DiagTab::ALL[..3]
    };
    let labels: Vec<&str> = shown.iter().map(|t| t.label()).collect();
    let tips: Vec<&str> = shown.iter().map(|t| t.tip()).collect();
    let mut tab = l.pages.diag.tab.index();
    let tabs_w: f32 = if developer { 540.0 } else { 420.0 };
    let tabs_r = Rect::new(bar.x, bar.y, tabs_w.min(bar.w), bar.h);
    if l.ui.segmented("diag-tab", tabs_r, &mut tab, &labels) {
        l.pages.diag.tab = shown.get(tab).copied().unwrap_or_default();
    }
    l.ui.segmented_tips(tabs_r, &tips);
    let below = Rect::new(area.x, body.y + 52.0, area.w, area.bottom() - body.y - 52.0);
    match l.pages.diag.tab {
        DiagTab::Integrity => window::integrity_check(frame!(l), &mut l.pages.diag.check, below),
        DiagTab::AiTraffic => {
            window::ai_traffic_tab(frame!(l), &mut l.pages.diag.ai, below);
            picture(l);
        }
        DiagTab::Developer => window::developer_tab(frame!(l), &mut l.pages.diag.records, below),
        DiagTab::Overview => {
            // (the status at the right of the tabs, where the bar has room)
            let at = tabs_r.right() + 16.0;
            let adapter = l.adapter.clone();
            let seen = window::Overview {
                preview_live: l.preview.live,
                adapter: &adapter,
            };
            let strip = Rect::new(at, bar.y, (bar.right() - at).max(0.0), bar.h);
            window::diagnostics_status(frame!(l), strip, &seen);
            if let Some(p) = window::diagnostics_overview(frame!(l), below, &seen) {
                l.go(Page::of(p));
            }
        }
    }
}

/// The window over the page: the AI traffic's editor, or the integrity report's export.
pub fn dialog(l: &mut Launcher) {
    if l.pages.diag.tab == DiagTab::AiTraffic {
        window::ai_traffic_dialog(frame!(l), &mut l.pages.diag.ai);
        picture(l);
    } else {
        window::integrity_export(frame!(l), &mut l.pages.diag.check);
    }
}

/// The vehicle the AI traffic tab asked for, in the preview where the tab left room for it.
fn picture(l: &mut Launcher) {
    let Some(p) = l.pages.diag.ai.picture.take() else {
        return;
    };
    let c = &l.state.choice;
    let look = crate::showroom::Look {
        root: std::path::PathBuf::from(l.state.config.root.trim()),
        map: p.map,
        bus: p.bus,
        paint: p.paint,
        weather: c.weather.clone(),
        time: c.time,
        date: p.date,
    };
    l.preview.want_picture(look);
    l.preview.focus_x = 0.5;
    l.preview(p.rect);
}
