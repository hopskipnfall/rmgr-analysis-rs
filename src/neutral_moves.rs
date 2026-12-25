//! Which move an action state belongs to, and which move landed an opening hit or grab.

use std::borrow::Cow;

use rmgr::{
    get_character_family, get_game_definitions, get_item_kind_name, is_capture_state,
    is_get_up_attack_state, ActionStateId, CharacterFamily, ITKind, ItemLinkId, ItemUpdate,
    Language, PortIndex, Replay, StateFrame, WPKind,
};

use crate::js::hypot;

/// One move of a fighter's kit: angle variants, multi-hit jabs and the stages of a special all
/// count as the same move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum NeutralMoveId {
    Jab,
    DashAttack,
    Ftilt,
    Utilt,
    Dtilt,
    Fsmash,
    Usmash,
    Dsmash,
    Nair,
    Fair,
    Bair,
    Uair,
    Dair,
    Grab,
    SpecialN,
    SpecialHi,
    SpecialLw,
    GetupAttack,
    LedgeAttack,
    Projectile,
}

/// The move that landed a hit.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub(crate) struct NeutralMoveAttribution {
    #[cfg_attr(feature = "serde", serde(rename = "move"))]
    pub move_id: NeutralMoveId,
    /// Item or weapon kind name (e.g. "Boomerang"), when a live projectile landed the hit.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub projectile_kind: Option<Cow<'static, str>>,
}

impl NeutralMoveAttribution {
    fn melee(move_id: NeutralMoveId) -> Self {
        Self {
            move_id,
            projectile_kind: None,
        }
    }
}

/// Whether an opening was a hit or a grab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum HitType {
    Attack,
    Grab,
}

/// How far from the victim's torso a projectile can be and still be the hit.
pub(crate) const PROJECTILE_PRIMARY_MAX_DIST: f64 = 700.0;
/// Wider, for explosions and tall hitboxes (Link's bomb, Pikachu's Thunder).
const PROJECTILE_FALLBACK_MAX_DIST: f64 = 1200.0;
/// Beyond this, a projectile right on the victim wins over the attacker's own swing.
const DISTANT_MELEE_GUARD_DIST: f64 = 900.0;
/// Torso height above the fighter's origin.
const VICTIM_TORSO_Y_OFFSET: f64 = 150.0;

/// Whether this is the landing of an aerial whose Z-cancel was missed.
#[must_use]
pub fn is_missed_z_cancel_state(action_state_id: u16) -> bool {
    (ActionStateId::LANDING_AIR_N..=ActionStateId::LANDING_AIR_X).contains(&action_state_id)
}

/// The aerial whose Z-cancel was missed, for the landing states that name one.
#[must_use]
pub fn missed_z_cancel_aerial_move(action_state_id: u16) -> Option<NeutralMoveId> {
    match action_state_id {
        ActionStateId::LANDING_AIR_N => Some(NeutralMoveId::Nair),
        ActionStateId::LANDING_AIR_F => Some(NeutralMoveId::Fair),
        ActionStateId::LANDING_AIR_B => Some(NeutralMoveId::Bair),
        ActionStateId::LANDING_AIR_HI => Some(NeutralMoveId::Uair),
        ActionStateId::LANDING_AIR_LW => Some(NeutralMoveId::Dair),
        _ => None,
    }
}

const fn is_ledge_attack_state(id: u16) -> bool {
    matches!(
        id,
        ActionStateId::CLIFF_ATTACK_QUICK
            | ActionStateId::CLIFF_ATTACK_QUICK_2
            | ActionStateId::CLIFF_ATTACK_SLOW
            | ActionStateId::CLIFF_ATTACK_SLOW_2
    )
}

pub(crate) fn action_state_name(
    action_state_id: u16,
    character_id: Option<u8>,
    good_name: Option<&str>,
) -> Cow<'static, str> {
    get_game_definitions(good_name).get_action_state_name(
        action_state_id,
        Language::En,
        character_id,
    )
}

/// The slot of the first `Special(Air)?(Hi|Lw|N)` in a state name.
fn special_slot(name: &str) -> Option<NeutralMoveId> {
    name.match_indices("Special").find_map(|(at, word)| {
        let rest = &name[at + word.len()..];
        let rest = rest.strip_prefix("Air").unwrap_or(rest);
        if rest.starts_with("Hi") {
            Some(NeutralMoveId::SpecialHi)
        } else if rest.starts_with("Lw") {
            Some(NeutralMoveId::SpecialLw)
        } else if rest.starts_with('N') {
            Some(NeutralMoveId::SpecialN)
        } else {
            None
        }
    })
}

/// The move of an action state, or `None` if it is not an attack or grab (which includes the
/// entry animations and Kirby's and Jigglypuff's midair jumps).
#[must_use]
pub fn classify_action_state_to_move(
    action_state_id: u16,
    character_id: Option<u8>,
    good_name: Option<&str>,
) -> Option<NeutralMoveId> {
    use NeutralMoveId as Move;
    match action_state_id {
        ActionStateId::JAB_1 | ActionStateId::JAB_2 => return Some(Move::Jab),
        ActionStateId::DASH_ATTACK => return Some(Move::DashAttack),
        ActionStateId::FTILT_1..=ActionStateId::FTILT_5 => return Some(Move::Ftilt),
        ActionStateId::UTILT => return Some(Move::Utilt),
        ActionStateId::DTILT => return Some(Move::Dtilt),
        ActionStateId::FSMASH_1..=ActionStateId::FSMASH_5 => return Some(Move::Fsmash),
        ActionStateId::USMASH => return Some(Move::Usmash),
        ActionStateId::DSMASH => return Some(Move::Dsmash),
        ActionStateId::NAIR => return Some(Move::Nair),
        ActionStateId::FAIR => return Some(Move::Fair),
        ActionStateId::BAIR => return Some(Move::Bair),
        ActionStateId::UAIR => return Some(Move::Uair),
        ActionStateId::DAIR => return Some(Move::Dair),
        ActionStateId::GRAB
        | ActionStateId::GRAB_PULL
        | ActionStateId::GRAB_WAIT
        | ActionStateId::THROW_F
        | ActionStateId::THROW_B => return Some(Move::Grab),
        _ => {}
    }
    if is_get_up_attack_state(action_state_id) {
        return Some(Move::GetupAttack);
    }
    if is_ledge_attack_state(action_state_id) {
        return Some(Move::LedgeAttack);
    }
    if action_state_id < 0x0dc {
        return None;
    }
    let name = action_state_name(action_state_id, character_id, good_name);
    if name.starts_with("Attack13") || name.starts_with("Attack100") {
        Some(Move::Jab)
    } else if name.starts_with("Throw") || name.starts_with("HeavyThrow") {
        Some(Move::Grab)
    } else {
        special_slot(&name)
    }
}

/// The projectiles a family's fighters can spawn. Items carry no owner, so this keeps the
/// victim's own projectiles and stage objects from being credited to the attacker.
const fn allowed_projectile_kinds(family: CharacterFamily) -> &'static [&'static str] {
    match family {
        CharacterFamily::Mario | CharacterFamily::Luigi => &["Fireball"],
        CharacterFamily::Fox => &["Blaster"],
        CharacterFamily::Samus => &["ChargeShot", "SamusBomb"],
        CharacterFamily::Link => &["Boomerang", "SpinAttack", "Bomb"],
        CharacterFamily::Yoshi => &["EggThrow", "YoshiStar"],
        // Final Cutter and every neutral special Kirby can copy.
        CharacterFamily::Kirby => &[
            "Cutter",
            "Fireball",
            "Blaster",
            "ChargeShot",
            "Boomerang",
            "ThunderJoltAir",
            "ThunderJoltGround",
            "PKFire",
            "PKFirePillar",
        ],
        CharacterFamily::Pikachu => &[
            "ThunderJoltAir",
            "ThunderJoltGround",
            "ThunderHead",
            "ThunderTrail",
        ],
        CharacterFamily::Ness => &["PKFire", "PKFirePillar", "PKThunderHead", "PKThunderTrail"],
        CharacterFamily::DonkeyKong
        | CharacterFamily::CaptainFalcon
        | CharacterFamily::Jigglypuff => &[],
    }
}

fn map_item_to_move(item: &ItemUpdate) -> Option<NeutralMoveAttribution> {
    let move_id = match (item.link_id, item.kind) {
        (
            ItemLinkId::WEAPON,
            WPKind::FIREBALL
            | WPKind::BLASTER
            | WPKind::CHARGE_SHOT
            | WPKind::BOOMERANG
            | WPKind::THUNDER_JOLT_AIR
            | WPKind::THUNDER_JOLT_GROUND
            | WPKind::PK_FIRE,
        )
        | (ItemLinkId::ITEM, ITKind::PK_FIRE_PILLAR) => NeutralMoveId::SpecialN,
        (
            ItemLinkId::WEAPON,
            WPKind::CUTTER
            | WPKind::EGG_THROW
            | WPKind::SPIN_ATTACK
            | WPKind::PK_THUNDER_HEAD
            | WPKind::PK_THUNDER_TRAIL,
        ) => NeutralMoveId::SpecialHi,
        (
            ItemLinkId::WEAPON,
            WPKind::SAMUS_BOMB | WPKind::YOSHI_STAR | WPKind::THUNDER_HEAD | WPKind::THUNDER_TRAIL,
        )
        | (ItemLinkId::ITEM, ITKind::BOMB) => NeutralMoveId::SpecialLw,
        _ => return None,
    };
    Some(NeutralMoveAttribution {
        move_id,
        projectile_kind: Some(get_item_kind_name(item.link_id, item.kind)),
    })
}

fn is_allowed_attacker_projectile(
    attribution: &NeutralMoveAttribution,
    attacker_family: Option<CharacterFamily>,
) -> bool {
    use CharacterFamily as F;
    let Some(kind) = attribution.projectile_kind.as_deref() else {
        return false;
    };
    let allows = |family| allowed_projectile_kinds(family).contains(&kind);
    match attacker_family {
        Some(family) => allows(family),
        // Remix-only characters: any fighter's projectile, but no stage hazards.
        None => [
            F::Mario,
            F::Luigi,
            F::Fox,
            F::DonkeyKong,
            F::Samus,
            F::Link,
            F::Yoshi,
            F::CaptainFalcon,
            F::Kirby,
            F::Pikachu,
            F::Jigglypuff,
            F::Ness,
        ]
        .into_iter()
        .any(allows),
    }
}

fn state_at(replay: &Replay, frame_index: usize, port: PortIndex) -> Option<&StateFrame> {
    replay.frames.get(frame_index)?.port(port)?.state.as_ref()
}

/// The attacker's projectile closest to the victim on this frame or the `lookback` before it.
fn find_nearest_item(
    replay: &Replay,
    hit_frame_index: usize,
    victim_port: PortIndex,
    victim_fallback: &StateFrame,
    attacker_family: Option<CharacterFamily>,
    max_dist: f64,
    lookback: usize,
) -> Option<NeutralMoveAttribution> {
    let mut best: Option<(NeutralMoveAttribution, f64)> = None;
    for offset in 0..=lookback {
        let Some(index) = hit_frame_index.checked_sub(offset) else {
            continue;
        };
        let Some(frame) = replay.frames.get(index) else {
            continue;
        };
        let victim = state_at(replay, index, victim_port).unwrap_or(victim_fallback);
        for item in &frame.items {
            let Some(attribution) = map_item_to_move(item)
                .filter(|a| is_allowed_attacker_projectile(a, attacker_family))
            else {
                continue;
            };
            let dist = hypot(
                f64::from(item.position_x) - f64::from(victim.position_x),
                f64::from(item.position_y) - (f64::from(victim.position_y) + VICTIM_TORSO_Y_OFFSET),
            );
            if dist <= max_dist && best.as_ref().is_none_or(|(_, nearest)| dist < *nearest) {
                best = Some((attribution, dist));
            }
        }
    }
    best.map(|(attribution, _)| attribution)
}

/// The projectile of `owner_character_id` within `max_dist` of `target_port` on this frame or
/// the one before.
pub(crate) fn find_allowed_projectile_near_target(
    replay: &Replay,
    frame_index: usize,
    owner_character_id: u8,
    target_port: PortIndex,
    max_dist: f64,
) -> Option<NeutralMoveAttribution> {
    let target = state_at(replay, frame_index, target_port)?;
    find_nearest_item(
        replay,
        frame_index,
        target_port,
        target,
        get_character_family(owner_character_id),
        max_dist,
        1,
    )
}

/// Which move `attacker_port` used to land the opening hit or grab on `victim_port`.
pub(crate) fn attribute_opening_move(
    replay: &Replay,
    hit_frame_index: usize,
    attacker_port: PortIndex,
    victim_port: PortIndex,
    hit_type: HitType,
) -> Option<NeutralMoveAttribution> {
    let attacker_before =
        |frames: usize| state_at(replay, hit_frame_index.checked_sub(frames)?, attacker_port);
    let move_of = |state: &StateFrame| {
        classify_action_state_to_move(
            state.action_state_id,
            Some(state.character_id),
            Some(&replay.header.good_name),
        )
    };
    let attacker = attacker_before(0)?;
    let victim = state_at(replay, hit_frame_index, victim_port)?;

    // Grabs: the attacker's own state first, so command grabs keep their special slot.
    if hit_type == HitType::Grab || is_capture_state(victim.action_state_id) {
        let move_id = move_of(attacker)
            .or_else(|| attacker_before(1).and_then(move_of))
            .unwrap_or(NeutralMoveId::Grab);
        return Some(NeutralMoveAttribution::melee(move_id));
    }

    let attacker_family = get_character_family(attacker.character_id);
    let dist_players = hypot(
        f64::from(attacker.position_x) - f64::from(victim.position_x),
        f64::from(attacker.position_y) - f64::from(victim.position_y),
    );
    let nearest = |max_dist, lookback| {
        find_nearest_item(
            replay,
            hit_frame_index,
            victim_port,
            victim,
            attacker_family,
            max_dist,
            lookback,
        )
    };
    let near_item = nearest(PROJECTILE_PRIMARY_MAX_DIST, 1);

    // A move on the hit frame, or on the one before (trades, the last active frame).
    if let Some(move_id) = move_of(attacker).or_else(|| attacker_before(1).and_then(move_of)) {
        return match near_item {
            Some(item) if dist_players > DISTANT_MELEE_GUARD_DIST => Some(item),
            _ => Some(NeutralMoveAttribution::melee(move_id)),
        };
    }
    if near_item.is_some() {
        return near_item;
    }
    // A late aerial landing, or an attack that ended two frames ago within melee range.
    if dist_players <= DISTANT_MELEE_GUARD_DIST {
        let late = attacker_before(2)
            .and_then(move_of)
            .or_else(|| missed_z_cancel_aerial_move(attacker.action_state_id));
        if let Some(move_id) = late {
            return Some(NeutralMoveAttribution::melee(move_id));
        }
    }
    // Explosion hitboxes linger after their item is gone.
    nearest(PROJECTILE_FALLBACK_MAX_DIST, 3)
}

// First active `actionFrameCounter` of each move, from the motion scripts of `ssb-decomp-re`
// (`ftdata.c` and `*MainMotion.c`). The same on US and JP builds. A fighter hit before this frame
// of a move had nothing out yet.
/// Indexed by [`NeutralMoveId`], which lists every move here before `Projectile`.
const fn first_active_by_family(family: CharacterFamily) -> [u32; 19] {
    // Columns: jab, dash attack, f/u/d tilt, f/u/d smash, n/f/b/u/d air, grab,
    // neutral/up/down special, getup attack, ledge attack.
    match family {
        CharacterFamily::Mario => [1, 7, 7, 4, 4, 15, 6, 7, 2, 10, 9, 1, 9, 5, 15, 1, 0, 19, 2],
        CharacterFamily::Fox => [2, 4, 5, 5, 5, 11, 5, 5, 3, 5, 3, 5, 3, 5, 24, 0, 0, 16, 0],
        CharacterFamily::DonkeyKong => [
            4, 2, 11, 3, 10, 26, 15, 11, 3, 7, 7, 2, 5, 5, 8, 2, 15, 19, 1,
        ],
        CharacterFamily::Samus => [3, 6, 6, 7, 7, 11, 16, 7, 3, 4, 4, 5, 3, 19, 0, 3, 9, 17, 4],
        CharacterFamily::Luigi => [1, 2, 7, 4, 2, 15, 6, 7, 2, 10, 9, 1, 9, 5, 15, 1, 0, 19, 2],
        CharacterFamily::Link => [
            5, 8, 14, 7, 11, 15, 10, 8, 3, 14, 5, 4, 4, 16, 25, 7, 28, 15, 6,
        ],
        CharacterFamily::Kirby => [2, 4, 3, 3, 3, 9, 13, 6, 2, 7, 5, 9, 3, 5, 0, 22, 5, 17, 0],
        CharacterFamily::Jigglypuff => {
            [4, 4, 6, 6, 10, 11, 7, 6, 5, 7, 7, 7, 3, 5, 11, 27, 0, 17, 0]
        }
        CharacterFamily::CaptainFalcon => {
            [4, 6, 8, 7, 7, 15, 3, 7, 3, 6, 6, 4, 6, 5, 41, 12, 11, 17, 3]
        }
        CharacterFamily::Ness => [
            1, 7, 6, 4, 3, 17, 12, 12, 4, 9, 9, 7, 3, 5, 19, 0, 13, 19, 2,
        ],
        CharacterFamily::Pikachu => [1, 4, 4, 4, 5, 20, 9, 9, 2, 6, 9, 2, 7, 5, 20, 0, 23, 11, 2],
        CharacterFamily::Yoshi => [
            2, 8, 7, 6, 7, 17, 8, 5, 4, 10, 9, 8, 3, 14, 24, 3, 23, 13, 0,
        ],
    }
}

/// `Jab2` restarts `actionFrameCounter`, so it has a startup of its own.
const fn jab2_first_active(family: CharacterFamily) -> Option<u32> {
    use CharacterFamily as F;
    match family {
        F::Yoshi => Some(0),
        F::Mario | F::Luigi | F::Kirby | F::Ness => Some(2),
        F::Fox | F::CaptainFalcon => Some(3),
        F::Jigglypuff => Some(4),
        F::DonkeyKong | F::Link => Some(5),
        F::Samus => Some(6),
        F::Pikachu => None,
    }
}

/// The same for the third jab, `Attack13`.
const fn jab3_first_active(family: CharacterFamily) -> Option<u32> {
    use CharacterFamily as F;
    match family {
        F::Mario | F::Luigi => Some(2),
        F::CaptainFalcon => Some(4),
        F::Link | F::Ness => Some(5),
        _ => None,
    }
}

const fn default_first_active(move_id: NeutralMoveId) -> u32 {
    use NeutralMoveId as Move;
    match move_id {
        Move::Projectile => 0,
        Move::LedgeAttack => 2,
        Move::Jab | Move::Nair => 3,
        Move::Utilt | Move::Uair | Move::Dair | Move::Grab | Move::SpecialHi => 5,
        Move::DashAttack | Move::Dtilt => 6,
        Move::Ftilt | Move::Dsmash | Move::Bair => 7,
        Move::Fair => 8,
        Move::Usmash => 9,
        Move::SpecialLw => 10,
        Move::Fsmash | Move::SpecialN => 15,
        Move::GetupAttack => 17,
    }
}

const COPY_PREFIXES: [(&str, CharacterFamily); 11] = [
    ("CopyMario", CharacterFamily::Mario),
    ("CopyFox", CharacterFamily::Fox),
    ("CopyDonkey", CharacterFamily::DonkeyKong),
    ("CopySamus", CharacterFamily::Samus),
    ("CopyLuigi", CharacterFamily::Luigi),
    ("CopyLink", CharacterFamily::Link),
    ("CopyYoshi", CharacterFamily::Yoshi),
    ("CopyCaptain", CharacterFamily::CaptainFalcon),
    ("CopyPikachu", CharacterFamily::Pikachu),
    ("CopyPurin", CharacterFamily::Jigglypuff),
    ("CopyNess", CharacterFamily::Ness),
];

/// Startup that depends on the state and not just the move.
fn state_first_active(
    action_state_id: u16,
    family: Option<CharacterFamily>,
    character_id: Option<u8>,
    good_name: Option<&str>,
) -> Option<u32> {
    use CharacterFamily as F;
    // Holding, pulling and throwing are past the grab's startup.
    if matches!(
        action_state_id,
        ActionStateId::GRAB_PULL
            | ActionStateId::GRAB_WAIT
            | ActionStateId::THROW_F
            | ActionStateId::THROW_B
    ) {
        return Some(0);
    }
    if action_state_id == ActionStateId::JAB_2 {
        if let Some(afc) = family.and_then(jab2_first_active) {
            return Some(afc);
        }
    }
    let name = action_state_name(action_state_id, character_id, good_name);
    if name == "Attack13" {
        if let Some(afc) = family.and_then(jab3_first_active) {
            return Some(afc);
        }
    }
    // Rapid jabs, and the later phases of specials, are past startup.
    let later_phase = [
        "End", "Landing", "Loop", "Hold", "Catch", "Rebound", "Bound", "Spit", "Absorb", "Reflect",
        "Hit",
    ];
    if name.starts_with("Attack100")
        || (later_phase.iter().any(|word| name.contains(word)) && !name.contains("Start"))
    {
        return Some(0);
    }
    // Up specials that have no hitbox until they launch.
    if name.contains("SpecialHiStart") || name.contains("SpecialAirHiStart") {
        match family {
            Some(F::Pikachu) => return Some(13),
            Some(F::Ness) => return Some(19),
            Some(F::Fox) => return Some(35),
            _ => {}
        }
    }
    // Kirby's Stone starts slower in the air.
    if family == Some(F::Kirby) && name.contains("SpecialAirLwStart") {
        return Some(17);
    }
    // Fox's laser comes out sooner in the air.
    if family == Some(F::Fox) && name.contains("SpecialAirN") {
        return Some(14);
    }
    // A copied neutral special has the startup of the original.
    if family == Some(F::Kirby) {
        let (_, copied) = COPY_PREFIXES
            .into_iter()
            .find(|(prefix, _)| name.starts_with(prefix))?;
        if copied == F::Fox && name.contains("SpecialAirN") {
            return Some(14);
        }
        return Some(first_active_by_family(copied)[NeutralMoveId::SpecialN as usize]);
    }
    None
}

/// The first `actionFrameCounter` on which `move_id` can hit. `0` for states that are already
/// active or in endlag.
pub(crate) fn get_move_first_active_afc(
    move_id: NeutralMoveId,
    character_id: Option<u8>,
    action_state_id: Option<u16>,
    good_name: Option<&str>,
) -> u32 {
    let family = character_id.and_then(get_character_family);
    action_state_id
        .and_then(|id| state_first_active(id, family, character_id, good_name))
        .or_else(|| {
            first_active_by_family(family?)
                .get(move_id as usize)
                .copied()
        })
        .unwrap_or_else(|| default_first_active(move_id))
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use rmgr::GoodName;

    use super::*;
    use crate::test_support::{check_calls, check_table, fixture, from_json, json, table_names};

    #[test]
    fn recorded_calls() {
        // These are public: see the conformance tests.
        let skipped = [
            "classifyActionStateToMove",
            "isMissedZCancelState",
            "missedZCancelAerialMove",
        ];
        check_calls("neutralMoves", &skipped, |call| {
            Some(match call.name.as_str() {
                "attributeOpeningMove" => json(attribute_opening_move(
                    call.replay(0),
                    call.int(1) as usize,
                    call.int(2) as PortIndex,
                    call.int(3) as PortIndex,
                    match call.text(4) {
                        Some("grab") => HitType::Grab,
                        _ => HitType::Attack,
                    },
                )),
                "getMoveFirstActiveAfc" => json(get_move_first_active_afc(
                    from_json(&call.args[0]),
                    call.opt_int(1).map(|id| id as u8),
                    call.opt_int(2).map(|id| id as u16),
                    call.text(3),
                )),
                _ => return None,
            })
        });
    }

    #[test]
    fn first_active_tables() {
        let games = [
            ("remix", GoodName::SMASH_REMIX_2_0_1),
            ("vanilla", GoodName::SUPER_SMASH_BROS_U),
        ];
        for (game, good_name) in games {
            let table = format!("getMoveFirstActiveAfc:{game}");
            check_table("neutralMoves", &table, |id, character| {
                let id = id as u16;
                let character = u8::try_from(character).ok();
                json(
                    classify_action_state_to_move(id, character, Some(good_name)).map(|m| {
                        get_move_first_active_afc(m, character, Some(id), Some(good_name))
                    }),
                )
            });
        }
    }

    #[test]
    fn opening_move_tables() {
        let tables = table_names("neutralMoves", "attributeOpeningMove:");
        assert!(!tables.is_empty());
        for table in tables {
            let (call, replay) = table.split_once('@').expect("a replay");
            let parts: Vec<_> = call.split(':').collect();
            let port = |i: usize| parts[i].parse::<PortIndex>().expect("a port");
            let hit_type = if parts[3] == "grab" {
                HitType::Grab
            } else {
                HitType::Attack
            };
            let replay = fixture(replay);
            check_table("neutralMoves", &table, |frame, _| {
                json(attribute_opening_move(
                    &replay,
                    frame as usize,
                    port(1),
                    port(2),
                    hit_type,
                ))
            });
        }
    }
}
