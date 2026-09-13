//! Smoke test verifying the workspace wiring: `tk-tests` can depend on and
//! link against `tk-core`.

use tk_core::{Position, Ruleset};

#[test]
fn initial_position_holds_every_stone() {
    let rs = Ruleset::kazakh();
    let pos = Position::initial(&rs);
    assert_eq!(rs.total_stones(), 162);
    assert_eq!(pos.stones_on_board(&rs), 162);
    assert!(pos.conserves_stones(&rs));
}
