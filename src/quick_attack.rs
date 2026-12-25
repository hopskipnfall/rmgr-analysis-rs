//! The paths of Pikachu's Quick Attack.

use std::ops::RangeInclusive;

use rmgr::{is_pikachu_character, ActionStateId, PortIndex, Replay, StateFrame};

use crate::action_states::is_quick_attack_state;
use crate::character_sizes::character_size;
use crate::game::Game;

use from_edge_guard::{compute_edge_guard_events, EdgeGuardEventKind};

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QuickAttackPoint {
    pub x: f64,
    pub y: f64,
}

/// One Quick Attack, with the way there if it was part of a recovery. Points are at mid-body.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct QuickAttackPath {
    /// Counts from 1.
    pub index: u32,
    pub port: PortIndex,
    pub start_frame: i32,
    pub start_frame_index: usize,
    pub end_frame: i32,
    pub end_frame_index: usize,
    /// The start of the recovery situation.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub recovery_start_frame: Option<i32>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub recovery_start_frame_index: Option<usize>,
    /// The midair jump before the Up-B.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub jump_frame: Option<i32>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub jump_frame_index: Option<usize>,
    /// From the start of the recovery to the jump, or to the Up-B without one.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pre_jump_points: Option<Vec<QuickAttackPoint>>,
    /// From the jump to the Up-B.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub jump_points: Option<Vec<QuickAttackPoint>>,
    /// From the start of the recovery to the Up-B.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pre_up_b_points: Option<Vec<QuickAttackPoint>>,
    pub points: Vec<QuickAttackPoint>,
    pub zip_count: u32,
}

/// Frame index ranges in which a port was recovering.
fn recovery_windows(game: &Game<'_>, port: PortIndex) -> Vec<RangeInclusive<usize>> {
    let mut windows = Vec::new();
    let mut start = None;
    for event in compute_edge_guard_events(game)
        .iter()
        .filter(|e| e.recovering_port == port)
    {
        match event.kind {
            EdgeGuardEventKind::SituationEntered => {
                if let Some(open) = start.replace(event.frame_index) {
                    windows.push(open..=event.frame_index);
                }
            }
            EdgeGuardEventKind::RecoverySuccess | EdgeGuardEventKind::RecoveryFailure => {
                if let Some(open) = start.take() {
                    windows.push(open..=event.frame_index);
                }
            }
        }
    }
    if let Some(open) = start {
        windows.push(open..=game.replay().frames.len().saturating_sub(1));
    }
    windows
}

fn state_at(replay: &Replay, index: usize, port: PortIndex) -> Option<&StateFrame> {
    replay.frames.get(index)?.port(port)?.state.as_ref()
}

fn mid_body(state: &StateFrame, half_height: f64) -> QuickAttackPoint {
    QuickAttackPoint {
        x: f64::from(state.position_x),
        y: f64::from(state.position_y) + half_height,
    }
}

/// A Quick Attack still under way.
struct Flight {
    start_frame: i32,
    start_frame_index: usize,
    points: Vec<QuickAttackPoint>,
    zips: u32,
}

/// The finished path, or `None` if it is too short, or `recovery_only` and it was no recovery.
fn finish(
    replay: &Replay,
    port: PortIndex,
    half_height: f64,
    windows: &[RangeInclusive<usize>],
    recovery_only: bool,
    flight: Flight,
    end_frame_index: usize,
) -> Option<QuickAttackPath> {
    if flight.points.len() < 2 {
        return None;
    }
    let up_b = flight.start_frame_index;
    let window = windows
        .iter()
        .find(|w| up_b + 10 >= *w.start() && up_b <= *w.end() + 10);
    if recovery_only && window.is_none() {
        return None;
    }

    let trail = |range: RangeInclusive<usize>| {
        let points: Vec<_> = range
            .filter_map(|k| state_at(replay, k, port))
            .map(|s| mid_body(s, half_height))
            .collect();
        (!points.is_empty()).then_some(points)
    };
    let frame_number = |index: usize| replay.frames.get(index).map(|f| f.frame);
    let recovery_start = window.map(|w| *w.start());
    let jump = recovery_start.and_then(|start| {
        (start..up_b).find(|&k| {
            state_at(replay, k, port).is_some_and(|s| {
                matches!(
                    s.action_state_id,
                    ActionStateId::JUMP_AERIAL_F | ActionStateId::JUMP_AERIAL_B
                )
            })
        })
    });

    Some(QuickAttackPath {
        index: 0,
        port,
        start_frame: flight.start_frame,
        start_frame_index: up_b,
        end_frame: frame_number(end_frame_index).unwrap_or(flight.start_frame),
        end_frame_index,
        recovery_start_frame: recovery_start.and_then(frame_number),
        recovery_start_frame_index: recovery_start,
        jump_frame: jump.and_then(frame_number),
        jump_frame_index: jump,
        pre_jump_points: recovery_start.and_then(|start| trail(start..=jump.unwrap_or(up_b))),
        jump_points: jump.and_then(|jump| trail(jump..=up_b)),
        pre_up_b_points: recovery_start.and_then(|start| trail(start..=up_b)),
        points: flight.points,
        zip_count: flight.zips.max(1),
    })
}

/// The states in which Pikachu is zipping, on the ground and in the air. Going from one to the
/// other is the same zip.
const fn is_zip_state(action_state_id: u16) -> bool {
    matches!(action_state_id, 0x0e9 | 0x0ec)
}

/// Every Quick Attack of a Pikachu player. With `recovery_only`, just those in a recovery
/// situation.
#[must_use]
pub fn extract_all_quick_attack_paths(
    game: &Game<'_>,
    port: PortIndex,
    recovery_only: bool,
) -> Vec<QuickAttackPath> {
    let replay = game.replay();
    let mut paths: Vec<QuickAttackPath> = Vec::new();
    let character_id = replay
        .match_settings
        .as_ref()
        .and_then(|s| s.character_id.get(usize::from(port)).copied())
        .unwrap_or(0x09);
    if !is_pikachu_character(character_id) {
        return paths;
    }

    let windows = recovery_windows(game, port);
    let half_height = character_size(character_id, None).height * 0.5;
    let mut add = |flight, end_frame_index| {
        let path = finish(
            replay,
            port,
            half_height,
            &windows,
            recovery_only,
            flight,
            end_frame_index,
        );
        if let Some(path) = path {
            let index = paths.len() as u32 + 1;
            paths.push(QuickAttackPath { index, ..path });
        }
    };

    let mut flight: Option<Flight> = None;
    for (i, frame) in replay.frames.iter().enumerate() {
        let Some(state) = state_at(replay, i, port) else {
            continue;
        };
        if !is_quick_attack_state(state.action_state_id) {
            if let Some(done) = flight.take() {
                add(done, i - 1);
            }
            continue;
        }
        let current = flight.get_or_insert_with(|| Flight {
            start_frame: frame.frame,
            start_frame_index: i,
            points: Vec::new(),
            zips: 0,
        });
        current.points.push(mid_body(state, half_height));
        if is_zip_state(state.action_state_id) {
            let previous = i.checked_sub(1).and_then(|j| state_at(replay, j, port));
            if !previous.is_some_and(|p| is_zip_state(p.action_state_id)) {
                current.zips += 1;
            }
        }
    }
    if let Some(done) = flight {
        add(done, replay.frames.len() - 1);
    }
    paths
}

// from edge_guard
mod from_edge_guard {
    use rmgr::{
        get_seated_ports, is_capture_state, is_dead_or_respawning_state, is_ledge_state, PortIndex,
        StateFrame,
    };

    use crate::game::Game;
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

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum EdgeGuardEventKind {
        SituationEntered,
        RecoverySuccess,
        RecoveryFailure,
    }

    pub(super) struct EdgeGuardEvent {
        pub(super) frame_index: usize,
        pub(super) kind: EdgeGuardEventKind,
        pub(super) recovering_port: PortIndex,
    }

    /// Whether the fighter is in hitstun. The counter keeps stale values in other states, so it only
    /// counts in the damage states.
    fn is_hitstun_state(action_state_id: u16, hitstun_counter: u16) -> bool {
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

    pub(super) fn compute_edge_guard_events(game: &Game<'_>) -> Vec<EdgeGuardEvent> {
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
                frame_index: i,
                kind,
                recovering_port: ports[recovering],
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
                outside(posts[s])
                    && !hitstun[s]
                    && !on_ledge[s]
                    && !capture[s]
                    && (forced[s] || deep)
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

        events
    }
}
