//! The tools' state in a game started in developer mode, and what the overlay draws of
//! them in a frame.

/// Why a game has its developer tools or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    /// The game was not started in developer mode: nothing of the tools exists.
    Off,
    /// Started in developer mode, but the window is drawn by Vanilla's Direct3D 9 renderer,
    /// which draws none of the tools.
    NotInVanilla,
    On,
}

impl Availability {
    /// `dev`: the game was started with the developer mode's parameter; `vanilla`: its
    /// window is drawn by the Direct3D 9 renderer.
    pub fn of(dev: bool, vanilla: bool) -> Availability {
        match (dev, vanilla) {
            (false, _) => Availability::Off,
            (true, true) => Availability::NotInVanilla,
            (true, false) => Availability::On,
        }
    }
}

/// The developer tools of one run. A game has them only when it was started in developer
/// mode (`DevTools::for_run`).
#[derive(Debug, Default)]
pub struct DevTools {}

impl DevTools {
    /// The tools of a run with that availability: none unless they are on.
    pub fn for_run(availability: Availability) -> Option<DevTools> {
        (availability == Availability::On).then(DevTools::default)
    }

    /// What the overlay draws of the tools this frame.
    pub fn frame(&self) -> DevFrame {
        DevFrame {
            badge: BADGE.to_string(),
        }
    }
}

/// The badge's text: screenshots and reports of a run in developer mode show it.
pub const BADGE: &str = "Developer mode";

/// What the overlay draws of the tools in a frame, owned so that it can cross to the
/// renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct DevFrame {
    /// The badge that says the run is in developer mode.
    pub badge: String,
}
