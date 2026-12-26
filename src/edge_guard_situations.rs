//! Each finished edge guard with the recovering player's path through it, for reviewing them.

use rmgr::{is_dead_or_respawning_state, PortIndex, Replay};

use crate::classified_situations::{
    compute_classified_situations, edge_guard_effectiveness_tier, EdgeGuardEffectivenessTier,
};
use crate::edge_guard::{compute_edge_guard_events, is_hitstun_state, EdgeGuardEventKind};
use crate::game::Game;
use crate::recovery_heuristics::RecoveryVerdict;
use crate::recovery_verdicts::classify_state;
use crate::stage_geometry::supports_neutral_analysis;

/// The recovering fighter on one frame of a situation.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct RecoveryTrajectoryPoint {
    /// Frames since the situation began.
    pub rel_frame: usize,
    pub x: f64,
    pub y: f64,
    /// 1 right, -1 left.
    pub facing: i32,
    pub action_state_id: u16,
    pub is_airborne: bool,
    pub in_hitstun: bool,
}

/// Whether an edge guard worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum SituationOutcome {
    /// The recovering player was KO'd.
    Success,
    /// The recovering player got back.
    Fail,
}

/// One finished edge-guard situation.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct EdgeGuardSituation {
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    pub outcome: SituationOutcome,
    /// A finer reading than `outcome`.
    pub effectiveness_tier: EdgeGuardEffectivenessTier,
    pub edge_guarder_was_hit: bool,
    pub start_x: f64,
    pub start_y: f64,
    pub jumps_at_entry: u8,
    pub stocks_remaining: i8,
    pub damage_at_entry: u32,
    pub trajectory: Vec<RecoveryTrajectoryPoint>,
}

/// Jumps the recovering fighter had when the situation starting on `frame_index` began. `None` if
/// there is no such frame.
#[must_use]
pub fn jumps_at_recovery_start(replay: &Replay, port: PortIndex, frame_index: usize) -> Option<u8> {
    let state = |index: usize| replay.frames.get(index)?.port(port)?.state.as_ref();
    let jumps = state(frame_index)?.jumps_remaining;
    // A jump buffered out of hitstun is already spent on the first frame, so it still counts.
    let prev = frame_index
        .checked_sub(1)
        .and_then(state)
        .filter(|p| !p.grounded);
    Some(prev.map_or(jumps, |p| jumps.max(p.jumps_remaining)))
}

/// The finished situations where `edge_guarding_port` guards `recovering_port`, leaving out
/// unresolved ones and those where the recovering player was already dead at entry. Positions are
/// as recorded.
#[must_use]
pub fn find_edge_guard_situations(
    game: &Game<'_>,
    edge_guarding_port: PortIndex,
    recovering_port: PortIndex,
) -> Vec<EdgeGuardSituation> {
    let replay = game.replay();
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    if !supports_neutral_analysis(stage_id) {
        return Vec::new();
    }
    let events = compute_edge_guard_events(game);
    if events.is_empty() {
        return Vec::new();
    }
    let classified = compute_classified_situations(game);
    let state = |index: usize| {
        let frame = replay.frames.get(index)?;
        frame.port(recovering_port)?.state.as_ref()
    };

    let mut situations = Vec::new();
    let mut open = None;
    for event in events {
        if event.recovering_port != recovering_port
            || event.edge_guarding_port != edge_guarding_port
        {
            continue;
        }
        if event.kind == EdgeGuardEventKind::SituationEntered {
            open = Some(event.frame_index);
            continue;
        }
        let Some(start) = open.take() else { continue };
        if event.unresolved {
            continue;
        }
        let Some(entry) = state(start) else { continue };
        // Already dead at entry, or past saving: no edge guard to speak of. A verdict that hinges
        // on the ledge stays, as guarding it is the point.
        if is_dead_or_respawning_state(entry.action_state_id)
            || classify_state(replay, entry) == Some(RecoveryVerdict::Dead)
        {
            continue;
        }

        let outcome = if event.kind == EdgeGuardEventKind::RecoveryFailure {
            SituationOutcome::Success
        } else {
            SituationOutcome::Fail
        };
        let classified = classified.iter().find(|c| c.entered_frame_index == start);
        let effectiveness_tier = match (classified, outcome) {
            (Some(situation), _) => edge_guard_effectiveness_tier(situation),
            (None, SituationOutcome::Success) => EdgeGuardEffectivenessTier::Kill,
            (None, SituationOutcome::Fail) => EdgeGuardEffectivenessTier::NoDamage,
        };
        let end = start.max(event.frame_index);
        let trajectory = (start..=end)
            .filter_map(|i| {
                let s = state(i)?;
                Some(RecoveryTrajectoryPoint {
                    rel_frame: i - start,
                    x: f64::from(s.position_x),
                    y: f64::from(s.position_y),
                    facing: s.facing_direction,
                    action_state_id: s.action_state_id,
                    is_airborne: !s.grounded,
                    in_hitstun: is_hitstun_state(s.action_state_id, s.hitstun_counter),
                })
            })
            .collect();

        situations.push(EdgeGuardSituation {
            start_frame_index: start,
            end_frame_index: end,
            outcome,
            effectiveness_tier,
            edge_guarder_was_hit: classified.is_some_and(|c| c.edge_guarder_was_hit),
            start_x: f64::from(entry.position_x),
            start_y: f64::from(entry.position_y),
            jumps_at_entry: jumps_at_recovery_start(replay, recovering_port, start).unwrap_or(0),
            stocks_remaining: entry.stocks_remaining,
            damage_at_entry: entry.damage_percent,
            trajectory,
        });
    }

    situations
}
