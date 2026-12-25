use rmgr_analysis::detectors::{
    format_for, recorded_rules, replay_format, rom_region, RomRegion, Rules,
};

use crate::support::{check_calls, from_json, json};

#[test]
fn match_format_calls() {
    check_calls("matchFormat", &[], |call| {
        Some(match call.name.as_str() {
            "formatFor" => {
                let ids: Vec<u8> = from_json(&call.args[0]);
                let rules = call.arg(1).map_or(Rules::Unknown, from_json);
                let native: Option<RomRegion> = call.arg(2).map(from_json);
                json(format_for(&ids, rules, native))
            }
            "recordedRules" => json(recorded_rules(call.replay(0))),
            "replayFormat" => json(replay_format(call.replay(0))),
            "romRegion" => json(rom_region(call.replay(0))),
            _ => return None,
        })
    });
}
