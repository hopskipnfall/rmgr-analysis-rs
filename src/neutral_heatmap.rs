//! Where the two players stood in neutral.

use rmgr::{get_seated_ports, ActionStateId, PortIndex};

use crate::angel_invincibility::{compute_angel_invincibility_events, AngelInvincibilityEventKind};
use crate::game::Game;
use crate::neutral_hits::compute_neutral_hit_events;

/// Five seconds: how long after a respawn counts as playing around it.
const ANGEL_WINDOW_FRAMES: i64 = 300;

/// A position on the stage.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HeatmapPoint {
    pub x: f64,
    pub y: f64,
}

/// One position per frame for each player.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HeatmapPoints {
    pub perspective: Vec<HeatmapPoint>,
    pub opponent: Vec<HeatmapPoint>,
}

/// Which frames fall within five seconds of a respawn of `respawn_port`.
fn after_respawns(game: &Game<'_>, respawn_port: PortIndex) -> Vec<bool> {
    let windows: Vec<i64> = compute_angel_invincibility_events(game)
        .iter()
        .filter(|e| {
            e.kind == AngelInvincibilityEventKind::AngelEntered && e.respawn_port == respawn_port
        })
        .map(|e| i64::from(e.frame))
        .collect();
    game.replay()
        .frames
        .iter()
        .map(|frame| {
            let number = i64::from(frame.frame);
            windows
                .iter()
                .any(|&start| (start..start + ANGEL_WINDOW_FRAMES).contains(&number))
        })
        .collect()
}

/// Both players' positions outside exchanges, leaving out frames where either is stuck on the
/// respawn platform. With `only_during_angel_invincibility`, each player's positions are only
/// those from the five seconds after the other respawned. Empty unless the match is one-on-one.
#[must_use]
pub fn collect_heatmap_points(
    game: &Game<'_>,
    perspective_port: PortIndex,
    opponent_port: PortIndex,
    only_during_angel_invincibility: bool,
) -> HeatmapPoints {
    let mut points = HeatmapPoints::default();
    let replay = game.replay();
    if get_seated_ports(replay).len() != 2 {
        return points;
    }

    let allowed = only_during_angel_invincibility.then(|| {
        let opponent_window = if perspective_port == opponent_port {
            vec![false; replay.frames.len()]
        } else {
            after_respawns(game, perspective_port)
        };
        (after_respawns(game, opponent_port), opponent_window)
    });

    let mut in_exchange = vec![false; replay.frames.len()];
    for event in compute_neutral_hit_events(game) {
        in_exchange[event.frame_index..=event.end_frame_index].fill(true);
    }

    for (i, exchange) in in_exchange.into_iter().enumerate() {
        if exchange {
            continue;
        }
        let perspective = game.state(i, perspective_port);
        let opponent = game.state(i, opponent_port);
        if [perspective, opponent]
            .into_iter()
            .flatten()
            .any(|s| s.action_state_id == ActionStateId::REVIVE_1)
        {
            continue;
        }

        let point = |state: &rmgr::StateFrame| HeatmapPoint {
            x: f64::from(state.position_x),
            y: f64::from(state.position_y),
        };
        if allowed.as_ref().is_none_or(|(frames, _)| frames[i]) {
            points.perspective.extend(perspective.map(point));
        }
        if allowed.as_ref().is_none_or(|(_, frames)| frames[i]) {
            points.opponent.extend(opponent.map(point));
        }
    }
    points
}
