//! Which special move a fighter is using. The `is_..._like` checks take in every fighter whose
//! specials use the same states, clones too.

use rmgr::{CharacterId, PortIndex, Replay, StateFrame};

#[allow(unused_imports)] // until every module is ported
pub(crate) use rmgr::{
    is_jigglypuff_character, is_kirby_character, is_pikachu_character, is_yoshi_character,
};

use crate::js::{atan2, hypot};

#[must_use]
pub const fn is_mario_like(character_id: u8) -> bool {
    rmgr::is_mario_character(character_id)
        || matches!(
            character_id,
            CharacterId::METAL_MARIO | CharacterId::DR_MARIO | CharacterId::POLYGON_DR_MARIO
        )
}

#[must_use]
pub const fn is_luigi_like(character_id: u8) -> bool {
    rmgr::is_luigi_character(character_id)
        || matches!(
            character_id,
            CharacterId::METAL_LUIGI | CharacterId::DR_LUIGI
        )
}

#[must_use]
pub const fn is_donkey_kong_like(character_id: u8) -> bool {
    rmgr::is_donkey_kong_character(character_id) || matches!(character_id, CharacterId::GIANT_DK)
}

#[must_use]
pub const fn is_samus_like(character_id: u8) -> bool {
    rmgr::is_samus_character(character_id)
        || matches!(
            character_id,
            CharacterId::DARK_SAMUS | CharacterId::POLYGON_DARK_SAMUS
        )
}

#[must_use]
pub const fn is_link_like(character_id: u8) -> bool {
    rmgr::is_link_character(character_id)
        || matches!(
            character_id,
            CharacterId::YOUNG_LINK | CharacterId::POLYGON_YOUNG_LINK
        )
}

#[must_use]
pub const fn is_ness_like(character_id: u8) -> bool {
    rmgr::is_ness_character(character_id)
        || matches!(
            character_id,
            CharacterId::LUCAS | CharacterId::POLYGON_LUCAS
        )
}

#[must_use]
pub const fn is_lucas_character(character_id: u8) -> bool {
    matches!(
        character_id,
        CharacterId::LUCAS | CharacterId::POLYGON_LUCAS
    )
}

#[must_use]
pub const fn is_bowser_character(character_id: u8) -> bool {
    matches!(
        character_id,
        CharacterId::BOWSER | CharacterId::GIGA_BOWSER | CharacterId::POLYGON_BOWSER
    )
}

#[must_use]
pub const fn is_fox_like(character_id: u8) -> bool {
    rmgr::is_fox_character(character_id)
        || matches!(
            character_id,
            CharacterId::FALCO | CharacterId::POLYGON_FALCO
        )
}

#[must_use]
pub const fn is_falcon_character(character_id: u8) -> bool {
    rmgr::is_captain_falcon_character(character_id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum FoxSpecialType {
    FirefoxCharge,
    FirefoxFly,
    FirefoxEnd,
    ShineStart,
    ShineLoop,
    ShineHit,
    ShineEnd,
    BlasterGun,
}

#[must_use]
pub fn get_fox_special_type(character_id: u8, action_state_id: u16) -> Option<FoxSpecialType> {
    if !is_fox_like(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Neutral-B: the blaster stance; the bolt is a weapon object.
        0x0e1 | 0x0e2 => FoxSpecialType::BlasterGun,
        // Up-B: Fire Fox.
        0x0e3..=0x0e6 => FoxSpecialType::FirefoxCharge,
        0x0e7 | 0x0e8 => FoxSpecialType::FirefoxFly,
        0x0e9..=0x0eb => FoxSpecialType::FirefoxEnd,
        // Down-B: the reflector, on the ground and in the air.
        0x0ec | 0x0f1 => FoxSpecialType::ShineStart,
        0x0ed | 0x0f2 => FoxSpecialType::ShineHit,
        0x0ee | 0x0f3 => FoxSpecialType::ShineEnd,
        0x0ef | 0x0f0 | 0x0f4 | 0x0f5 => FoxSpecialType::ShineLoop,
        _ => return None,
    })
}

/// How far a position must move to give a direction.
const MOVED: f64 = 0.001;

/// Fox's flight angle in screen space radians (0 is right, -PI/2 straight up, PI/2 down, PI left),
/// from how the position `post` differs from the frames around it. `None` if it does not.
#[must_use]
pub fn get_fox_flight_angle(
    replay: &Replay,
    frame_index: usize,
    port: PortIndex,
    post: &StateFrame,
) -> Option<f64> {
    let (x, y) = (f64::from(post.position_x), f64::from(post.position_y));
    // The position on another frame, if the fighter has moved since or by then.
    let moved = |index: usize| {
        let state = replay.frames.get(index)?.port(port)?.state.as_ref()?;
        let (other_x, other_y) = (f64::from(state.position_x), f64::from(state.position_y));
        ((other_x - x).abs() > MOVED || (other_y - y).abs() > MOVED).then_some((other_x, other_y))
    };
    // Look back up to 4 frames, or at the start of a flight forward.
    let (prev_x, prev_y) = (1..=4)
        .filter_map(|back| frame_index.checked_sub(back))
        .find_map(moved)
        .or_else(|| {
            (1..=4)
                .filter_map(|ahead| frame_index.checked_add(ahead))
                .find_map(moved)
                .map(|(next_x, next_y)| (2.0 * x - next_x, 2.0 * y - next_y))
        })?;
    let (dx, dy) = (x - prev_x, y - prev_y);
    // World y points up, screen y down.
    (hypot(dx, dy) > MOVED).then(|| atan2(-dy, dx))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum FalconSpecialType {
    Punch,
    DiveReach,
    DiveCatch,
    DiveExplosion,
    Kick,
    KickAir,
    KickEnd,
}

#[must_use]
pub fn get_falcon_special_type(
    character_id: u8,
    action_state_id: u16,
) -> Option<FalconSpecialType> {
    if !is_falcon_character(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Neutral-B: Falcon Punch.
        0x0e4 | 0x0e5 => FalconSpecialType::Punch,
        // Down-B: Falcon Kick.
        0x0e6 | 0x0e7 => FalconSpecialType::Kick,
        0x0e8 | 0x0ea => FalconSpecialType::KickEnd,
        0x0e9 => FalconSpecialType::KickAir,
        // Up-B: Falcon Dive.
        0x0eb | 0x0ee => FalconSpecialType::DiveReach,
        0x0ec => FalconSpecialType::DiveCatch,
        0x0ed => FalconSpecialType::DiveExplosion,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum PikachuSpecialType {
    QuickAttack,
    QuickAttackZip,
}

#[must_use]
pub fn get_pikachu_special_type(
    character_id: u8,
    action_state_id: u16,
) -> Option<PikachuSpecialType> {
    if !is_pikachu_character(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Up-B. Thunder Jolt and Thunder are drawn from their weapon objects.
        0x0e9 | 0x0ec => PikachuSpecialType::QuickAttackZip,
        0x0e8 | 0x0ea | 0x0eb | 0x0ed => PikachuSpecialType::QuickAttack,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum YoshiSpecialType {
    EggLayTongue,
    EggThrow,
    YoshiBombStart,
    YoshiBombPlummet,
    YoshiBombLand,
}

#[must_use]
pub fn get_yoshi_special_type(character_id: u8, action_state_id: u16) -> Option<YoshiSpecialType> {
    if !is_yoshi_character(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Up-B: Egg Throw.
        0x0de | 0x0df => YoshiSpecialType::EggThrow,
        // Down-B: Yoshi Bomb.
        0x0e0 => YoshiSpecialType::YoshiBombStart,
        0x0e1 => YoshiSpecialType::YoshiBombLand,
        0x0e2 | 0x0e3 => YoshiSpecialType::YoshiBombPlummet,
        // Neutral-B: Egg Lay.
        0x0e4..=0x0e9 => YoshiSpecialType::EggLayTongue,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum DkSpecialType {
    SpinningKong,
    HandSlap,
    GiantPunchWindup,
    GiantPunch,
}

#[must_use]
pub fn get_dk_special_type(character_id: u8, action_state_id: u16) -> Option<DkSpecialType> {
    if !is_donkey_kong_like(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Neutral-B: Giant Punch.
        0x0de..=0x0e1 => DkSpecialType::GiantPunchWindup,
        0x0e2..=0x0e5 => DkSpecialType::GiantPunch,
        // Up-B: Spinning Kong.
        0x0e6 | 0x0e7 => DkSpecialType::SpinningKong,
        // Down-B: Hand Slap.
        0x0e8..=0x0ea => DkSpecialType::HandSlap,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum NessSpecialType {
    PkThunderCharge,
    PkThunderRocket,
    PsiMagnet,
}

#[must_use]
pub fn get_ness_special_type(character_id: u8, action_state_id: u16) -> Option<NessSpecialType> {
    if !is_ness_like(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Up-B: PK Thunder. PK Fire is drawn from its weapon object.
        0x0e7 | 0x0ec => NessSpecialType::PkThunderRocket,
        0x0e4 | 0x0e5 | 0x0e8 | 0x0e9 => NessSpecialType::PkThunderCharge,
        // Down-B: PSI Magnet.
        0x0ed..=0x0f4 => NessSpecialType::PsiMagnet,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum MarioSpecialType {
    SuperJumpPunch,
    Tornado,
}

#[must_use]
pub fn get_mario_special_type(character_id: u8, action_state_id: u16) -> Option<MarioSpecialType> {
    if !(is_mario_like(character_id) || is_luigi_like(character_id)) {
        return None;
    }
    Some(match action_state_id {
        // Up-B. The fireball is drawn from its weapon object.
        0x0e1 | 0x0e2 => MarioSpecialType::SuperJumpPunch,
        // Down-B: Mario Tornado or Luigi Cyclone.
        0x0e3 | 0x0e4 => MarioSpecialType::Tornado,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum SamusSpecialType {
    ChargeShotStartup,
    ChargeShot,
    ChargeShotFire,
    ScrewAttack,
}

#[must_use]
pub fn get_samus_special_type(character_id: u8, action_state_id: u16) -> Option<SamusSpecialType> {
    if !is_samus_like(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Neutral-B: Charge Shot. Bombs are drawn from their weapon objects.
        0x0de | 0x0e1 => SamusSpecialType::ChargeShotStartup,
        0x0df => SamusSpecialType::ChargeShot,
        0x0e0 | 0x0e2 => SamusSpecialType::ChargeShotFire,
        // Up-B: Screw Attack.
        0x0e3 | 0x0e4 => SamusSpecialType::ScrewAttack,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum LinkSpecialType {
    SpinAttack,
    Bomb,
}

#[must_use]
pub fn get_link_special_type(character_id: u8, action_state_id: u16) -> Option<LinkSpecialType> {
    if !is_link_like(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Up-B: Spin Attack. The boomerang is drawn from its weapon object.
        0x0e2..=0x0e4 => LinkSpecialType::SpinAttack,
        // Down-B: pulling a bomb, and the shared item throw.
        0x0eb | 0x0ec | 0x074 => LinkSpecialType::Bomb,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum KirbySpecialType {
    Inhale,
    FinalCutter,
    Stone,
}

#[must_use]
pub fn get_kirby_special_type(character_id: u8, action_state_id: u16) -> Option<KirbySpecialType> {
    if !is_kirby_character(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Up-B: Final Cutter.
        0x100..=0x103 => KirbySpecialType::FinalCutter,
        // Down-B: Stone.
        0x104..=0x10c => KirbySpecialType::Stone,
        // Neutral-B: Inhale.
        0x10d..=0x11e => KirbySpecialType::Inhale,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum JigglypuffSpecialType {
    Pound,
    Sing,
    Rest,
}

#[must_use]
pub fn get_jigglypuff_special_type(
    character_id: u8,
    action_state_id: u16,
) -> Option<JigglypuffSpecialType> {
    if !is_jigglypuff_character(character_id) {
        return None;
    }
    Some(match action_state_id {
        // Neutral-B: Pound.
        0x0e6 | 0x0e7 => JigglypuffSpecialType::Pound,
        // Up-B: Sing.
        0x0e8 | 0x0e9 => JigglypuffSpecialType::Sing,
        // Down-B: Rest.
        0x0ea | 0x0eb => JigglypuffSpecialType::Rest,
        _ => return None,
    })
}
