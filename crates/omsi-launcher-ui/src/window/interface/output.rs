//! What the pages read from the rest of the crate.

pub(crate) use crate::host::Host;
pub(crate) use crate::pages::Page;
pub(crate) use crate::state::{
    available, days_text, fmt_bytes, hhmm, mobile, precip_text, root_problem, short_map, Choice,
    Flow, Squeeze, Squeezed, State,
};
pub(crate) use crate::{kit, shell};
pub(crate) use omsi_cfg::logfile::{Redactor, GAME_FOLDER};
/// The run records of developer mode: listed, copied to share and read back.
pub(crate) use omsi_devtools_record as run_record;
pub(crate) use omsi_launcher_lib as core;
pub(crate) use omsi_ui::tr;
pub(crate) use omsi_ui::widgets::Ui;
