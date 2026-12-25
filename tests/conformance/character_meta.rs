use rmgr::PortIndex;
use rmgr_analysis::detectors::{
    compute_jigglypuff_fthrow_events, compute_jigglypuff_fthrow_stats,
    compute_shield_pressure_events, compute_shield_pressure_stats,
    get_jigglypuff_fthrow_situations, get_shield_pressure_situations, has_character_meta,
    JigglypuffFThrowEvent, ShieldPressureEvent,
};
use rmgr_analysis::Game;

use crate::support::{check_calls, from_json, json};

#[test]
fn character_meta_calls() {
    check_calls("characterMeta", &[], |call| {
        let port = || call.int(1) as PortIndex;
        let throws = || from_json::<Vec<JigglypuffFThrowEvent>>(&call.args[0]);
        let pressures = || from_json::<Vec<ShieldPressureEvent>>(&call.args[0]);
        Some(match call.name.as_str() {
            "hasCharacterMeta" => json(has_character_meta(call.int(0) as u8)),
            "computeJigglypuffFThrowEvents" => {
                json(compute_jigglypuff_fthrow_events(&Game::new(call.replay(0))))
            }
            "computeJigglypuffFThrowStats" => {
                json(compute_jigglypuff_fthrow_stats(&throws(), port()))
            }
            "getJigglypuffFThrowSituations" => {
                json(get_jigglypuff_fthrow_situations(&throws(), port()))
            }
            "computeShieldPressureEvents" => json(compute_shield_pressure_events(call.replay(0))),
            "computeShieldPressureStats" => {
                json(compute_shield_pressure_stats(&pressures(), port()))
            }
            "getShieldPressureSituations" => {
                json(get_shield_pressure_situations(&pressures(), port()))
            }
            _ => return None,
        })
    });
}
