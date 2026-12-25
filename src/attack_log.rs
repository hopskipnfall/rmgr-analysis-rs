//! Every attack thrown in a match, what came of it and what it was used for.

use std::collections::BTreeMap;

use rmgr::{
    get_seated_ports, is_capture_state, is_dead_or_respawning_state, is_ledge_grab_state,
    is_shield_stun_state, ActionStateId, PortIndex, StateFrame,
};

use crate::character_specials::{is_donkey_kong_like, is_link_like, is_ness_like, is_samus_like};
use crate::combos::compute_combos;
use crate::edge_guard::is_hitstun_state;
use crate::game::Game;
use crate::js;
use crate::match_end::last_stock_loss_unrecorded;
use crate::match_timeline::{classify_match_frames, FrameClassification};
use crate::neutral_moves::{
    action_state_name, attribute_opening_move, classify_action_state_to_move, HitType,
    NeutralMoveId,
};
use crate::recovery_heuristics::RecoveryVerdict;
use crate::recovery_verdicts::{compute_recovery_verdict_spans, RecoveryVerdictEventKind};
use crate::stage_geometry::supports_neutral_analysis;

/// Every attack in the log. Throws are attacks of their own, apart from the grab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum AttackMoveId {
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
    Fthrow,
    Bthrow,
    SpecialN,
    SpecialHi,
    SpecialLw,
    GetupAttack,
    LedgeAttack,
}

impl AttackMoveId {
    /// `None` for [`NeutralMoveId::Projectile`], which is not an attack anyone throws.
    const fn from_neutral(move_id: NeutralMoveId) -> Option<Self> {
        use NeutralMoveId as N;
        Some(match move_id {
            N::Jab => Self::Jab,
            N::DashAttack => Self::DashAttack,
            N::Ftilt => Self::Ftilt,
            N::Utilt => Self::Utilt,
            N::Dtilt => Self::Dtilt,
            N::Fsmash => Self::Fsmash,
            N::Usmash => Self::Usmash,
            N::Dsmash => Self::Dsmash,
            N::Nair => Self::Nair,
            N::Fair => Self::Fair,
            N::Bair => Self::Bair,
            N::Uair => Self::Uair,
            N::Dair => Self::Dair,
            N::Grab => Self::Grab,
            N::SpecialN => Self::SpecialN,
            N::SpecialHi => Self::SpecialHi,
            N::SpecialLw => Self::SpecialLw,
            N::GetupAttack => Self::GetupAttack,
            N::LedgeAttack => Self::LedgeAttack,
            N::Projectile => return None,
        })
    }
}

/// What came of an attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum AttackResult {
    Hit,
    Shielded,
    /// Touched nothing, including when the attacker was hit out of it first.
    Whiff,
}

/// What an attack was used for. One attack can have several, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum AttackRole {
    /// Thrown while nobody had the advantage and both players were in play.
    Neutral,
    /// Hit an opponent who was already being comboed, and was not the finisher.
    Combo,
    /// Killed outright, or left the opponent unable to get back without help.
    Finisher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum FinishKind {
    /// They died without ever regaining control.
    Kill,
    /// They regained control where neither the stage nor a free ledge could be reached.
    NoReturn,
}

/// Who had the advantage when an attack began. As JSON: a port, or null in neutral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(from = "Option<PortIndex>", into = "Option<PortIndex>")
)]
pub enum AdvantageAtStart {
    Neutral,
    Port(PortIndex),
}

impl From<Option<PortIndex>> for AdvantageAtStart {
    fn from(port: Option<PortIndex>) -> Self {
        port.map_or(Self::Neutral, Self::Port)
    }
}

impl From<AdvantageAtStart> for Option<PortIndex> {
    fn from(advantage: AdvantageAtStart) -> Self {
        match advantage {
            AdvantageAtStart::Neutral => None,
            AdvantageAtStart::Port(port) => Some(port),
        }
    }
}

/// Keeps a present null apart from an absent property.
#[cfg(feature = "serde")]
fn present<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<AdvantageAtStart>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

/// One attack a player threw.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Attack {
    pub port: PortIndex,
    pub opponent_port: PortIndex,
    #[cfg_attr(feature = "serde", serde(rename = "move"))]
    pub move_id: AttackMoveId,
    /// Indices into the replay's frames, both inclusive: while the attacker was in the move.
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    /// Whether it began in the air.
    pub airborne: bool,
    /// Between the two players when it began, in world units.
    pub distance: u32,
    /// `None` without neutral analysis.
    #[cfg_attr(
        feature = "serde",
        serde(
            rename = "advantagePort",
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )
    )]
    pub advantage: Option<AdvantageAtStart>,
    pub result: AttackResult,
    /// Times it connected. A projectile can connect after `end_frame_index`.
    pub hit_count: u32,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub first_hit_frame_index: Option<usize>,
    pub damage_dealt: u32,
    /// The opponent's damage just before it first hit; before it began, if it never did.
    pub opponent_damage: u32,
    pub roles: Vec<AttackRole>,
    /// Its place among the attacks of the combo it hit in; the opener is 1.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub combo_position: Option<u32>,
    /// Only on a finisher.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub finish: Option<FinishKind>,
    /// The first frame of the death this finisher led to. Only on a finisher whose opponent went
    /// on to die without getting back first.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub death_frame_index: Option<usize>,
}

/// How long after an attack ends a hit can still be its melee: trades and landing hitboxes.
const MELEE_GRACE_FRAMES: usize = 3;
/// How long after a special begins its projectile can still hit.
const PROJECTILE_LIFETIME_FRAMES: usize = 300;
/// Action states from here on differ by fighter.
const FIRST_FIGHTER_STATE: u16 = 0x0dc;

/// Specials that prepare or defend rather than attack.
fn is_non_attack_special(character_id: u8, name: &str) -> bool {
    let after = |prefix: &str| {
        let rest = name.strip_prefix(prefix)?.strip_prefix("Special")?;
        Some(rest.strip_prefix("Air").unwrap_or(rest))
    };
    let charges = |rest: &str| matches!(rest, "NStart" | "NLoop");
    // Charging a Giant Punch or a Charge Shot, Kirby's copies included.
    if ["CopyDonkey", "CopySamus"]
        .into_iter()
        .any(|prefix| after(prefix).is_some_and(charges))
    {
        return true;
    }
    let rest = after("");
    if is_donkey_kong_like(character_id) || is_samus_like(character_id) {
        return rest.is_some_and(charges);
    }
    // PSI Magnet.
    if is_ness_like(character_id) {
        return rest.is_some_and(|rest| rest.starts_with("Lw"));
    }
    // Catching the boomerang, or having none to throw.
    is_link_like(character_id)
        && rest.is_some_and(|rest| matches!(rest, "NGet" | "NReturn" | "NEmpty"))
}

fn attack_move(good_name: &str, state: &StateFrame) -> Option<AttackMoveId> {
    let id = state.action_state_id;
    let character = state.character_id;
    let move_id = classify_action_state_to_move(id, Some(character), Some(good_name))?;
    let move_id = AttackMoveId::from_neutral(move_id)?;
    if id == ActionStateId::THROW_F {
        return Some(AttackMoveId::Fthrow);
    }
    if id == ActionStateId::THROW_B {
        return Some(AttackMoveId::Bthrow);
    }
    let name = || action_state_name(id, Some(character), Some(good_name));
    if move_id == AttackMoveId::Grab && id >= FIRST_FIGHTER_STATE {
        // Donkey Kong's carry and Kirby's jump are stages of the forward throw.
        let name = name();
        return (name.starts_with("ThrowF") || name.starts_with("ThrowAirF"))
            .then_some(AttackMoveId::Fthrow);
    }
    if matches!(move_id, AttackMoveId::SpecialN | AttackMoveId::SpecialLw)
        && is_non_attack_special(character, &name())
    {
        return None;
    }
    Some(move_id)
}

/// Whether a move that is still going has begun again rather than carried on.
fn restarted(move_id: AttackMoveId, before: &StateFrame, now: &StateFrame) -> bool {
    if now.action_state_id != before.action_state_id
        || now.action_frame_counter >= before.action_frame_counter
    {
        return false;
    }
    // A jab string is one attack, and Link's down air restarts itself when it bounces.
    !(move_id == AttackMoveId::Jab
        || (move_id == AttackMoveId::Dair && is_link_like(now.character_id)))
}

/// Every attack thrown in a 1v1 match, with what came of it and what it was used for, sorted by
/// when it began. On stages without neutral analysis nothing has [`AttackRole::Neutral`]. The
/// specials of fighters only Smash Remix has are not included: their states are not named.
#[must_use]
pub fn compute_attacks<'g>(game: &'g Game<'_>) -> &'g [Attack] {
    game.attacks.get_or_init(|| {
        let replay = game.replay();
        let &[first, second] = get_seated_ports(replay).as_slice() else {
            return Vec::new();
        };
        let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
        let advantage: Option<Vec<AdvantageAtStart>> =
            supports_neutral_analysis(stage_id).then(|| {
                classify_match_frames(game, first, second)
                    .into_iter()
                    .map(|class| match class {
                        FrameClassification::Advantage => AdvantageAtStart::Port(first),
                        FrameClassification::Disadvantage => AdvantageAtStart::Port(second),
                        _ => AdvantageAtStart::Neutral,
                    })
                    .collect()
            });
        let mut attacks = port_attacks(game, first, second, advantage.as_deref());
        attacks.extend(port_attacks(game, second, first, advantage.as_deref()));
        attacks.sort_by_key(|attack| attack.start_frame_index);
        attacks
    })
}

struct Hit {
    frame_index: usize,
    /// An index into the attacks. `None` if no attack in the log explains it, such as a thrown
    /// item.
    attack: Option<usize>,
}

fn port_attacks(
    game: &Game<'_>,
    port: PortIndex,
    opponent_port: PortIndex,
    advantage: Option<&[AdvantageAtStart]>,
) -> Vec<Attack> {
    let replay = game.replay();
    let good_name = &replay.header.good_name;
    let mut attacks: Vec<Attack> = Vec::new();
    let mut hits = Vec::new();
    // Whether the last attack is still going.
    let mut in_attack = false;

    for i in 0..replay.frames.len() {
        let (Some(now), Some(opponent)) = (game.state(i, port), game.state(i, opponent_port))
        else {
            in_attack = false;
            continue;
        };
        let before = i.checked_sub(1).and_then(|i| game.state(i, port));
        if let Some(move_id) = attack_move(good_name, now) {
            match attacks.last_mut() {
                Some(current)
                    if in_attack
                        && current.move_id == move_id
                        && !before.is_some_and(|before| restarted(move_id, before, now)) =>
                {
                    current.end_frame_index = i;
                }
                _ => {
                    let advantage = advantage.and_then(|a| a.get(i).copied());
                    let neutral = advantage == Some(AdvantageAtStart::Neutral)
                        && !is_dead_or_respawning_state(opponent.action_state_id);
                    attacks.push(Attack {
                        port,
                        opponent_port,
                        move_id,
                        start_frame_index: i,
                        end_frame_index: i,
                        airborne: !now.grounded,
                        distance: js::round(js::hypot(
                            f64::from(now.position_x) - f64::from(opponent.position_x),
                            f64::from(now.position_y) - f64::from(opponent.position_y),
                        )) as u32,
                        advantage,
                        result: AttackResult::Whiff,
                        hit_count: 0,
                        first_hit_frame_index: None,
                        damage_dealt: 0,
                        opponent_damage: opponent.damage_percent,
                        roles: if neutral {
                            vec![AttackRole::Neutral]
                        } else {
                            Vec::new()
                        },
                        combo_position: None,
                        finish: None,
                        death_frame_index: None,
                    });
                    in_attack = true;
                }
            }
        } else {
            in_attack = false;
        }

        let Some(opponent_before) = i.checked_sub(1).and_then(|i| game.state(i, opponent_port))
        else {
            continue;
        };
        let captured = is_capture_state(opponent.action_state_id)
            && !is_capture_state(opponent_before.action_state_id);
        let damage = opponent
            .damage_percent
            .saturating_sub(opponent_before.damage_percent);
        if captured || damage > 0 || opponent.combo_hit_count > opponent_before.combo_hit_count {
            let index = attack_behind(game, &attacks, i, captured);
            hits.push(Hit {
                frame_index: i,
                attack: index,
            });
            let Some(attack) = index.map(|index| &mut attacks[index]) else {
                continue;
            };
            if attack.first_hit_frame_index.is_none() {
                attack.first_hit_frame_index = Some(i);
                attack.opponent_damage = opponent_before.damage_percent;
            }
            attack.result = AttackResult::Hit;
            attack.hit_count += 1;
            attack.damage_dealt += damage;
        } else if is_shield_stun_state(opponent.action_state_id)
            && (!is_shield_stun_state(opponent_before.action_state_id)
                || opponent.action_frame_counter < opponent_before.action_frame_counter)
        {
            if let Some(index) = attack_behind(game, &attacks, i, false) {
                if attacks[index].result == AttackResult::Whiff {
                    attacks[index].result = AttackResult::Shielded;
                }
            }
        }
    }

    mark_finishers(game, opponent_port, &hits, &mut attacks);
    mark_combos(game, opponent_port, &mut attacks);
    attacks
}

/// The attack that connected on this frame, out of one player's attacks so far.
fn attack_behind(
    game: &Game<'_>,
    attacks: &[Attack],
    frame_index: usize,
    captured: bool,
) -> Option<usize> {
    let latest = attacks.last()?;
    let still_out = |attack: &Attack| frame_index <= attack.end_frame_index + MELEE_GRACE_FRAMES;
    if matches!(latest.move_id, AttackMoveId::Fthrow | AttackMoveId::Bthrow) && still_out(latest) {
        return Some(attacks.len() - 1);
    }
    let hit_type = if captured {
        HitType::Grab
    } else {
        HitType::Attack
    };
    let source = attribute_opening_move(
        game.replay(),
        frame_index,
        latest.port,
        latest.opponent_port,
        hit_type,
    )?;
    let move_id = AttackMoveId::from_neutral(source.move_id)?;
    let index = attacks.iter().rposition(|a| a.move_id == move_id)?;
    let attack = &attacks[index];
    let reaches = if source.projectile_kind.is_some() {
        frame_index <= attack.start_frame_index + PROJECTILE_LIFETIME_FRAMES
    } else {
        still_out(attack)
    };
    reaches.then_some(index)
}

/// Gives each finisher its role. Runs before [`mark_combos`], which leaves finishers alone.
fn mark_finishers(game: &Game<'_>, victim_port: PortIndex, hits: &[Hit], attacks: &mut [Attack]) {
    if hits.is_empty() {
        return;
    }
    let replay = game.replay();
    let frame_count = replay.frames.len();
    let last_frame_index = frame_count.saturating_sub(1);
    let dies_at_end = last_stock_loss_unrecorded(replay, victim_port);
    let verdicts: Vec<_> = compute_recovery_verdict_spans(game)
        .iter()
        .filter(|span| {
            span.port == victim_port && span.kind == RecoveryVerdictEventKind::RecoveryVerdict
        })
        .collect();
    // The attack that sent them somewhere there is no way back from, while they are not back.
    let mut finisher: Option<usize> = None;

    for (k, hit) in hits.iter().enumerate() {
        let frame_index = hit.frame_index;
        let next_hit = hits.get(k + 1).map_or(frame_count, |next| next.frame_index);
        let mut regained_control = false;
        let mut safe = false;
        let mut died = false;
        let mut end = frame_index;
        for i in frame_index + 1..next_hit {
            let Some(state) = game.state(i, victim_port) else {
                continue;
            };
            end = i;
            if is_dead_or_respawning_state(state.action_state_id)
                || (i == last_frame_index && dies_at_end)
            {
                died = true;
                break;
            }
            if is_hitstun_state(state.action_state_id, state.hitstun_counter)
                || is_capture_state(state.action_state_id)
            {
                continue;
            }
            if state.grounded || is_ledge_grab_state(state.action_state_id) {
                safe = true;
                break;
            }
            regained_control = true;
        }
        // The hit that ends the match can land on its last frame.
        if frame_index == last_frame_index && dies_at_end {
            died = true;
        }

        if let (Some(index), None) = (hit.attack, finisher) {
            let verdict = verdicts
                .iter()
                .find(|span| {
                    span.verdict_frame_index > frame_index && span.verdict_frame_index <= end
                })
                .map(|span| span.verdict);
            let finish = if verdict == Some(RecoveryVerdict::Dead) {
                Some(FinishKind::NoReturn)
            } else {
                (died && !regained_control).then_some(FinishKind::Kill)
            };
            if let Some(finish) = finish {
                attacks[index].roles.push(AttackRole::Finisher);
                attacks[index].finish = Some(finish);
                finisher = Some(index);
            }
        }
        if let (true, Some(index)) = (died, finisher) {
            attacks[index].death_frame_index = Some(end);
        }
        if safe || died {
            finisher = None;
        }
    }
}

fn mark_combos(game: &Game<'_>, victim_port: PortIndex, attacks: &mut [Attack]) {
    for combo in compute_combos(game, 1) {
        if combo.victim_port != victim_port {
            continue;
        }
        let range = combo.start_frame_index..=combo.combo_end_frame_index;
        let mut inside: Vec<&mut Attack> = attacks
            .iter_mut()
            .filter(|a| {
                a.first_hit_frame_index
                    .is_some_and(|hit| range.contains(&hit))
            })
            .collect();
        inside.sort_by_key(|a| a.first_hit_frame_index);
        for (position, attack) in (1..).zip(inside) {
            attack.combo_position = Some(position);
            if position > 1 && attack.finish.is_none() {
                attack.roles.push(AttackRole::Combo);
            }
        }
    }
}

/// How many times each move was thrown.
pub type AttackCounts = BTreeMap<AttackMoveId, u32>;

/// One player's attacks by what they were used for. An attack with two roles is in both.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AttackDistribution {
    /// `None` without neutral analysis.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub neutral: Option<AttackCounts>,
    pub combo: AttackCounts,
    pub finisher: AttackCounts,
    /// Attacks with no role: missed edge guards, attacks thrown while losing, and so on.
    pub other: AttackCounts,
}

/// Counts one player's attacks by role and move.
#[must_use]
pub fn attack_distribution(attacks: &[Attack], port: PortIndex) -> AttackDistribution {
    let count = |matches: &dyn Fn(&Attack) -> bool| {
        let mut counts = AttackCounts::new();
        for attack in attacks.iter().filter(|a| a.port == port && matches(a)) {
            *counts.entry(attack.move_id).or_insert(0) += 1;
        }
        counts
    };
    let having = |role| count(&move |a: &Attack| a.roles.contains(&role));
    AttackDistribution {
        neutral: attacks
            .iter()
            .any(|a| a.advantage.is_some())
            .then(|| having(AttackRole::Neutral)),
        combo: having(AttackRole::Combo),
        finisher: having(AttackRole::Finisher),
        other: count(&|a| a.roles.is_empty()),
    }
}
