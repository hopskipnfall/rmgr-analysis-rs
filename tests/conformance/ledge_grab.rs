use rmgr_analysis::drawing::compute_ledge_grab_candidates;

use crate::support::{check_table, fixture, json, table_names};

#[test]
fn ledge_grab_tables() {
    let prefix = "computeLedgeGrabCandidates@";
    let names = table_names("ledgeGrab", prefix);
    assert!(!names.is_empty());
    for name in names {
        let replay = fixture(&name[prefix.len()..]);
        let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
        check_table("ledgeGrab", &name, |index, _| {
            json(compute_ledge_grab_candidates(
                &replay,
                index as usize,
                stage_id,
            ))
        });
    }
}
