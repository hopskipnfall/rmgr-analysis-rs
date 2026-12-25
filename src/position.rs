//! Where a fighter is on the stage and what that means, so an app does not have to decide.

use rmgr::{get_seated_ports, is_dead_or_respawning_state, is_ledge_state, PortIndex, StateFrame};

use crate::edge_guard::is_outside_zone;
use crate::game::Game;
use crate::ledge_trap::build_recovery_map;
use crate::stage_geometry::{supports_neutral_analysis, SurfaceKind};
use crate::stage_surfaces::{
    distance_to_blast_zone, distance_to_ledge, surface_below, BlastZoneDistance, LedgeDistance,
};

/// How far a grounded fighter's recorded height may sit from the floor's.
const HEIGHT_ROUNDING: f64 = 1.0;

/// Who is recovering on each frame, where edge guards are detected.
#[derive(Debug)]
pub(crate) struct Recoveries {
    seated: [PortIndex; 2],
    map: Vec<Option<PortIndex>>,
}

fn find_recoveries(game: &Game<'_>) -> Option<Recoveries> {
    let replay = game.replay();
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    if !supports_neutral_analysis(stage_id) {
        return None;
    }
    let seated = get_seated_ports(replay).try_into().ok()?;
    Some(Recoveries {
        seated,
        map: build_recovery_map(game),
    })
}

/// Whether the fighter is outside the edge-guard boundaries, which is more than past the edge.
/// This is only about position; see [`is_recovering`]. False while dead, respawning or on the
/// ledge. `None` on a stage the boundaries are not defined for.
#[must_use]
pub fn is_in_recovery_position(state: &StateFrame, stage_id: Option<u8>) -> Option<bool> {
    supports_neutral_analysis(stage_id).then(|| {
        !is_dead_or_respawning_state(state.action_state_id)
            && !is_ledge_state(state.action_state_id)
            && is_outside_zone(f64::from(state.position_x), f64::from(state.position_y))
    })
}

/// Whether the edge-guard detector has this player recovering on this frame, from the frame a
/// situation opens to the one that closes it. A player who jumped out to edge guard is in a
/// recovery position but not recovering. `None` where edge guards are not detected (not one-on-one,
/// other stages) and for a port or frame not in the match.
#[must_use]
pub fn is_recovering(game: &Game<'_>, port: PortIndex, frame_index: usize) -> Option<bool> {
    let found = game
        .recoveries
        .get_or_init(|| find_recoveries(game))
        .as_ref()?;
    if !found.seated.contains(&port) {
        return None;
    }
    Some(*found.map.get(frame_index)? == Some(port))
}

/// A fighter's situation on one frame. A field is `None` where it does not apply to the stage or
/// match.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct StagePosition {
    /// Dead or respawning. The position fields are then all `None`.
    pub out_of_play: bool,
    pub on_ledge: bool,
    pub grounded: bool,
    /// See [`is_in_recovery_position`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub in_recovery_position: Option<bool>,
    /// See [`is_recovering`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub recovering: Option<bool>,
    /// What the fighter is standing on. `Some(None)` when airborne, or when standing on something
    /// not in the stage data, such as a moving platform.
    #[cfg_attr(
        feature = "serde",
        serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )
    )]
    pub surface: Option<Option<SurfaceKind>>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub nearest_ledge: Option<LedgeDistance>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub blast_zone: Option<BlastZoneDistance>,
}

/// Keeps a `null` apart from an absent field.
#[cfg(feature = "serde")]
fn present<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<SurfaceKind>>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

/// `None` for a frame the port has no state on.
#[must_use]
pub fn get_stage_position(
    game: &Game<'_>,
    port: PortIndex,
    frame_index: usize,
) -> Option<StagePosition> {
    let state = game.state(frame_index, port)?;
    let stage_id = game.replay().match_settings.as_ref().map(|s| s.stage_id);
    let (x, y) = (f64::from(state.position_x), f64::from(state.position_y));
    let mut result = StagePosition {
        out_of_play: is_dead_or_respawning_state(state.action_state_id),
        on_ledge: is_ledge_state(state.action_state_id),
        grounded: state.grounded,
        in_recovery_position: is_in_recovery_position(state, stage_id),
        recovering: is_recovering(game, port, frame_index),
        surface: None,
        nearest_ledge: None,
        blast_zone: None,
    };
    if result.out_of_play {
        return Some(result);
    }

    // `None` on a stage with no floor data.
    result.surface = surface_below(stage_id, x, y + HEIGHT_ROUNDING).map(|below| {
        below
            .filter(|below| state.grounded && y - below.y <= HEIGHT_ROUNDING)
            .map(|below| below.surface.kind)
    });
    result.nearest_ledge = distance_to_ledge(stage_id, x, y).flatten();
    result.blast_zone = distance_to_blast_zone(stage_id, x, y);
    Some(result)
}
