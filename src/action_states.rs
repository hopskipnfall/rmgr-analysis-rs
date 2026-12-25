//! What a fighter is doing, by action state id. Where the TypeScript library only renames one of
//! the parser's predicates, this re-exports the parser's inside the crate.

use rmgr::ActionStateId;

#[allow(unused_imports)] // until every module is ported
pub(crate) use rmgr::{
    is_crouch_state, is_dead_state, is_down_bound_state, is_get_up_attack_state,
    is_heavy_landing_state, is_jump_squat_state, is_landing_state, is_prone_state, is_roll_state,
    is_shield_state, is_shield_stun_state, is_tech_roll_state, is_tumble_state,
};

use crate::character_specials::is_yoshi_character;

/// Whether Yoshi is in the invincible start of his shield: the first 2 frames of `ShieldOn`, in
/// which he is invincible, not invulnerable.
#[must_use]
pub fn is_yoshi_shield_invincible_state(
    character_id: Option<u8>,
    action_state_id: Option<u16>,
    action_frame_counter: Option<u32>,
) -> bool {
    character_id.is_some_and(is_yoshi_character)
        && action_state_id == Some(ActionStateId::SHIELD_ON)
        && action_frame_counter.is_none_or(|frame| frame < 2)
}

#[must_use]
pub const fn is_special_state(action_state_id: u16) -> bool {
    action_state_id >= 0x0dc
}

#[must_use]
pub const fn is_light_landing_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::LANDING_LIGHT
}

/// Where a fighter crossed the blast zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum DeathDirection {
    Bottom,
    Left,
    Right,
    Top,
    Screen,
}

/// `position_x` tells the two sides apart.
#[must_use]
pub fn get_death_direction(action_state_id: u16, position_x: f64) -> Option<DeathDirection> {
    Some(match action_state_id {
        ActionStateId::DEAD_D => DeathDirection::Bottom,
        ActionStateId::DEAD_S if position_x > 0.0 => DeathDirection::Right,
        ActionStateId::DEAD_S => DeathDirection::Left,
        ActionStateId::DEAD_U => DeathDirection::Top,
        ActionStateId::SCREEN_KO | ActionStateId::SCREEN_KO_WAIT => DeathDirection::Screen,
        _ => return None,
    })
}

#[must_use]
pub const fn is_taunt_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::TAUNT
}

#[must_use]
pub const fn is_dizzy_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::SHIELD_BREAK_FLY
            | ActionStateId::SHIELD_BREAK_FALL
            | ActionStateId::SHIELD_BREAK_STAND
            | ActionStateId::FURA_FURA
            | ActionStateId::STUN
    )
}

#[must_use]
pub const fn is_shield_break_action_state(action_state_id: u16) -> bool {
    rmgr::is_shield_break_state(action_state_id) || action_state_id == ActionStateId::STUN
}

pub const SHIELD_BREAK_FLY_ACTION_STATE_ID: u16 = ActionStateId::SHIELD_BREAK_FLY;

#[must_use]
pub const fn is_shield_break_fly_state(action_state_id: u16) -> bool {
    action_state_id == SHIELD_BREAK_FLY_ACTION_STATE_ID
}

#[must_use]
pub const fn is_vulnerable_stun_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::SHIELD_BREAK_DOWN_BOUND | ActionStateId::FURA_FURA | ActionStateId::STUN
    )
}

#[must_use]
pub const fn is_sleep_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::SLEEP
}

#[must_use]
pub const fn is_clang_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::CLANG
}

#[must_use]
pub const fn is_clang_recoil_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::CLANG_RECOIL
}

#[must_use]
pub const fn is_any_clang_state(action_state_id: u16) -> bool {
    is_clang_state(action_state_id) || is_clang_recoil_state(action_state_id)
}

#[must_use]
pub const fn is_idle_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::IDLE
}

#[must_use]
pub const fn is_walk_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::WALK_1 | ActionStateId::WALK_2 | ActionStateId::WALK_3
    )
}

#[must_use]
pub const fn is_dash_or_run_state(action_state_id: u16) -> bool {
    matches!(action_state_id, ActionStateId::DASH | ActionStateId::RUN)
}

#[must_use]
pub const fn is_dash_attack_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::DASH_ATTACK
}

#[must_use]
pub const fn is_utilt_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::UTILT
}

#[must_use]
pub const fn is_dtilt_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::DTILT
}

#[must_use]
pub const fn is_dsmash_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::DSMASH
}

#[must_use]
pub const fn is_fsmash_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::FSMASH_1..=ActionStateId::FSMASH_5
    )
}

#[must_use]
pub const fn is_usmash_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::USMASH
}

#[must_use]
pub const fn is_teeter_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::TEETER | ActionStateId::TEETER_START
    )
}

#[must_use]
pub const fn is_turn_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::TURN | ActionStateId::TURN_RUN
    )
}

#[must_use]
pub const fn is_tech_in_place_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::TECH
}

#[must_use]
pub const fn is_ground_tech_in_place_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::TECH
}

#[must_use]
pub const fn is_any_tech_state(action_state_id: u16) -> bool {
    rmgr::is_tech_state(action_state_id)
}

#[must_use]
pub const fn is_normal_roll_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::ROLL_F | ActionStateId::ROLL_B
    )
}

#[must_use]
pub const fn is_missed_tech_state(action_state_id: u16) -> bool {
    rmgr::is_down_state(action_state_id)
}

#[must_use]
pub const fn is_roll_forward(action_state_id: u16) -> bool {
    rmgr::is_roll_forward_state(action_state_id)
}

/// The active strike of a ledge attack.
#[must_use]
pub const fn is_ledge_attack_state(action_state_id: u16) -> bool {
    is_quick_ledge_attack_state(action_state_id) || is_slow_ledge_attack_state(action_state_id)
}

#[must_use]
pub const fn is_quick_ledge_attack_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::CLIFF_ATTACK_QUICK_2
}

#[must_use]
pub const fn is_slow_ledge_attack_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::CLIFF_ATTACK_SLOW_2
}

#[must_use]
pub const fn is_grabbed_state(action_state_id: u16) -> bool {
    rmgr::is_capture_state(action_state_id)
}

#[must_use]
pub const fn is_egg_encased_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::CAPTURE_EGG
}

/// Pikachu's Quick Attack: `SpecialHiStart`, `SpecialHi` and `SpecialHiEnd` (0x0e8-0x0ea) and
/// their air versions (0x0eb-0x0ed).
#[must_use]
pub const fn is_quick_attack_state(action_state_id: u16) -> bool {
    matches!(action_state_id, 0x0e8..=0x0ed)
}

#[must_use]
pub const fn is_quick_attack_landing_state(action_state_id: u16) -> bool {
    action_state_id == 0x0ea // Pikachu SpecialHiEnd
}

#[must_use]
pub const fn is_special_landing_lag_state(action_state_id: u16) -> bool {
    action_state_id == 0x0ea // Pikachu SpecialHiEnd
}

#[must_use]
pub fn is_jump_action_state(action_state_id: u16, character_id: Option<u8>) -> bool {
    rmgr::is_jump_state(action_state_id, character_id)
}

#[must_use]
pub const fn is_shield_drop_state(action_state_id: u16) -> bool {
    action_state_id == ActionStateId::SHIELD_DROP
}

/// Fox's Fire Fox flight: `SpecialHi` (0x0e7) and `SpecialAirHi` (0x0e8).
#[must_use]
pub const fn is_fire_fox_flight_state(action_state_id: u16) -> bool {
    matches!(action_state_id, 0x0e7 | 0x0e8)
}

/// DK's Giant Punch charge: `SpecialNStart`, `AirNStart`, `NLoop` and `AirNLoop` (0x0de-0x0e1).
#[must_use]
pub const fn is_dk_charging(action_state_id: u16) -> bool {
    matches!(action_state_id, 0x0de..=0x0e1)
}

/// Samus's Charge Shot charge: `SpecialNStart` (0x0de), `SpecialNLoop` (0x0df) and
/// `SpecialAirNStart` (0x0e1).
#[must_use]
pub const fn is_samus_charging(action_state_id: u16) -> bool {
    matches!(action_state_id, 0x0de | 0x0df | 0x0e1)
}

pub const REVIVE2_ACTION_STATE_ID: u16 = ActionStateId::REVIVE_2;

/// On the respawn platform: `Revive1` (coming down), `Revive2` (perching) or `ReviveWait`.
#[must_use]
pub const fn is_revive_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::REVIVE_1 | ActionStateId::REVIVE_2 | ActionStateId::REVIVE_WAIT
    )
}
