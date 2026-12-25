use rmgr_analysis::drawing::character_size;

use crate::support::{check_calls, json};

#[test]
fn character_size_calls() {
    check_calls("characterSizes", &[], |call| {
        Some(json(character_size(call.int(0) as u8, call.text(1))))
    });
}
