use rmgr_analysis::drawing::stage_data;

use crate::support::{check_calls, json};

#[test]
fn stage_data_calls() {
    check_calls("stageData", &[], |call| {
        let stage_id = call.opt_int(0).and_then(|id| u8::try_from(id).ok());
        Some(json(stage_data(stage_id)))
    });
}
