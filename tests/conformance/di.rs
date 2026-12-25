use rmgr::PortIndex;
use rmgr_analysis::detectors::{
    calculate_di_frames, calculate_hit_di, calculate_hitlag_frames, check_di_activation,
    classify_di_cardinal, classify_di_relative, extract_all_hits_with_di,
};

use crate::support::{check_calls, from_json, json};

#[test]
fn di_calls() {
    check_calls("di", &[], |call| {
        let flag = |arg| call.arg(arg).and_then(serde_json::Value::as_bool) == Some(true);
        let opt_num = |arg| call.arg(arg).map(|_| call.num(arg));
        let min_dist = |arg| opt_num(arg).unwrap_or(8.0);
        Some(match call.name.as_str() {
            "calculateDIFrames" => json(calculate_di_frames(call.num(0), flag(1))),
            "calculateHitlagFrames" => json(calculate_hitlag_frames(
                call.num(0),
                call.arg(1).map(from_json).unwrap_or_default(),
            )),
            "calculateHitDi" => json(calculate_hit_di(
                call.replay(0),
                call.int(1) as usize,
                call.int(2) as PortIndex,
                call.opt_int(3).map(|p| p as PortIndex),
            )),
            "checkDIActivation" => json(check_di_activation(
                call.num(0),
                call.num(1),
                call.num(2),
                call.num(3),
            )),
            "classifyDICardinal" => {
                json(classify_di_cardinal(call.num(0), call.num(1), min_dist(2)))
            }
            "classifyDIRelative" => json(classify_di_relative(
                call.num(0),
                call.num(1),
                call.num(2),
                opt_num(3),
                min_dist(4),
            )),
            "extractAllHitsWithDI" => json(extract_all_hits_with_di(call.replay(0))),
            _ => return None,
        })
    });
}
