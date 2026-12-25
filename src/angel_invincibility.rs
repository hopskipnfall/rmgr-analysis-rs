//! The invincibility of a respawning fighter, and whether the opponent stayed out of its way.

use rmgr::{get_seated_ports, is_respawn_state, PortIndex};

use crate::game::Game;

/// Spawn invulnerability after dropping off the revival platform, in frames.
pub const POST_DROP_INVULNERABILITY_FRAMES: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum AngelInvincibilityEventKind {
    AngelEntered,
    AngelAvoidSuccess,
    AngelAvoidFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct AngelInvincibilityEvent {
    pub frame: i32,
    pub frame_index: usize,
    pub kind: AngelInvincibilityEventKind,
    /// The port that has spawn protection.
    pub respawn_port: PortIndex,
    /// The opponent trying to avoid it.
    pub opp_port: PortIndex,
    /// Damage the opponent took during the protection, on the events that end it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub damage_taken: Option<u32>,
    /// Combos that hit the opponent during the protection.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub hits_taken: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct AngelInvincibilityStats {
    /// Times this player respawned with protection.
    pub angel_situations: u32,
    pub angel_hits_dealt: u32,
    pub angel_damage_dealt: u32,
    /// Times the opponent respawned with protection.
    pub avoid_situations: u32,
    /// Times this player then took no hit and no damage.
    pub avoid_successes: u32,
    pub damage_taken_during_opponent_angel: u32,
    pub hits_taken_during_opponent_angel: u32,
}

/// Every respawn and how the opponent came out of it, in order.
#[must_use]
pub fn compute_angel_invincibility_events(game: &Game<'_>) -> Vec<AngelInvincibilityEvent> {
    let replay = game.replay();
    let mut events = Vec::new();
    let seated = get_seated_ports(replay);
    let [port_a, port_b] = seated[..] else {
        return events;
    };

    for (respawn_port, opp_port) in [(port_a, port_b), (port_b, port_a)] {
        // The frame the fighter appeared on the platform, while still there.
        let mut platform_since = None;

        for (i, frame) in replay.frames.iter().enumerate() {
            let Some(state) = game.state(i, respawn_port) else {
                continue;
            };
            let on_platform = is_respawn_state(state.action_state_id);

            match platform_since {
                None if on_platform => {
                    platform_since = Some(i);
                    events.push(AngelInvincibilityEvent {
                        frame: frame.frame,
                        frame_index: i,
                        kind: AngelInvincibilityEventKind::AngelEntered,
                        respawn_port,
                        opp_port,
                        damage_taken: None,
                        hits_taken: None,
                    });
                }
                Some(start) if !on_platform => {
                    platform_since = None;
                    let end = (replay.frames.len() - 1).min(i + POST_DROP_INVULNERABILITY_FRAMES);
                    // Only what lands in the window counts, so compare against the frame before it.
                    let before = start.checked_sub(1).and_then(|j| game.state(j, opp_port));
                    let damage_at_start = before
                        .or_else(|| game.state(start, opp_port))
                        .map_or(0, |s| s.damage_percent);
                    let damage_at_end = game.state(end, opp_port).map_or(0, |s| s.damage_percent);
                    let damage_taken = damage_at_end.saturating_sub(damage_at_start);

                    // One per combo that gets a hit in the window, even if it was already running.
                    let mut hits_taken = 0;
                    let mut last_combo = before.map_or(0, |s| s.combo_hit_count);
                    let mut counted = false;
                    for opp in (start..=end).filter_map(|j| game.state(j, opp_port)) {
                        if opp.combo_hit_count == 0 {
                            counted = false;
                        } else if opp.combo_hit_count != last_combo && !counted {
                            hits_taken += 1;
                            counted = true;
                        }
                        last_combo = opp.combo_hit_count;
                    }

                    let kind = if hits_taken == 0 && damage_taken == 0 {
                        AngelInvincibilityEventKind::AngelAvoidSuccess
                    } else {
                        AngelInvincibilityEventKind::AngelAvoidFailure
                    };
                    events.push(AngelInvincibilityEvent {
                        frame: replay.frames[end].frame,
                        frame_index: end,
                        kind,
                        respawn_port,
                        opp_port,
                        damage_taken: Some(damage_taken),
                        hits_taken: Some(hits_taken),
                    });
                }
                _ => {}
            }
        }
    }

    events.sort_by_key(|e| e.frame_index);
    events
}

/// The totals from the point of view of `port`.
#[must_use]
pub fn compute_angel_invincibility_stats(
    events: &[AngelInvincibilityEvent],
    port: PortIndex,
) -> AngelInvincibilityStats {
    use AngelInvincibilityEventKind as Kind;

    let mut stats = AngelInvincibilityStats::default();
    for event in events {
        let mine = event.respawn_port == port;
        if !mine && event.opp_port != port {
            continue;
        }
        match (event.kind, mine) {
            (Kind::AngelEntered, true) => stats.angel_situations += 1,
            (Kind::AngelEntered, false) => stats.avoid_situations += 1,
            (Kind::AngelAvoidFailure, true) => {
                stats.angel_hits_dealt += event.hits_taken.unwrap_or(1);
                stats.angel_damage_dealt += event.damage_taken.unwrap_or(0);
            }
            (Kind::AngelAvoidSuccess, true) => {}
            (Kind::AngelAvoidSuccess, false) => stats.avoid_successes += 1,
            (Kind::AngelAvoidFailure, false) => {
                stats.damage_taken_during_opponent_angel += event.damage_taken.unwrap_or(0);
                stats.hits_taken_during_opponent_angel += event.hits_taken.unwrap_or(1);
            }
        }
    }
    stats
}
