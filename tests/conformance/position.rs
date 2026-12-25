use std::cell::RefCell;
use std::collections::HashMap;

use rmgr::{Replay, StateFrame};
use rmgr_analysis::{get_stage_position, is_in_recovery_position, is_recovering, Game};

use crate::support::{check_calls, json};

#[test]
fn position() {
    // One game per replay, so that its recoveries are found once. The replays are leaked to
    // outlive the calls.
    let games: RefCell<HashMap<*const Replay, &'static Game<'static>>> = Default::default();
    let game = |replay: &Replay| -> &'static Game<'static> {
        games
            .borrow_mut()
            .entry(std::ptr::from_ref(replay))
            .or_insert_with(|| Box::leak(Box::new(Game::new(Box::leak(Box::new(replay.clone()))))))
    };
    check_calls("position", &[], |call| {
        Some(match call.name.as_str() {
            "isInRecoveryPosition" => {
                let mock = &call.args[0];
                let number = |key: &str| mock[key].as_f64().unwrap();
                let state = StateFrame {
                    position_x: number("positionX") as f32,
                    position_y: number("positionY") as f32,
                    action_state_id: number("actionStateId") as u16,
                    ..Default::default()
                };
                json(is_in_recovery_position(
                    &state,
                    call.opt_int(1).map(|id| id as u8),
                ))
            }
            "isRecovering" => json(is_recovering(
                game(call.replay(0)),
                call.int(1) as u8,
                usize::try_from(call.int(2)).unwrap_or(usize::MAX),
            )),
            "getStagePosition" => json(get_stage_position(
                game(call.replay(0)),
                call.int(1) as u8,
                usize::try_from(call.int(2)).unwrap_or(usize::MAX),
            )),
            _ => return None,
        })
    });
}
