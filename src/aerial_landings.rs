//! Landings in the middle of an aerial, and whether they were Z-cancelled.

use rmgr::{
    get_seated_ports, is_capture_state, is_jigglypuff_character, ActionStateId, PortIndex, Replay,
    StateFrame,
};

use crate::edge_guard::is_hitstun_state;
use crate::game::Game;
use crate::neutral_moves::{is_missed_z_cancel_state, NeutralMoveId};

/// One of the five aerials of [`NeutralMoveId`].
pub type AerialMoveId = NeutralMoveId;

/// How a landing in the middle of an aerial went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum AerialLandingOutcome {
    /// The aerial had landing lag at that moment, and the player skipped it.
    #[cfg_attr(feature = "serde", serde(rename = "z-cancelled"))]
    ZCancelled,
    /// They were stuck in the aerial's landing animation.
    Missed,
    /// The landing animation began, but they slid off the edge out of it.
    EdgeCancelled,
    /// The aerial had no landing lag at that moment, so there was nothing to cancel.
    NoLag,
}

/// One landing in the middle of an aerial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct AerialLanding {
    pub port: PortIndex,
    #[cfg_attr(feature = "serde", serde(rename = "move"))]
    pub move_id: AerialMoveId,
    /// The frame they landed.
    pub frame_index: usize,
    /// The last frame of the landing animation, if one began; else `frame_index`.
    pub end_frame_index: usize,
    pub outcome: AerialLandingOutcome,
    /// Frames spent in the aerial's landing animation. 0 if it never began.
    pub lag_frames: usize,
    /// Whether the Z-cancel rate counts it: only Z-cancelled and missed ones, and never
    /// Jigglypuff's down air, which players leave uncancelled on purpose for its landing hit.
    pub counts_for_z_cancel_rate: bool,
}

/// Animation frames `[from, to)` in which landing causes lag, for nair, fair, bair, uair and dair.
/// An aerial that never causes it has an empty window.
type LagWindows = [(i64, i64); 5];

const NONE: (i64, i64) = (0, 0);

// From the game: each aerial's script turns its landing lag on and off (motion flag 1), and
// ftCommonAttackAirProcMap reads that flag when the fighter lands. The timings are the same in the
// US and Japanese versions.
const fn lag_windows_of(character_id: u8) -> Option<LagWindows> {
    Some(match character_id {
        // Mario
        0x00 | 0x2a => [(3, 37), (11, 27), (10, 20), (2, 12), (10, 33)],
        // Fox
        0x01 | 0x29 => [(4, 32), (6, 24), (4, 28), (6, 14), (4, 24)],
        // Donkey Kong
        0x02 | 0x2c => [(4, 30), (20, 36), (8, 36), (3, 21), (6, 30)],
        // Samus
        0x03 | 0x24 => [(4, 28), (5, 28), (5, 17), (6, 20), (4, 13)],
        // Luigi
        0x04 | 0x2b => [(3, 37), (11, 27), (10, 20), (2, 12), (10, 33)],
        // Link
        0x05 | 0x27 => [(4, 30), (0, 35), (0, 27), (5, 59), (5, 65)],
        // Yoshi
        0x06 | 0x31 => [(5, 39), (11, 31), (10, 20), (9, 11), (4, 32)],
        // Captain Falcon
        0x07 | 0x28 => [(4, 28), (7, 29), (7, 29), (0, 19), (7, 25)],
        // Kirby
        0x08 | 0x30 => [(3, 31), (8, 29), (6, 26), (10, 46), (4, 33)],
        // Pikachu
        0x09 | 0x32 => [(3, 29), (7, 27), (10, 22), NONE, (0, 26)],
        // Jigglypuff
        0x0a | 0x2e => [(6, 34), (8, 24), (8, 28), (8, 17), (4, 33)],
        // Ness
        0x0b | 0x25 => [(5, 43), (10, 27), (10, 20), NONE, NONE],
        _ => return None,
    })
}

/// Remix's Z-cancel setting: the values under which it is still a timed press (Default, and Melee's
/// 7 frames).
const fn is_timed_z_cancel_setting(setting: u8) -> bool {
    matches!(setting, 0 | 2)
}

/// The script applies its commands this many frames ahead of the recorded frame counter.
const SCRIPT_LEAD_FRAMES: i64 = 2;

/// The aerial an action state is, and its place in [`LagWindows`].
const fn aerial_of(action_state_id: u16) -> Option<(AerialMoveId, usize)> {
    Some(match action_state_id {
        ActionStateId::NAIR => (NeutralMoveId::Nair, 0),
        ActionStateId::FAIR => (NeutralMoveId::Fair, 1),
        ActionStateId::BAIR => (NeutralMoveId::Bair, 2),
        ActionStateId::UAIR => (NeutralMoveId::Uair, 3),
        ActionStateId::DAIR => (NeutralMoveId::Dair, 4),
        _ => return None,
    })
}

/// Where the game puts a fighter who lands an aerial without its landing lag.
const fn is_plain_landing_state(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        ActionStateId::IDLE | ActionStateId::LANDING_LIGHT | ActionStateId::LANDING_HEAVY
    )
}

/// Whether the match's settings leave Z-cancelling to the player's timing.
#[must_use]
pub fn has_timed_z_cancel(replay: &Replay) -> bool {
    let setting = replay
        .match_settings
        .as_ref()
        .and_then(|settings| settings.gameplay_settings.as_ref())
        .map_or(0, |gameplay| gameplay.z_cancel);
    is_timed_z_cancel_setting(setting)
}

fn lag_windows(replay: &Replay, port: PortIndex) -> Option<LagWindows> {
    let settings = replay.match_settings.as_ref()?;
    lag_windows_of(*settings.character_id.get(usize::from(port))?)
}

/// Whether the landing-lag timings of this port's fighter are known.
#[must_use]
pub fn supports_aerial_landings(replay: &Replay, port: PortIndex) -> bool {
    lag_windows(replay, port).is_some()
}

/// Every landing in the middle of an aerial, in 1v1 matches, for the fighters
/// [`supports_aerial_landings`] covers. Empty when the settings change how Z-cancelling works.
#[must_use]
pub fn compute_aerial_landings<'g>(game: &'g Game<'_>) -> &'g [AerialLanding] {
    game.aerial_landings.get_or_init(|| {
        let replay = game.replay();
        let seated = get_seated_ports(replay);
        if seated.len() != 2 || !has_timed_z_cancel(replay) {
            return Vec::new();
        }
        let mut landings: Vec<_> = seated
            .iter()
            .flat_map(|&port| port_landings(game, port))
            .collect();
        landings.sort_by_key(|landing| landing.frame_index);
        landings
    })
}

fn port_landings(game: &Game<'_>, port: PortIndex) -> Vec<AerialLanding> {
    let mut landings = Vec::new();
    let Some(windows) = lag_windows(game.replay(), port) else {
        return landings;
    };
    let state_at = |i: usize| -> Option<&StateFrame> { game.state(i, port) };
    // Hitlag stops the aerial's animation but not the recorded frame counter.
    let mut frozen_frames = 0;

    for i in 1..game.replay().frames.len() {
        let (before, now) = (state_at(i - 1), state_at(i));
        let aerial = before.and_then(|state| aerial_of(state.action_state_id));
        let (Some(before), Some(now), Some((move_id, window))) = (before, now, aerial) else {
            frozen_frames = 0;
            continue;
        };
        if now.action_state_id == before.action_state_id {
            if now.action_frame_counter < before.action_frame_counter {
                frozen_frames = 0;
            } else if now.position_x == before.position_x && now.position_y == before.position_y {
                frozen_frames += 1;
            }
            continue;
        }
        let animation_frame =
            i64::from(before.action_frame_counter) - frozen_frames + SCRIPT_LEAD_FRAMES;
        frozen_frames = 0;

        let mut end_frame_index = i;
        let mut lag_frames = 0;
        let outcome = if is_missed_z_cancel_state(now.action_state_id) {
            while state_at(end_frame_index + 1)
                .is_some_and(|state| state.action_state_id == now.action_state_id)
            {
                end_frame_index += 1;
            }
            lag_frames = end_frame_index - i + 1;
            let slid_off = state_at(end_frame_index + 1).is_some_and(|after| {
                !after.grounded
                    && !is_hitstun_state(after.action_state_id, after.hitstun_counter)
                    && !is_capture_state(after.action_state_id)
            });
            if slid_off {
                AerialLandingOutcome::EdgeCancelled
            } else {
                AerialLandingOutcome::Missed
            }
        } else if is_plain_landing_state(now.action_state_id) {
            let (from, to) = windows[window];
            if animation_frame >= from && animation_frame < to {
                AerialLandingOutcome::ZCancelled
            } else {
                AerialLandingOutcome::NoLag
            }
        } else {
            continue;
        };
        let counts_for_z_cancel_rate = matches!(
            outcome,
            AerialLandingOutcome::ZCancelled | AerialLandingOutcome::Missed
        ) && !(move_id == NeutralMoveId::Dair
            && is_jigglypuff_character(now.character_id));
        landings.push(AerialLanding {
            port,
            move_id,
            frame_index: i,
            end_frame_index,
            outcome,
            lag_frames,
            counts_for_z_cancel_rate,
        });
    }
    landings
}
