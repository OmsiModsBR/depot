//! Developer mode in the launcher: the run's own, handed to the games it starts.

use omsi_launcher_lib::instances::dev_args;
use omsi_launcher_lib::{dev_run, set_dev_run};

/// A launcher started without the parameter is not in developer mode, and gives the games
/// it starts nothing; one started with it gives them the parameter.
#[test]
fn only_a_launcher_in_developer_mode_hands_the_parameter_on() {
    assert!(!dev_run());
    assert!(dev_args(dev_run()).is_empty());
    set_dev_run(true);
    assert!(dev_run());
    assert_eq!(dev_args(dev_run()), ["--dev"]);
    set_dev_run(false);
    assert!(!dev_run());
}
