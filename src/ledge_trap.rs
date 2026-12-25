//! Ledge getups and ledge traps: one fighter on the ledge, the other trying to keep it off the stage.

use rmgr::{
    get_seated_ports, is_capture_state, is_dead_or_respawning_state, is_ledge_grab_state,
    is_ledge_state, PortIndex, StateFrame,
};

use crate::edge_guard::{
    compute_edge_guard_events, is_hitstun_state, is_outside_zone, EdgeGuardEventKind,
};
use crate::game::Game;
use crate::match_end::lost_last_stock;
use crate::stage_geometry::supports_neutral_analysis;

/// Consecutive safe frames on stage that make a getup a success.
const LEDGE_GETUP_GROUNDED_FRAMES: u32 = 30;

/// Below this a fighter has not made it back on stage.
const STAGE_LEVEL_Y: f64 = -200.0;

/// What happened in a ledge situation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum LedgeTrapEventKind {
    LedgeGetupEntered,
    LedgeGetupSuccess,
    LedgeGetupFailure,
}

/// One entry in the ledge getup timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct LedgeTrapEvent {
    /// The recorded frame number.
    pub frame: i32,
    /// The index into the replay's frames.
    pub frame_index: usize,
    pub kind: LedgeTrapEventKind,
    /// The port on the ledge, getting up.
    pub ledge_port: PortIndex,
    /// The port on stage, trying to stop it.
    pub trap_port: PortIndex,
    /// The ledge player's damage when the situation began.
    pub damage_at_entry: u32,
    /// Whether that was under 100%.
    pub is_under_100: bool,
    /// On the event that closes a situation: the match ended in the middle of it with neither
    /// player losing a stock, so `kind` is only a placeholder. Stats leave the situation out.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub unresolved: bool,
}

/// Situations and successes on each side of the ledge, also split by damage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct LedgeTrapStats {
    pub ledge_getup_situations: u32,
    pub ledge_getup_successes: u32,
    pub ledge_getup_under_100_situations: u32,
    pub ledge_getup_under_100_successes: u32,
    pub ledge_getup_over_100_situations: u32,
    pub ledge_getup_over_100_successes: u32,

    pub ledge_trap_situations: u32,
    pub ledge_trap_successes: u32,
    pub ledge_trap_under_100_situations: u32,
    pub ledge_trap_under_100_successes: u32,
    pub ledge_trap_over_100_situations: u32,
    pub ledge_trap_over_100_successes: u32,
}

/// Marks each frame from an event that opens a situation to the one that closes it, both included,
/// with the port the situation is about.
fn situation_map(
    frame_count: usize,
    events: impl Iterator<Item = (usize, Option<PortIndex>)>,
) -> Vec<Option<PortIndex>> {
    let mut map = vec![None; frame_count];
    let mut events = events.peekable();
    let mut active = None;
    for (i, slot) in map.iter_mut().enumerate() {
        while let Some((_, opens)) = events.next_if(|&(index, _)| index == i) {
            if opens.is_none() {
                *slot = active;
            }
            active = opens;
        }
        if active.is_some() {
            *slot = active;
        }
    }
    map
}

/// The port in an offstage recovery situation on each frame, if any.
pub(crate) fn build_recovery_map(game: &Game<'_>) -> Vec<Option<PortIndex>> {
    let events = compute_edge_guard_events(game).iter().map(|event| {
        let entered = event.kind == EdgeGuardEventKind::SituationEntered;
        (event.frame_index, entered.then_some(event.recovering_port))
    });
    situation_map(game.replay().frames.len(), events)
}

/// The port getting up from the ledge on each frame, if any.
#[allow(dead_code)] // until the neutral hits and match timeline are ported
pub(crate) fn build_ledge_map(game: &Game<'_>) -> Vec<Option<PortIndex>> {
    let events = compute_ledge_trap_events(game).iter().map(|event| {
        let entered = event.kind == LedgeTrapEventKind::LedgeGetupEntered;
        (event.frame_index, entered.then_some(event.ledge_port))
    });
    situation_map(game.replay().frames.len(), events)
}

/// An open situation. `ledge` indexes the two seated ports.
struct Situation {
    ledge: usize,
    damage_at_entry: u32,
    safe_frame_streak: u32,
    ledge_stocks_at_entry: i8,
    trap_stocks_at_entry: i8,
    trap_damage_at_entry: u32,
}

fn in_hitstun(state: &StateFrame) -> bool {
    is_hitstun_state(state.action_state_id, state.hitstun_counter)
}

impl Situation {
    /// How the situation ends on this frame, if it does.
    fn step(&mut self, ledge: &StateFrame, trap: &StateFrame) -> Option<LedgeTrapEventKind> {
        use LedgeTrapEventKind::{LedgeGetupFailure, LedgeGetupSuccess};

        if ledge.stocks_remaining < self.ledge_stocks_at_entry {
            return Some(LedgeGetupFailure);
        }
        if trap.stocks_remaining < self.trap_stocks_at_entry {
            return Some(LedgeGetupSuccess);
        }

        let on_ledge = is_ledge_state(ledge.action_state_id);
        let attacked = in_hitstun(ledge) || is_capture_state(ledge.action_state_id);
        let (x, y) = (f64::from(ledge.position_x), f64::from(ledge.position_y));
        let outside = is_outside_zone(x, y);
        // Knocked offstage again.
        if !on_ledge && outside && (attacked || y < STAGE_LEVEL_Y) {
            return Some(LedgeGetupFailure);
        }
        // Hitting the trapping player ends it at once.
        if !on_ledge
            && !attacked
            && (in_hitstun(trap)
                || is_capture_state(trap.action_state_id)
                || trap.damage_percent > self.trap_damage_at_entry)
        {
            return Some(LedgeGetupSuccess);
        }

        if !on_ledge && !outside && y >= STAGE_LEVEL_Y && !attacked {
            self.safe_frame_streak += 1;
            if self.safe_frame_streak >= LEDGE_GETUP_GROUNDED_FRAMES {
                return Some(LedgeGetupSuccess);
            }
        } else {
            self.safe_frame_streak = 0;
        }
        None
    }
}

/// Every ledge getup event of a match. Empty unless it is one-on-one on a stage with Dream Land's
/// ground.
///
/// A situation begins when a player grabs the ledge while the opponent is not recovering. The
/// ledge player fails by losing a stock or being knocked offstage, and succeeds by getting safely
/// back on stage, hitting the opponent or taking a stock.
pub fn compute_ledge_trap_events<'g>(game: &'g Game<'_>) -> &'g [LedgeTrapEvent] {
    game.ledge_trap_events.get_or_init(|| find_events(game))
}

fn find_events(game: &Game<'_>) -> Vec<LedgeTrapEvent> {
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
    let recovery_map = build_recovery_map(game);

    let mut situation: Option<Situation> = None;

    for (i, frame) in replay.frames.iter().enumerate() {
        let state = |port| frame.port(port).and_then(|data| data.state.as_ref());
        let (Some(a), Some(b)) = (state(port_a), state(port_b)) else {
            continue;
        };
        let posts = [a, b];

        let event = |kind, open: &Situation| LedgeTrapEvent {
            frame: frame.frame,
            frame_index: i,
            kind,
            ledge_port: ports[open.ledge],
            trap_port: ports[1 - open.ledge],
            damage_at_entry: open.damage_at_entry,
            is_under_100: open.damage_at_entry < 100,
            unresolved: false,
        };

        if let Some(open) = &mut situation {
            if let Some(kind) = open.step(posts[open.ledge], posts[1 - open.ledge]) {
                events.push(event(kind, open));
                situation = None;
            }
            continue;
        }

        if posts
            .iter()
            .any(|s| is_dead_or_respawning_state(s.action_state_id))
        {
            continue;
        }
        let ledge = match posts.map(|s| is_ledge_grab_state(s.action_state_id)) {
            [true, false] if recovery_map[i] != Some(port_b) => 0,
            [false, true] if recovery_map[i] != Some(port_a) => 1,
            _ => continue,
        };

        let open = Situation {
            ledge,
            damage_at_entry: posts[ledge].damage_percent,
            safe_frame_streak: 0,
            ledge_stocks_at_entry: posts[ledge].stocks_remaining,
            trap_stocks_at_entry: posts[1 - ledge].stocks_remaining,
            trap_damage_at_entry: posts[1 - ledge].damage_percent,
        };
        events.push(event(LedgeTrapEventKind::LedgeGetupEntered, &open));
        situation = Some(open);
    }

    // Still open when the match ends: the match result says who lost the last stock.
    if let (Some(open), Some(last)) = (situation, replay.frames.last()) {
        let ledge_port = ports[open.ledge];
        let trap_port = ports[1 - open.ledge];
        let ledge_eliminated = lost_last_stock(replay, ledge_port);
        let trap_eliminated = lost_last_stock(replay, trap_port);
        events.push(LedgeTrapEvent {
            frame: last.frame,
            frame_index: replay.frames.len() - 1,
            kind: if trap_eliminated && !ledge_eliminated {
                LedgeTrapEventKind::LedgeGetupSuccess
            } else {
                LedgeTrapEventKind::LedgeGetupFailure
            },
            ledge_port,
            trap_port,
            damage_at_entry: open.damage_at_entry,
            is_under_100: open.damage_at_entry < 100,
            unresolved: !ledge_eliminated && !trap_eliminated,
        });
    }

    events
}

/// Ledge getup and ledge trap totals from the perspective of `port`.
#[must_use]
pub fn compute_ledge_trap_stats(events: &[LedgeTrapEvent], port: PortIndex) -> LedgeTrapStats {
    let mut stats = LedgeTrapStats::default();
    let s = &mut stats;
    for (i, event) in events.iter().enumerate() {
        if event.unresolved || events.get(i + 1).is_some_and(|next| next.unresolved) {
            continue;
        }
        let under = event.is_under_100;
        let (total, split) = match event.kind {
            LedgeTrapEventKind::LedgeGetupEntered if event.ledge_port == port => (
                &mut s.ledge_getup_situations,
                if under {
                    &mut s.ledge_getup_under_100_situations
                } else {
                    &mut s.ledge_getup_over_100_situations
                },
            ),
            LedgeTrapEventKind::LedgeGetupEntered if event.trap_port == port => (
                &mut s.ledge_trap_situations,
                if under {
                    &mut s.ledge_trap_under_100_situations
                } else {
                    &mut s.ledge_trap_over_100_situations
                },
            ),
            LedgeTrapEventKind::LedgeGetupSuccess if event.ledge_port == port => (
                &mut s.ledge_getup_successes,
                if under {
                    &mut s.ledge_getup_under_100_successes
                } else {
                    &mut s.ledge_getup_over_100_successes
                },
            ),
            LedgeTrapEventKind::LedgeGetupFailure if event.trap_port == port => (
                &mut s.ledge_trap_successes,
                if under {
                    &mut s.ledge_trap_under_100_successes
                } else {
                    &mut s.ledge_trap_over_100_successes
                },
            ),
            _ => continue,
        };
        *total += 1;
        *split += 1;
    }
    stats
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;
    use crate::test_support::{check_calls, json};

    #[test]
    fn maps_match_the_recorded_calls() {
        // The rest are public: see the conformance tests.
        let skipped = ["computeLedgeTrapEvents", "computeLedgeTrapStats"];
        check_calls("ledgeTrap", &skipped, |call| {
            let game = Game::new(call.replay(0));
            Some(json(match call.name.as_str() {
                "buildRecoveryMap" => build_recovery_map(&game),
                "buildLedgeMap" => build_ledge_map(&game),
                _ => return None,
            }))
        });
    }
}
