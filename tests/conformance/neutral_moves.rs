use rmgr::GoodName;
use rmgr_analysis::detectors::{
    classify_action_state_to_move, is_missed_z_cancel_state, missed_z_cancel_aerial_move,
};

use crate::support::{check_calls, check_table, json};

#[test]
fn neutral_moves() {
    // The first two are not public: see the unit tests of the module.
    let skipped = ["attributeOpeningMove", "getMoveFirstActiveAfc"];
    check_calls("neutralMoves", &skipped, |call| {
        Some(match call.name.as_str() {
            "classifyActionStateToMove" => json(classify_action_state_to_move(
                call.int(0) as u16,
                call.opt_int(1).map(|id| id as u8),
                call.text(2),
            )),
            "isMissedZCancelState" => json(is_missed_z_cancel_state(call.int(0) as u16)),
            "missedZCancelAerialMove" => json(missed_z_cancel_aerial_move(call.int(0) as u16)),
            _ => return None,
        })
    });
}

#[test]
fn neutral_move_tables() {
    let games = [
        ("remix", GoodName::SMASH_REMIX_2_0_1),
        ("vanilla", GoodName::SUPER_SMASH_BROS_U),
    ];
    for (game, good_name) in games {
        let table = format!("classifyActionStateToMove:{game}");
        check_table("neutralMoves", &table, |id, character| {
            json(classify_action_state_to_move(
                id as u16,
                u8::try_from(character).ok(),
                Some(good_name),
            ))
        });
    }
    check_table("neutralMoves", "isMissedZCancelState", |id, _| {
        json(is_missed_z_cancel_state(id as u16))
    });
    check_table("neutralMoves", "missedZCancelAerialMove", |id, _| {
        json(missed_z_cancel_aerial_move(id as u16))
    });
}
