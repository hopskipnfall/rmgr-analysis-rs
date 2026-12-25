//! For showing, while a fighter is off stage near a ledge, the point that has to reach it.

use rmgr::{is_dead_state, is_ledge_state, PortIndex, Replay, StateFrame, PORT_COUNT};

use crate::ledge_grab_range::{ledge_grab_offset, LEDGE_GRAB_PROXIMITY};
use crate::stage_geometry::{stage_ledges, LedgePoint, LedgeSide};

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct LedgeGrabCandidate {
    pub port: PortIndex,
    pub edge_side: LedgeSide,
    /// World position of the fighter's ledge-grab check point.
    pub dot_world_x: f64,
    pub dot_world_y: f64,
    /// Fade progress, from 0 (invisible) to 1 (fully shown).
    pub alpha: f64,
}

/// How many frames the overlay takes to fade fully in or out.
pub const LEDGE_GRAB_FADE_FRAMES: usize = 8;

/// The check on one frame, without the fade: airborne past an edge of the ground, near that
/// ledge, alive and not already hanging.
fn check(
    state: &StateFrame,
    [left, right]: &[LedgePoint; 2],
    port: PortIndex,
) -> Option<LedgeGrabCandidate> {
    if is_dead_state(state.action_state_id)
        || state.stocks_remaining < 0
        || is_ledge_state(state.action_state_id)
        || state.grounded
    {
        return None;
    }
    let x = f64::from(state.position_x);
    let y = f64::from(state.position_y);
    let edge = if x < left.x {
        left
    } else if x > right.x {
        right
    } else {
        return None;
    };
    if !((x - edge.x).abs() <= LEDGE_GRAB_PROXIMITY && (y - edge.y).abs() <= LEDGE_GRAB_PROXIMITY) {
        return None;
    }
    let offset = ledge_grab_offset(state.character_id)?;
    Some(LedgeGrabCandidate {
        port,
        edge_side: edge.side,
        dot_world_x: x + f64::from(state.facing_direction) * offset.reach_x,
        dot_world_y: y + offset.height_y,
        alpha: 1.0,
    })
}

/// The fighters to show a ledge-grab check for on a frame. It fades in while the check holds, then
/// out again at the last position where it held.
#[must_use]
pub fn compute_ledge_grab_candidates(
    replay: &Replay,
    frame_index: usize,
    stage_id: Option<u8>,
) -> Vec<LedgeGrabCandidate> {
    let mut candidates = Vec::new();
    let Some(ledges) = stage_ledges(stage_id) else {
        return candidates;
    };
    if frame_index >= replay.frames.len() {
        return candidates;
    }
    let full = LEDGE_GRAB_FADE_FRAMES as f64;

    for port in 0..PORT_COUNT as PortIndex {
        let check_at = |index: usize| {
            let state = replay.frames[index].port(port)?.state.as_ref()?;
            check(state, &ledges, port)
        };
        if replay.frames[frame_index]
            .port(port)
            .and_then(|p| p.state.as_ref())
            .is_none()
        {
            continue;
        }

        if let Some(current) = check_at(frame_index) {
            let held = (0..=frame_index)
                .rev()
                .take(LEDGE_GRAB_FADE_FRAMES)
                .take_while(|&i| check_at(i).is_some())
                .count();
            candidates.push(LedgeGrabCandidate {
                alpha: f64::min(1.0, held as f64 / full),
                ..current
            });
            continue;
        }

        let last_active = (0..frame_index)
            .rev()
            .zip(1..=LEDGE_GRAB_FADE_FRAMES)
            .find_map(|(i, since)| Some((check_at(i)?, since)));
        if let Some((last, since)) = last_active {
            let alpha = f64::max(0.0, 1.0 - since as f64 / full);
            if alpha > 0.0 {
                candidates.push(LedgeGrabCandidate { alpha, ..last });
            }
        }
    }
    candidates
}
