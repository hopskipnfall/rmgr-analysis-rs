//! Which attack an action state is.

use rmgr::ActionStateId;

use crate::character_specials::{
    is_falcon_character, is_fox_like, is_link_like, is_lucas_character, is_samus_like,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum AttackType {
    Tilt,
    Smash,
    Aerial,
    Jab,
    Grab,
    DashAttack,
    GetupAttack,
    LedgeAttack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum AttackDirection {
    Up,
    Down,
    Forward,
    Back,
    Neutral,
}

/// The two speeds of a ledge attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum LedgeAttackSpeed {
    Quick,
    Slow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct AttackInfo {
    #[cfg_attr(feature = "serde", serde(rename = "type"))]
    pub attack_type: AttackType,
    pub direction: AttackDirection,
    /// Only for ledge attacks.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub sub_type: Option<LedgeAttackSpeed>,
}

/// `None` if the state is not an attack.
#[must_use]
pub fn get_attack_info(action_state_id: u16, character_id: Option<u8>) -> Option<AttackInfo> {
    use AttackDirection::{Back, Down, Forward, Neutral, Up};
    // Link, Samus and Lucas in GrabWait are holding an opponent with the tether retracted.
    let tethered =
        character_id.is_some_and(|c| is_link_like(c) || is_samus_like(c) || is_lucas_character(c));
    let (attack_type, direction) = match action_state_id {
        ActionStateId::DOWN_ATTACK_D | ActionStateId::DOWN_ATTACK_U => {
            (AttackType::GetupAttack, Neutral)
        }
        // The active strikes; CliffAttackQuick and Slow are still climbing up.
        ActionStateId::CLIFF_ATTACK_QUICK_2 | ActionStateId::CLIFF_ATTACK_SLOW_2 => {
            (AttackType::LedgeAttack, Forward)
        }
        ActionStateId::JAB_1 | ActionStateId::JAB_2 => (AttackType::Jab, Forward),
        ActionStateId::DASH_ATTACK => (AttackType::DashAttack, Forward),
        ActionStateId::GRAB | ActionStateId::GRAB_PULL => (AttackType::Grab, Forward),
        ActionStateId::GRAB_WAIT if !tethered => (AttackType::Grab, Forward),
        ActionStateId::UTILT => (AttackType::Tilt, Up),
        ActionStateId::DTILT => (AttackType::Tilt, Down),
        ActionStateId::FTILT_1..=ActionStateId::FTILT_5 => (AttackType::Tilt, Forward),
        ActionStateId::USMASH => (AttackType::Smash, Up),
        ActionStateId::DSMASH => (AttackType::Smash, Down),
        ActionStateId::FSMASH_1..=ActionStateId::FSMASH_5 => (AttackType::Smash, Forward),
        ActionStateId::NAIR => (AttackType::Aerial, Neutral),
        ActionStateId::FAIR => (AttackType::Aerial, Forward),
        ActionStateId::BAIR => (AttackType::Aerial, Back),
        ActionStateId::UAIR => (AttackType::Aerial, Up),
        ActionStateId::DAIR => (AttackType::Aerial, Down),
        _ => return None,
    };
    let sub_type = match action_state_id {
        ActionStateId::CLIFF_ATTACK_QUICK_2 => Some(LedgeAttackSpeed::Quick),
        ActionStateId::CLIFF_ATTACK_SLOW_2 => Some(LedgeAttackSpeed::Slow),
        _ => None,
    };
    Some(AttackInfo {
        attack_type,
        direction,
        sub_type,
    })
}

/// Whether a character can angle an attack: Fox, Captain Falcon and Samus their forward tilt,
/// Captain Falcon and Samus their forward smash.
#[must_use]
pub fn can_angle_attack(character_id: u8, attack: &AttackInfo) -> bool {
    let both = is_falcon_character(character_id) || is_samus_like(character_id);
    attack.direction == AttackDirection::Forward
        && match attack.attack_type {
            AttackType::Tilt => is_fox_like(character_id) || both,
            AttackType::Smash => both,
            _ => false,
        }
}
