//! Ness's PK Thunder.

use super::common::Motion;
use super::RecoveryVerdict;

// not ported yet
pub(super) fn recovery_verdict(
    _start: Motion,
    _jumps: u8,
    _facing_direction: i32,
    _jp: bool,
    _platforms: bool,
) -> RecoveryVerdict {
    RecoveryVerdict::NotImplemented
}
