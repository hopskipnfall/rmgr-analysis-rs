//! The paths of Pikachu's Quick Attack.

use std::ops::RangeInclusive;

use rmgr::{is_pikachu_character, ActionStateId, PortIndex, Replay, StateFrame};

use crate::action_states::is_quick_attack_state;
use crate::character_sizes::character_size;
use crate::game::Game;

use crate::edge_guard::{compute_edge_guard_events, EdgeGuardEventKind};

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
