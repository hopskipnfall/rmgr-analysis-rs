//! Edge-guard and recovery situations, on the stages with Dream Land's ground in one-on-one matches.

use std::collections::BTreeSet;

use rmgr::{
    get_seated_ports, is_capture_state, is_dead_or_respawning_state, is_ledge_state, PortIndex,
    StateFrame,
};

use crate::game::Game;
use crate::match_end::lost_last_stock;
use crate::stage_geometry::{supports_neutral_analysis, DREAM_LAND_RIGHT_SLOPE};

// The danger zone is bounded by a diagonal from (2916, 58) to (3570, 4158), mirrored for the left
// side, plus the space below the stage: under its solid underside (|x| <= 2318, y < -1072) and deep
// below the cliff wall (y < -1400). Keeping the strip beside the cliff wall inside down to -1400
// leaves out deep ledge hangs (DK hangs around -948) and ledge-drop jumps (down to about -1318).
const ZONE_Y_LO: f64 = 58.0;
const ZONE_Y_HI: f64 = 4158.0;
const ZONE_X_AT_Y_LO: f64 = 2916.0;
const ZONE_X_AT_Y_HI: f64 = 3570.0;
const ZONE_Y_CLIFF_BOTTOM: f64 = -1400.0;

fn ledge_half_x() -> f64 {
    DREAM_LAND_RIGHT_SLOPE[0].x
}

/// The bottom of Dream Land's underside.
fn zone_y_bottom() -> f64 {
    DREAM_LAND_RIGHT_SLOPE[DREAM_LAND_RIGHT_SLOPE.len() - 1].y
}

/// Open offstage space, without the zone under the stage.
pub(crate) fn is_outside_diagonal_zone(x: f64, y: f64) -> bool {
    let t = ((y - ZONE_Y_LO) / (ZONE_Y_HI - ZONE_Y_LO)).clamp(0.0, 1.0);
    x.abs() > ZONE_X_AT_Y_LO + t * (ZONE_X_AT_Y_HI - ZONE_X_AT_Y_LO)
}

/// Whether a position is somewhere a fighter has to recover from.
pub(crate) fn is_outside_zone(x: f64, y: f64) -> bool {
    is_outside_diagonal_zone(x, y)
        || (y < zone_y_bottom() && x.abs() <= ledge_half_x())
        || y < ZONE_Y_CLIFF_BOTTOM
}

/// The right-hand side of the zone boundary in world units (mirror x for the left).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct RecoveryZoneBoundary {
    pub x_at_low: f64,
    pub y_low: f64,
    pub x_at_high: f64,
    pub y_high: f64,
    pub x_ledge_half: f64,
    pub y_bottom: f64,
    pub y_cliff_bottom: f64,
}

/// The boundary edge-guard situations are judged by, for drawing it. `None` on stages without
/// Dream Land's ground.
#[must_use]
pub fn recovery_zone_boundary(stage_id: Option<u8>) -> Option<RecoveryZoneBoundary> {
    supports_neutral_analysis(stage_id).then(|| RecoveryZoneBoundary {
        x_at_low: ZONE_X_AT_Y_LO,
        y_low: ZONE_Y_LO,
        x_at_high: ZONE_X_AT_Y_HI,
        y_high: ZONE_Y_HI,
        x_ledge_half: ledge_half_x(),
        y_bottom: zone_y_bottom(),
        y_cliff_bottom: ZONE_Y_CLIFF_BOTTOM,
    })
}

/// CliffCatch, CliffWait, CliffQuick and CliffSlow.
const fn is_ledge_grabbed_state(id: u16) -> bool {
    matches!(id, 0x54 | 0x55 | 0x56 | 0x59)
}

/// Tumble, FallSpecial and CeilingBonk mean a fighter is recovering even if no hit was seen.
const fn is_forced_recovery_state(id: u16) -> bool {
    matches!(id, 0x39 | 0x3a | 0x42)
}

/// How long a fighter must stay grounded and unhit to count as back on stage (0.5 s).
const RECOVERY_GROUNDED_FRAMES: u32 = 30;

/// Below this even a fighter who was never hit is recovering. Well under the stage's underside, so
/// that ledge stalls and multi-jump dips off the ledge do not count.
const VOLUNTARY_DEEP_OFFSTAGE_Y: f64 = -1500.0;

/// What happened in the recovery timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum EdgeGuardEventKind {
    SituationEntered,
    RecoverySuccess,
    RecoveryFailure,
}

/// One entry in the edge-guard and recovery timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct EdgeGuardEvent {
    /// The recorded frame number.
    pub frame: i32,
    /// The index into the replay's frames.
    pub frame_index: usize,
    pub kind: EdgeGuardEventKind,
    pub recovering_port: PortIndex,
    pub edge_guarding_port: PortIndex,
    /// On the event that closes a situation: the match ended in the middle of it with neither
    /// player losing a stock, so `kind` is only a placeholder. Stats leave the situation out.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub unresolved: bool,
}

/// Whether the fighter is in hitstun. The counter keeps stale values in other states, so it only
/// counts in the damage states.
#[must_use]
pub fn is_hitstun_state(action_state_id: u16, hitstun_counter: u16) -> bool {
    match action_state_id {
        0x25..=0x37 | 0x39 => hitstun_counter > 0,
        0x38 => true,
        _ => false,
    }
}

fn in_hitstun(state: &StateFrame) -> bool {
    is_hitstun_state(state.action_state_id, state.hitstun_counter)
}

fn position(state: &StateFrame) -> (f64, f64) {
    (f64::from(state.position_x), f64::from(state.position_y))
}

fn outside(state: &StateFrame) -> bool {
    let (x, y) = position(state);
    is_outside_zone(x, y)
}

/// An open situation. `recovering` indexes the two seated ports.
struct Situation {
    recovering: usize,
    /// Frames on the ground and unhit since landing. A voluntary jump does not reset it: leaving
    /// the ground on purpose shows control, not danger.
    safe_frame_streak: u32,
    has_touched_ground: bool,
    recovering_stocks_at_entry: i8,
    edge_guarding_stocks_at_entry: i8,
}

impl Situation {
    /// How the situation ends on this frame, if it does.
    fn step(
        &mut self,
        recovering: &StateFrame,
        edge_guarding: &StateFrame,
    ) -> Option<EdgeGuardEventKind> {
        use EdgeGuardEventKind::{RecoveryFailure, RecoverySuccess};

        // The death animation runs for a long time before the stock count drops.
        if is_dead_or_respawning_state(recovering.action_state_id)
            || recovering.stocks_remaining < self.recovering_stocks_at_entry
        {
            return Some(RecoveryFailure);
        }
        if is_dead_or_respawning_state(edge_guarding.action_state_id)
            || edge_guarding.stocks_remaining < self.edge_guarding_stocks_at_entry
            || is_ledge_grabbed_state(recovering.action_state_id)
        {
            return Some(RecoverySuccess);
        }

        // A grab is not hitstun, but is no safer. Either one also undoes the landing, so that the
        // clock cannot resume in mid-air when it ends.
        if in_hitstun(recovering) || is_capture_state(recovering.action_state_id) {
            self.safe_frame_streak = 0;
            self.has_touched_ground = false;
            return None;
        }
        self.has_touched_ground |= recovering.grounded;
        if self.has_touched_ground {
            self.safe_frame_streak += 1;
            if self.safe_frame_streak >= RECOVERY_GROUNDED_FRAMES {
                return Some(RecoverySuccess);
            }
        }
        None
    }
}

/// Every edge-guard and recovery event of a match. Empty unless it is one-on-one on a stage with
/// Dream Land's ground.
pub fn compute_edge_guard_events<'g>(game: &'g Game<'_>) -> &'g [EdgeGuardEvent] {
    game.edge_guard_events.get_or_init(|| find_events(game))
}

fn find_events(game: &Game<'_>) -> Vec<EdgeGuardEvent> {
    let replay = game.replay();
    let mut events = Vec::new();
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    if !supports_neutral_analysis(stage_id) {
        return events;
    }
    let ports = get_seated_ports(replay);
    let &[port_a, port_b] = ports.as_slice() else {
        return events;
    };
    let ports = [port_a, port_b];

    let mut situation: Option<Situation> = None;
    let mut last_hitstun_frame: [Option<usize>; 2] = [None; 2];
    // Whether each fighter was hit or grabbed since it was last safe, so that jumping out after an
    // opponent does not by itself open a situation.
    let mut in_danger = [false; 2];

    for (i, frame) in replay.frames.iter().enumerate() {
        let state = |port| frame.port(port).and_then(|data| data.state.as_ref());
        let (Some(a), Some(b)) = (state(port_a), state(port_b)) else {
            continue;
        };
        let posts = [a, b];
        let hitstun = posts.map(in_hitstun);
        let capture = posts.map(|s| is_capture_state(s.action_state_id));
        let dead = posts.map(|s| is_dead_or_respawning_state(s.action_state_id));
        let on_ledge = posts.map(|s| is_ledge_state(s.action_state_id));

        for side in 0..2 {
            if hitstun[side] {
                last_hitstun_frame[side] = Some(i);
            }
            if dead[side] || on_ledge[side] {
                in_danger[side] = false;
            } else if hitstun[side] || capture[side] {
                in_danger[side] = true;
            } else if posts[side].grounded && !outside(posts[side]) {
                in_danger[side] = false;
            }
        }

        let event = |kind, recovering: usize| EdgeGuardEvent {
            frame: frame.frame,
            frame_index: i,
            kind,
            recovering_port: ports[recovering],
            edge_guarding_port: ports[1 - recovering],
            unresolved: false,
        };

        if let Some(open) = &mut situation {
            let recovering = open.recovering;
            if let Some(kind) = open.step(posts[recovering], posts[1 - recovering]) {
                events.push(event(kind, recovering));
                situation = None;
            }
            continue;
        }

        if dead[0] || dead[1] {
            continue;
        }
        // Forced: put in danger, or helpless.
        let forced =
            [0, 1].map(|s| in_danger[s] || is_forced_recovery_state(posts[s].action_state_id));
        let eligible = [0, 1].map(|s| {
            let y = f64::from(posts[s].position_y);
            let deep = (y < zone_y_bottom() && posts[s].jumps_remaining == 0)
                || y < VOLUNTARY_DEEP_OFFSTAGE_Y;
            outside(posts[s]) && !hitstun[s] && !on_ledge[s] && !capture[s] && (forced[s] || deep)
        });
        let recovering = match eligible {
            // Prefer the one in danger over a voluntary chase, then the one hit last.
            [true, true] if forced[0] != forced[1] => usize::from(!forced[0]),
            [true, true] => usize::from(last_hitstun_frame[0] < last_hitstun_frame[1]),
            [true, false] if !hitstun[1] => 0,
            [false, true] if !hitstun[0] => 1,
            _ => continue,
        };

        situation = Some(Situation {
            recovering,
            safe_frame_streak: 0,
            has_touched_ground: false,
            recovering_stocks_at_entry: posts[recovering].stocks_remaining,
            edge_guarding_stocks_at_entry: posts[1 - recovering].stocks_remaining,
        });
        events.push(event(EdgeGuardEventKind::SituationEntered, recovering));
    }

    // Still open when the replay ends: the recording stops the moment the last stock is lost, so
    // only the match result says whose it was.
    if let (Some(open), Some(last)) = (situation, replay.frames.last()) {
        let recovering_port = ports[open.recovering];
        let edge_guarding_port = ports[1 - open.recovering];
        let recovering_eliminated = lost_last_stock(replay, recovering_port);
        let edge_guarding_eliminated = lost_last_stock(replay, edge_guarding_port);
        events.push(EdgeGuardEvent {
            frame: last.frame,
            frame_index: replay.frames.len() - 1,
            kind: if edge_guarding_eliminated && !recovering_eliminated {
                EdgeGuardEventKind::RecoverySuccess
            } else {
                EdgeGuardEventKind::RecoveryFailure
            },
            recovering_port,
            edge_guarding_port,
            unresolved: !recovering_eliminated && !edge_guarding_eliminated,
        });
    }

    events
}

/// How one port fared when it was the one recovering.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct EdgeGuardStats {
    pub recovery_situations: u32,
    pub recovery_successes: u32,
}

/// Counts a port's recoveries. `exclude_entered_frame_indices` drops whole situations by the frame
/// index they were entered on, such as those that could not be survived.
#[must_use]
pub fn compute_edge_guard_stats(
    events: &[EdgeGuardEvent],
    port: PortIndex,
    exclude_entered_frame_indices: Option<&BTreeSet<usize>>,
) -> EdgeGuardStats {
    let excluded = |index| exclude_entered_frame_indices.is_some_and(|set| set.contains(&index));
    let mut stats = EdgeGuardStats::default();
    // Situations never overlap, so a resolution belongs to the last one entered.
    let mut entered = None;
    for (i, event) in events.iter().enumerate() {
        if event.unresolved || events.get(i + 1).is_some_and(|next| next.unresolved) {
            continue;
        }
        match event.kind {
            EdgeGuardEventKind::SituationEntered => {
                entered = Some(event.frame_index);
                if !excluded(event.frame_index) && event.recovering_port == port {
                    stats.recovery_situations += 1;
                }
            }
            EdgeGuardEventKind::RecoverySuccess => {
                if !entered.is_some_and(excluded) && event.recovering_port == port {
                    stats.recovery_successes += 1;
                }
            }
            EdgeGuardEventKind::RecoveryFailure => {}
        }
    }
    stats
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;
    use crate::test_support::{check_calls, json};

    #[test]
    fn zones_match_the_recorded_calls() {
        // The rest are public: see the conformance tests.
        let skipped = [
            "computeEdgeGuardEvents",
            "computeEdgeGuardStats",
            "recoveryZoneBoundary",
        ];
        check_calls("edgeGuard", &skipped, |call| {
            Some(json(match call.name.as_str() {
                "isOutsideZone" => is_outside_zone(call.num(0), call.num(1)),
                "isOutsideDiagonalZone" => is_outside_diagonal_zone(call.num(0), call.num(1)),
                _ => return None,
            }))
        });
    }
}
