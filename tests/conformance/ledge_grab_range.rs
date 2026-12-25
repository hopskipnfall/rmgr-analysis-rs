use rmgr_analysis::drawing::ledge_grab_offset;

use crate::support::{check_calls, json};

#[test]
fn ledge_grab_offset_calls() {
    check_calls("ledgeGrabRange", &[], |call| {
        Some(json(ledge_grab_offset(call.int(0) as u8)))
    });
}
