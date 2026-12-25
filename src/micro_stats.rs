//! Secondary stats, tracked per game so trends are visible over time: how often a strong attack got
//! its user hit or grabbed.

use std::collections::BTreeMap;

use rmgr::{
    get_seated_ports, is_capture_state, is_link_character, is_ness_character, is_pikachu_character,
    is_yoshi_character, ActionStateId, PortIndex, Replay, StateFrame,
};

use crate::edge_guard::is_hitstun_state;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum MicroStatId {
    SmashForward,
    SmashUp,
    SmashDown,
    UtiltPikachu,
    UtiltNess,
    UtiltYoshi,
    UtiltLink,
}

/// How many times each stat's tracked attack got the port hit or grabbed. Zeroes are left out.
pub type MicroStatCounts = BTreeMap<MicroStatId, u32>;

/// How long after a tracked action ends a hit or grab still counts as a punish (0.5 s).
const PUNISH_WINDOW_FRAMES: usize = 30;

impl MicroStatId {
    const ALL: [Self; 7] = [
        Self::SmashForward,
        Self::SmashUp,
        Self::SmashDown,
        Self::UtiltPikachu,
        Self::UtiltNess,
        Self::UtiltYoshi,
        Self::UtiltLink,
    ];

    /// Whether this is the attack the stat tracks. B-moves are not tracked: too many states are
    /// involved to tell one attempt. Up tilt only counts for the fighters whose up tilt is
    /// unusually strong.
    fn is_tracked(self, state: &StateFrame) -> bool {
        let id = state.action_state_id;
        let character = state.character_id;
        let utilt = id == ActionStateId::UTILT;
        match self {
            // One state per angle the player aims it at.
            Self::SmashForward => (ActionStateId::FSMASH_1..=ActionStateId::FSMASH_5).contains(&id),
            Self::SmashUp => id == ActionStateId::USMASH,
            Self::SmashDown => id == ActionStateId::DSMASH,
            Self::UtiltPikachu => utilt && is_pikachu_character(character),
            Self::UtiltNess => utilt && is_ness_character(character),
            Self::UtiltYoshi => utilt && is_yoshi_character(character),
            Self::UtiltLink => utilt && is_link_character(character),
        }
    }
}

fn state_at(replay: &Replay, frame_index: usize, port: PortIndex) -> Option<&StateFrame> {
    replay.frames.get(frame_index)?.port(port)?.state.as_ref()
}

/// Counts the tracked attacks after which the port got hit or grabbed, from the attack's first
/// frame through [`PUNISH_WINDOW_FRAMES`] after it ends. A hit that interrupts the attack counts
/// too, since the victim's action state changes on that same frame.
fn count_punishes(replay: &Replay, port: PortIndex, stat: MicroStatId) -> u32 {
    let mut punished = 0;
    let mut in_attack = false;
    for i in 0..replay.frames.len() {
        let Some(state) = state_at(replay, i, port) else {
            continue;
        };
        let tracked = stat.is_tracked(state);
        if in_attack && !tracked && is_punished_from(replay, port, i) {
            punished += 1;
        }
        in_attack = tracked;
    }
    punished
}

/// Whether the port is in hitstun or captured within [`PUNISH_WINDOW_FRAMES`] of `from_index`.
fn is_punished_from(replay: &Replay, port: PortIndex, from_index: usize) -> bool {
    (from_index..replay.frames.len())
        .take(PUNISH_WINDOW_FRAMES)
        .filter_map(|i| state_at(replay, i, port))
        .any(|state| {
            is_hitstun_state(state.action_state_id, state.hitstun_counter)
                || is_capture_state(state.action_state_id)
        })
}

/// Every micro stat of a port, in a 1v1 match.
#[must_use]
pub fn compute_micro_stats(replay: &Replay, port: PortIndex) -> MicroStatCounts {
    let seated = get_seated_ports(replay);
    if seated.len() != 2 || !seated.contains(&port) {
        return MicroStatCounts::new();
    }
    MicroStatId::ALL
        .into_iter()
        .map(|stat| (stat, count_punishes(replay, port, stat)))
        .filter(|&(_, count)| count > 0)
        .collect()
}
