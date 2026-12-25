//! Which action states count as what.

use rmgr::{
    is_capture_state, is_dead_or_respawning_state, is_down_state, is_jump_squat_state,
    is_jump_state, is_respawn_state, is_shield_stun_state, ActionStateId, PortIndex, Replay,
    StateFrame,
};

use crate::angel_invincibility::POST_DROP_INVULNERABILITY_FRAMES;
use crate::edge_guard::is_hitstun_state;
use crate::neutral_moves::is_missed_z_cancel_state;

pub(super) fn in_hitstun(state: &StateFrame) -> bool {
    is_hitstun_state(state.action_state_id, state.hitstun_counter)
}

pub(super) fn is_airborne_action_state(action_state_id: u16, character_id: Option<u8>) -> bool {
    use ActionStateId as Id;
    matches!(
        action_state_id,
        Id::JUMP_F
            | Id::JUMP_B
            | Id::JUMP_AERIAL_F
            | Id::JUMP_AERIAL_B
            | Id::FALL
            | Id::FALL_AERIAL
            | Id::PASS
            | Id::SHIELD_DROP
            | Id::DAMAGE_AIR_1
            | Id::DAMAGE_AIR_2
            | Id::DAMAGE_AIR_3
            | Id::WALL_BOUNCE
            | Id::TUMBLE
            | Id::FALL_SPECIAL
            | Id::NAIR
            | Id::FAIR
            | Id::BAIR
            | Id::UAIR
            | Id::DAIR
    ) || (is_jump_state(action_state_id, character_id) && !is_jump_squat_state(action_state_id))
}

/// Standing on a platform is not airborne, whatever the height.
pub(super) fn is_airborne(state: &StateFrame) -> bool {
    !state.grounded || is_airborne_action_state(state.action_state_id, Some(state.character_id))
}

/// Whether the fighter is free to move, shield, attack or jump.
pub(super) fn is_actionable_state(action_state_id: u16, hitstun_counter: u16) -> bool {
    !(is_hitstun_state(action_state_id, hitstun_counter)
        || is_capture_state(action_state_id)
        || is_dead_or_respawning_state(action_state_id)
        || is_down_state(action_state_id)
        || is_shield_stun_state(action_state_id)
        || (action_state_id == ActionStateId::TUMBLE && hitstun_counter > 0))
}

/// The frames on which either player has spawn invincibility.
pub(super) fn build_angel_map(replay: &Replay, ports: [PortIndex; 2]) -> Vec<bool> {
    let mut map = vec![false; replay.frames.len()];
    for port in ports {
        let mut on_platform = false;
        for (i, frame) in replay.frames.iter().enumerate() {
            let Some(state) = frame.port(port).and_then(|data| data.state.as_ref()) else {
                continue;
            };
            if is_respawn_state(state.action_state_id) {
                on_platform = true;
                map[i] = true;
            } else if on_platform {
                on_platform = false;
                let protected = map.iter_mut().skip(i);
                for slot in protected.take(POST_DROP_INVULNERABILITY_FRAMES) {
                    *slot = true;
                }
            }
        }
    }
    map
}

pub(super) fn is_shield_roll_state(id: u16) -> bool {
    matches!(id, ActionStateId::ROLL_F | ActionStateId::ROLL_B)
}

pub(super) fn is_shield_break_or_stun_state(id: u16) -> bool {
    (ActionStateId::SHIELD_BREAK_FLY..=ActionStateId::STUN).contains(&id)
}

/// Ledge hangs and getups without an attack.
pub(super) fn is_non_attack_ledge_state(id: u16) -> bool {
    use ActionStateId as Id;
    (Id::CLIFF_CATCH..=Id::CLIFF_CLIMB_SLOW_3).contains(&id)
        || (Id::CLIFF_ESCAPE_QUICK..=Id::CLIFF_ESCAPE_SLOW_2).contains(&id)
}

pub(super) fn is_forced_post_attack_lag_state(id: u16) -> bool {
    matches!(
        id,
        ActionStateId::LANDING_LIGHT
            | ActionStateId::LANDING_HEAVY
            | ActionStateId::LANDING_SPECIAL
            | ActionStateId::FALL_SPECIAL
    )
}

pub(super) fn is_post_attack_lag_or_missed_z_state(id: u16) -> bool {
    is_forced_post_attack_lag_state(id) || is_missed_z_cancel_state(id)
}

pub(super) fn is_fall(id: u16) -> bool {
    matches!(id, ActionStateId::FALL | ActionStateId::FALL_AERIAL)
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use rmgr::{is_attack_state, is_landing_state};

    use super::*;
    use crate::test_support::{check_calls, json};

    #[test]
    fn predicates_match_the_recorded_calls() {
        // The rest are public: see the conformance tests.
        let skipped = [
            "classifyNeutralOpening",
            "computeNeutralHitEvents",
            "computeNeutralHitsPerStock",
        ];
        check_calls("neutralHits", &skipped, |call| {
            let id = call.int(0) as u16;
            let character = || call.opt_int(1).map(|id| id as u8);
            Some(json(match call.name.as_str() {
                "isActionableState" => is_actionable_state(id, call.int(1) as u16),
                "isAttackActionState" => is_attack_state(id, character()),
                "isJumpActionState" => is_jump_state(id, character()),
                "isLandingLagActionState" => is_landing_state(id),
                "isAirborneActionState" => is_airborne_action_state(id, character()),
                _ => return None,
            }))
        });
    }
}
