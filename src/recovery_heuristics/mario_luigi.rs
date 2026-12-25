//! Mario's and Luigi's Super Jump Punch and Tornado.

use super::common::{Motion, RecoveryOutcomes};

// not ported yet
pub(super) fn recovery_outcomes(
    _start: Motion,
    _jumps: u8,
    _luigi: bool,
    _jp: bool,
) -> RecoveryOutcomes {
    RecoveryOutcomes::default()
}
