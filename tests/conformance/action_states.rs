use rmgr_analysis::detectors::*;
use serde_json::{json as value, Value};

use crate::support::{check_table, json};

fn state(n: i64) -> u16 {
    n as u16
}

/// -1 stands for no character.
fn character(row: i64) -> Option<u8> {
    u8::try_from(row).ok()
}

#[test]
fn action_state_tables() {
    let table = |name: &str, lookup: fn(u16) -> bool| {
        check_table("actionStates", name, |n, _| Value::Bool(lookup(state(n))));
    };
    table("isSpecialState", is_special_state);
    table("isLightLandingState", is_light_landing_state);
    table("isTauntState", is_taunt_state);
    table("isDizzyState", is_dizzy_state);
    table("isShieldBreakActionState", is_shield_break_action_state);
    table("isShieldBreakFlyState", is_shield_break_fly_state);
    table("isVulnerableStunState", is_vulnerable_stun_state);
    table("isSleepState", is_sleep_state);
    table("isClangState", is_clang_state);
    table("isClangRecoilState", is_clang_recoil_state);
    table("isAnyClangState", is_any_clang_state);
    table("isIdleState", is_idle_state);
    table("isWalkState", is_walk_state);
    table("isDashOrRunState", is_dash_or_run_state);
    table("isDashAttackState", is_dash_attack_state);
    table("isUtiltState", is_utilt_state);
    table("isDtiltState", is_dtilt_state);
    table("isDsmashState", is_dsmash_state);
    table("isFsmashState", is_fsmash_state);
    table("isUsmashState", is_usmash_state);
    table("isTeeterState", is_teeter_state);
    table("isTurnState", is_turn_state);
    table("isTechInPlaceState", is_tech_in_place_state);
    table("isGroundTechInPlaceState", is_ground_tech_in_place_state);
    table("isAnyTechState", is_any_tech_state);
    table("isNormalRollState", is_normal_roll_state);
    table("isMissedTechState", is_missed_tech_state);
    table("isRollForward", is_roll_forward);
    table("isLedgeAttackState", is_ledge_attack_state);
    table("isQuickLedgeAttackState", is_quick_ledge_attack_state);
    table("isSlowLedgeAttackState", is_slow_ledge_attack_state);
    table("isGrabbedState", is_grabbed_state);
    table("isEggEncasedState", is_egg_encased_state);
    table("isQuickAttackState", is_quick_attack_state);
    table("isQuickAttackLandingState", is_quick_attack_landing_state);
    table("isSpecialLandingLagState", is_special_landing_lag_state);
    table("isShieldDropState", is_shield_drop_state);
    table("isFireFoxFlightState", is_fire_fox_flight_state);
    table("isDKCharging", is_dk_charging);
    table("isSamusCharging", is_samus_charging);
    table("isReviveState", is_revive_state);
    // The names the library leaves to the parser.
    table("isCrouchState", rmgr::is_crouch_state);
    table("isDeadState", rmgr::is_dead_state);
    table("isDownBoundState", rmgr::is_down_bound_state);
    table("isGetUpAttackState", rmgr::is_get_up_attack_state);
    table("isHeavyLandingState", rmgr::is_heavy_landing_state);
    table("isJumpSquatState", rmgr::is_jump_squat_state);
    table("isLandingState", rmgr::is_landing_state);
    table("isProneState", rmgr::is_prone_state);
    table("isRollState", rmgr::is_roll_state);
    table("isShieldState", rmgr::is_shield_state);
    table("isShieldStunState", rmgr::is_shield_stun_state);
    table("isTechRollState", rmgr::is_tech_roll_state);
    table("isTumbleState", rmgr::is_tumble_state);
    check_table("actionStates", "getDeathDirection", |n, x| {
        json(get_death_direction(state(n), x as f64))
    });
    check_table("actionStates", "isJumpActionState", |n, row| {
        Value::Bool(is_jump_action_state(state(n), character(row)))
    });
    check_table("actionStates", "isYoshiShieldInvincibleState", |n, row| {
        // The action frame counters the table was recorded at.
        let results = [0, 1, 2, 3, 5, 8, 20].map(|frame| {
            is_yoshi_shield_invincible_state(character(row), Some(state(n)), Some(frame))
        });
        value!(results)
    });
}
