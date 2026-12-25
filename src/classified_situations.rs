//! Edge-guard situations annotated with the recovery model's verdicts: which could not be survived,
//! which missed a ledge hog and which may have saved the opponent by accident.
//!
//! Only a dead verdict is trusted as a claim: telling apart reaching the stage and only reaching the
//! ledge would take matchup knowledge, so both count as contestable.

use std::collections::BTreeSet;

use rmgr::{is_ledge_state, PortIndex, Replay};

use crate::edge_guard::{compute_edge_guard_events, EdgeGuardEvent, EdgeGuardEventKind};
use crate::game::Game;
use crate::js;
use crate::recovery_heuristics::RecoveryVerdict;
use crate::recovery_verdicts::{
    compute_recovery_verdict_spans, RecoveryVerdictEventKind, VerdictSpan,
};
use crate::stage_geometry::LedgeSide;

/// What the model made of a situation when it opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum SituationCategory {
    /// The fighter could not survive unless the opponent interfered.
    Hopeless,
    /// The fighter could reach the stage or the ledge.
    Contestable,
    /// No verdict.
    Unclassified,
}

impl From<Option<RecoveryVerdict>> for SituationCategory {
    fn from(verdict: Option<RecoveryVerdict>) -> Self {
        match verdict {
            Some(RecoveryVerdict::Dead) => Self::Hopeless,
            Some(RecoveryVerdict::ReachesStage | RecoveryVerdict::DeadIfLedgeOccupied) => {
                Self::Contestable
            }
            Some(RecoveryVerdict::NotImplemented) | None => Self::Unclassified,
        }
    }
}

/// One finished edge-guard situation and what the model says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ClassifiedSituation {
    pub recovering_port: PortIndex,
    pub edge_guarding_port: PortIndex,
    pub entered_frame_index: usize,
    pub resolution_frame_index: usize,
    /// Recovery success or failure.
    pub resolution_kind: EdgeGuardEventKind,
    /// The match ended in the middle of it with neither player losing a stock.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub unresolved: bool,
    /// The verdict when the situation opened.
    pub entry_verdict: Option<RecoveryVerdict>,
    /// The verdict on the recovering player's last jump during the situation.
    pub jump_verdict: Option<RecoveryVerdict>,
    pub category: SituationCategory,
    /// Whether the edge guarder held the contested ledge at any point.
    pub edge_guarder_held_ledge: bool,
    /// Only the ledge was reachable, it was left free, and the recovering player took it.
    pub missed_ledge_hog_opportunity: bool,
    /// It should have been unsurvivable, a hit connected, and the recovering player lived. Worth a
    /// look, not proof that the hit saved them.
    pub possible_accidental_save: bool,
    /// The damage the recovering player gained over the situation, throws included.
    pub damage_dealt_by_guarder: u32,
    /// Whether the edge guarder was hit during the situation.
    pub edge_guarder_was_hit: bool,
}

/// CliffCatch and CliffWait, as opposed to getup animations.
const fn is_ledge_hang_state(id: u16) -> bool {
    matches!(id, 0x54 | 0x55)
}

/// Where to look for the edge guarder holding the ledge.
struct LedgeContest<'a> {
    replay: &'a Replay,
    recovering_port: PortIndex,
    edge_guarding_port: PortIndex,
    to_frame_index: usize,
}

impl LedgeContest<'_> {
    /// Whether the edge guarder held the ledge on the recovering player's side from
    /// `from_frame_index` on. Finishing a getup that was already under way does not count.
    fn held_from(
        &self,
        from_frame_index: usize,
        recovering_x: f64,
        target_side: Option<LedgeSide>,
    ) -> bool {
        let guarder_at = |i: usize| {
            let frame = self.replay.frames.get(i)?;
            frame.port(self.edge_guarding_port)?.state.as_ref()
        };
        let target_sign = target_side.map(|side| match side {
            LedgeSide::Left => -1.0,
            LedgeSide::Right => 1.0,
        });
        let entry_side = target_sign.unwrap_or_else(|| js::sign(recovering_x));
        let mut carrying_earlier_ledge = from_frame_index
            .checked_sub(1)
            .and_then(guarder_at)
            .is_some_and(|state| is_ledge_state(state.action_state_id));

        let Some(last) = self.replay.frames.len().checked_sub(1) else {
            return false;
        };
        for i in from_frame_index..=self.to_frame_index.min(last) {
            let Some(guarder) = guarder_at(i).filter(|s| is_ledge_state(s.action_state_id)) else {
                carrying_earlier_ledge = false;
                continue;
            };
            let guarder_side = js::sign(f64::from(guarder.position_x));
            if guarder_side != 0.0 {
                let recovering_side = target_sign.unwrap_or_else(|| {
                    self.replay.frames[i]
                        .port(self.recovering_port)
                        .and_then(|data| data.state.as_ref())
                        .filter(|s| !s.grounded && s.position_x != 0.0)
                        .map_or(entry_side, |s| js::sign(f64::from(s.position_x)))
                });
                if recovering_side != 0.0 && guarder_side != recovering_side {
                    continue;
                }
            }
            if is_ledge_hang_state(guarder.action_state_id) || !carrying_earlier_ledge {
                return true;
            }
        }
        false
    }
}

fn damage_at(replay: &Replay, index: usize, port: PortIndex) -> Option<u32> {
    let state = replay.frames.get(index)?.port(port)?.state.as_ref()?;
    Some(state.damage_percent)
}

fn x_at(replay: &Replay, index: usize, port: PortIndex) -> Option<f64> {
    let state = replay.frames.get(index)?.port(port)?.state.as_ref()?;
    Some(f64::from(state.position_x))
}

/// Whether the port's damage went up on any frame of the window. This catches throws and trades,
/// which per-hit extraction does not.
fn took_damage_in_window(replay: &Replay, port: PortIndex, from: usize, to: usize) -> bool {
    let end = to.saturating_add(1).min(replay.frames.len());
    (from.max(1)..end).any(|i| {
        matches!(
            (damage_at(replay, i - 1, port), damage_at(replay, i, port)),
            (Some(prev), Some(curr)) if curr > prev
        )
    })
}

/// Every finished situation of a match with its verdicts.
pub fn compute_classified_situations<'g>(game: &'g Game<'_>) -> &'g [ClassifiedSituation] {
    game.classified_situations.get_or_init(|| {
        let events = compute_edge_guard_events(game);
        if events.is_empty() {
            return Vec::new();
        }
        let spans = compute_recovery_verdict_spans(game);
        events
            .windows(2)
            .filter(|pair| {
                pair[0].kind == EdgeGuardEventKind::SituationEntered
                    && pair[1].kind != EdgeGuardEventKind::SituationEntered
            })
            .map(|pair| classify_situation(game.replay(), spans, &pair[0], &pair[1]))
            .collect()
    })
}

fn classify_situation(
    replay: &Replay,
    spans: &[VerdictSpan],
    entered: &EdgeGuardEvent,
    resolution: &EdgeGuardEvent,
) -> ClassifiedSituation {
    let recovering_port = entered.recovering_port;
    let edge_guarding_port = entered.edge_guarding_port;
    let from = entered.frame_index;
    let to = resolution.frame_index;
    let of_recovering = || spans.iter().filter(|s| s.port == recovering_port);
    let computed_inside = |s: &VerdictSpan| (from..=to).contains(&s.verdict_frame_index);

    // The verdict and the situation start independently, so one computed before the situation
    // opened counts if it was still held then.
    let entry_span = of_recovering().find(|s| {
        s.kind == RecoveryVerdictEventKind::RecoveryVerdict
            && s.verdict_frame_index <= to
            && s.hold_end_frame_index >= from
    });
    // A jump from before the situation is not a jump during it.
    let jump_span = of_recovering()
        .rfind(|s| s.kind == RecoveryVerdictEventKind::JumpedVerdict && computed_inside(s));
    let entry_verdict = entry_span.map(|s| s.verdict);

    let contest = LedgeContest {
        replay,
        recovering_port,
        edge_guarding_port,
        to_frame_index: to,
    };
    let entry_x = x_at(replay, from, recovering_port).unwrap_or(0.0);
    let edge_guarder_held_ledge = contest.held_from(from, entry_x, entry_span.map(|s| s.side));
    let edge_guarder_was_hit = took_damage_in_window(replay, edge_guarding_port, from, to);

    let survived = resolution.kind == EdgeGuardEventKind::RecoverySuccess;
    // Later verdicts count too, so that one going dead mid-situation is caught. Only hits from the
    // unsurvivable verdict on do: an earlier one is what made it so. A hit on either side counts,
    // as a recovering player can reset its own recovery by hitting the edge guarder.
    let possible_accidental_save = survived
        && entry_span
            .into_iter()
            .chain(of_recovering().filter(|s| Some(*s) != entry_span && computed_inside(s)))
            .any(|span| {
                let start = from.max(span.verdict_frame_index);
                let unsurvivable = match span.verdict {
                    RecoveryVerdict::Dead => true,
                    RecoveryVerdict::DeadIfLedgeOccupied => contest.held_from(
                        start,
                        x_at(replay, start, recovering_port).unwrap_or(entry_x),
                        Some(span.side),
                    ),
                    _ => false,
                };
                unsurvivable
                    && (took_damage_in_window(replay, edge_guarding_port, start, to)
                        || took_damage_in_window(replay, recovering_port, start, to))
            });

    let escaped_via_ledge = survived
        && replay
            .frames
            .get(to)
            .and_then(|frame| frame.port(recovering_port))
            .and_then(|data| data.state.as_ref())
            .is_some_and(|state| is_ledge_state(state.action_state_id));
    // Only when the ledge decided it from the start: later on, holding it is often not an option.
    let missed_ledge_hog_opportunity = !possible_accidental_save
        && entry_verdict == Some(RecoveryVerdict::DeadIfLedgeOccupied)
        && !edge_guarder_held_ledge
        && escaped_via_ledge;

    let start_damage = damage_at(replay, from, recovering_port).unwrap_or(0);
    let end_damage = damage_at(replay, to, recovering_port).unwrap_or(start_damage);

    ClassifiedSituation {
        recovering_port,
        edge_guarding_port,
        entered_frame_index: from,
        resolution_frame_index: to,
        resolution_kind: resolution.kind,
        unresolved: resolution.unresolved,
        entry_verdict,
        jump_verdict: jump_span.map(|s| s.verdict),
        category: entry_verdict.into(),
        edge_guarder_held_ledge,
        missed_ledge_hog_opportunity,
        possible_accidental_save,
        damage_dealt_by_guarder: end_damage.saturating_sub(start_damage),
        edge_guarder_was_hit,
    }
}

/// The frames on which the hopeless situations were entered, to leave them out of
/// [`compute_edge_guard_stats`](crate::detectors::compute_edge_guard_stats).
#[must_use]
pub fn hopeless_entered_frame_indices(situations: &[ClassifiedSituation]) -> BTreeSet<usize> {
    situations
        .iter()
        .filter(|s| s.category == SituationCategory::Hopeless)
        .map(|s| s.entered_frame_index)
        .collect()
}

/// A flag raised on a situation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum ClassifiedSituationEventKind {
    MissedLedgeHog,
    PossibleAccidentalSave,
}

/// A log entry for a flagged situation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ClassifiedSituationEvent {
    /// The recorded frame number at the resolution, the first point at which the flag is known.
    pub frame: i32,
    pub frame_index: usize,
    pub kind: ClassifiedSituationEventKind,
    pub recovering_port: PortIndex,
    pub edge_guarding_port: PortIndex,
}

/// One event per flagged situation.
#[must_use]
pub fn compute_classified_situation_events(game: &Game<'_>) -> Vec<ClassifiedSituationEvent> {
    compute_classified_situations(game)
        .iter()
        .filter_map(|s| {
            let kind = if s.missed_ledge_hog_opportunity {
                ClassifiedSituationEventKind::MissedLedgeHog
            } else if s.possible_accidental_save {
                ClassifiedSituationEventKind::PossibleAccidentalSave
            } else {
                return None;
            };
            Some(ClassifiedSituationEvent {
                frame: game.replay().frames.get(s.resolution_frame_index)?.frame,
                frame_index: s.resolution_frame_index,
                kind,
                recovering_port: s.recovering_port,
                edge_guarding_port: s.edge_guarding_port,
            })
        })
        .collect()
}

/// The points each outcome of an edge guard is worth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeGuardEffectivenessScores {
    pub kill: i32,
    /// At least 35% dealt without a kill.
    pub damage_high: i32,
    /// At least 17%.
    pub damage_mid: i32,
    /// Roughly one hit.
    pub damage_low: i32,
    pub no_damage: i32,
    /// A free kill left on the table.
    pub missed_ledge_hog: i32,
    pub accidental_save: i32,
    /// Added when the recovering player also got away; it costs nothing on the way to a kill.
    pub hit_by_recovering_player: i32,
}

pub const EDGE_GUARD_EFFECTIVENESS_SCORE: EdgeGuardEffectivenessScores =
    EdgeGuardEffectivenessScores {
        kill: 100,
        damage_high: 70,
        damage_mid: 45,
        damage_low: 20,
        no_damage: 0,
        missed_ledge_hog: -10,
        accidental_save: -50,
        hit_by_recovering_player: -15,
    };

const DAMAGE_HIGH_THRESHOLD: u32 = 35;
const DAMAGE_MID_THRESHOLD: u32 = 17;

/// The outcome a situation's score comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum EdgeGuardEffectivenessTier {
    Kill,
    DamageHigh,
    DamageMid,
    DamageLow,
    NoDamage,
    MissedLedgeHog,
    AccidentalSave,
    /// A hopeless situation that ended as expected, or one the end of the match cut off.
    Unscored,
}

#[must_use]
pub fn edge_guard_effectiveness_tier(
    situation: &ClassifiedSituation,
) -> EdgeGuardEffectivenessTier {
    use EdgeGuardEffectivenessTier as Tier;
    let damage = situation.damage_dealt_by_guarder;
    match situation {
        s if s.unresolved => Tier::Unscored,
        s if s.missed_ledge_hog_opportunity => Tier::MissedLedgeHog,
        s if s.possible_accidental_save => Tier::AccidentalSave,
        s if s.category == SituationCategory::Hopeless => Tier::Unscored,
        s if s.resolution_kind == EdgeGuardEventKind::RecoveryFailure => Tier::Kill,
        _ if damage >= DAMAGE_HIGH_THRESHOLD => Tier::DamageHigh,
        _ if damage >= DAMAGE_MID_THRESHOLD => Tier::DamageMid,
        _ if damage > 0 => Tier::DamageLow,
        _ => Tier::NoDamage,
    }
}

/// A situation's score, or `None` if nothing was being tested. An unclassified situation is scored
/// like a contestable one.
#[must_use]
pub fn edge_guard_effectiveness_score(situation: &ClassifiedSituation) -> Option<i32> {
    use EdgeGuardEffectivenessTier as Tier;
    let scores = EDGE_GUARD_EFFECTIVENESS_SCORE;
    let base = match edge_guard_effectiveness_tier(situation) {
        Tier::Kill => scores.kill,
        Tier::DamageHigh => scores.damage_high,
        Tier::DamageMid => scores.damage_mid,
        Tier::DamageLow => scores.damage_low,
        Tier::NoDamage => scores.no_damage,
        Tier::MissedLedgeHog => scores.missed_ledge_hog,
        Tier::AccidentalSave => scores.accidental_save,
        Tier::Unscored => return None,
    };
    let got_away = situation.resolution_kind != EdgeGuardEventKind::RecoveryFailure;
    Some(if situation.edge_guarder_was_hit && got_away {
        base + scores.hit_by_recovering_player
    } else {
        base
    })
}

/// The average score of the situations `port` was edge guarding. `None` if none could be scored.
#[must_use]
pub fn average_edge_guard_effectiveness(
    situations: &[ClassifiedSituation],
    port: PortIndex,
) -> Option<f64> {
    let scores: Vec<i32> = situations
        .iter()
        .filter(|s| s.edge_guarding_port == port)
        .filter_map(edge_guard_effectiveness_score)
        .collect();
    let total: f64 = scores.iter().map(|&s| f64::from(s)).sum();
    (!scores.is_empty()).then_some(total / scores.len() as f64)
}

/// A letter for an average score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum EdgeGuardEffectivenessGrade {
    S,
    A,
    B,
    C,
    D,
    F,
}

/// S is all kills; F is a negative average, where something went wrong.
#[must_use]
pub fn edge_guard_effectiveness_grade(average_score: f64) -> EdgeGuardEffectivenessGrade {
    use EdgeGuardEffectivenessGrade as Grade;
    match average_score {
        s if s >= 100.0 => Grade::S,
        s if s >= 70.0 => Grade::A,
        s if s >= 45.0 => Grade::B,
        s if s >= 20.0 => Grade::C,
        s if s >= 0.0 => Grade::D,
        _ => Grade::F,
    }
}
