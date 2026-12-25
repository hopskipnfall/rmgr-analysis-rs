//! Following each exchange from its opening to the return to neutral.

use std::borrow::Cow;

use rmgr::{
    get_seated_ports, is_capture_state, is_dead_or_respawning_state, PortIndex, Replay, StateFrame,
};

use crate::game::Game;
use crate::ledge_trap::{build_ledge_map, build_recovery_map};
use crate::match_end::lost_last_stock;
use crate::neutral_moves::{attribute_opening_move, HitType, NeutralMoveAttribution};
use crate::recovery_heuristics::RecoveryVerdict;
use crate::recovery_verdicts::compute_recovery_verdict_spans;
use crate::stage_geometry::supports_neutral_analysis;

use super::opening::classify_neutral_opening;
use super::states::{build_angel_map, in_hitstun, is_actionable_state};
use super::types::{
    NeutralHitEvent, NeutralInteractionOutcome as Outcome, NeutralOpeningClassification,
    NeutralOpeningReason as Reason,
};

/// Frames of both players being free to act that reset the game to neutral (1 s).
pub const NEUTRAL_RESET_FRAMES: u32 = 60;

/// The most frames of both players being out of disadvantage after which a counter-hit still
/// reverses the exchange, rather than opening a new one.
pub const REVERSAL_MAX_ACTIONABLE_FRAMES: u32 = 20;

/// The other of the two players.
const fn other(side: usize) -> usize {
    1 - side
}

/// The two players on one frame. Arrays are indexed by the player's side, 0 or 1.
struct Moment<'a> {
    index: usize,
    frame: i32,
    states: [&'a StateFrame; 2],
    /// Caught on this frame or still.
    in_capture: [bool; 2],
    /// Freshly grabbed the other.
    grabbed: [bool; 2],
    /// Freshly hit or grabbed the other.
    landed: [bool; 2],
}

/// The first and last frame on which the victim was in a situation.
#[derive(Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
}

/// An exchange in progress.
struct Exchange {
    frame: i32,
    frame_index: usize,
    attacker: usize,
    hit_type: HitType,
    classification: NeutralOpeningClassification,
    attribution: Option<NeutralMoveAttribution>,
    is_reversal: bool,
    winner: Option<usize>,
    hits: [u32; 2],
    damage_at_entry: [u32; 2],
    stocks_at_entry: [i8; 2],
    edge_guard: Option<Span>,
    ledge_trap: Option<Span>,
    /// The attacker's hits when the victim was first edge-guarded or ledge-trapped.
    hits_before_situation: Option<u32>,
    consecutive_actionable_frames: u32,
    last_hit_frame_index: usize,
    kill_frame_index: Option<usize>,
}

impl Exchange {
    fn victim(&self) -> usize {
        other(self.attacker)
    }

    fn count_hit(&mut self, side: usize, frame_index: usize) {
        self.hits[side] += 1;
        self.last_hit_frame_index = frame_index;
        self.consecutive_actionable_frames = 0;
    }

    /// The victim is being edge-guarded or ledge-trapped on this frame.
    fn enter_situation(&mut self, ledge: bool, index: usize) {
        let attacker_hits = self.hits[self.attacker];
        let slot = if ledge {
            &mut self.ledge_trap
        } else {
            &mut self.edge_guard
        };
        match slot {
            Some(span) => span.end = index,
            None => {
                *slot = Some(Span {
                    start: index,
                    end: index,
                });
                self.hits_before_situation.get_or_insert(attacker_hits);
            }
        }
        self.winner = Some(self.attacker);
    }

    fn damage_dealt(&self, damage_now: [u32; 2]) -> [u32; 2] {
        [0, 1].map(|side| damage_now[other(side)].saturating_sub(self.damage_at_entry[other(side)]))
    }

    /// Whoever was ahead, or else whoever dealt more damage, the attacker on a tie.
    fn winner_on_damage(&self, damage_now: [u32; 2]) -> usize {
        let dealt = self.damage_dealt(damage_now);
        self.winner.unwrap_or_else(|| {
            if dealt[self.victim()] > dealt[self.attacker] {
                self.victim()
            } else {
                self.attacker
            }
        })
    }

    fn outcome_for(&self, winner: usize) -> Outcome {
        if winner == self.attacker {
            Outcome::Reset
        } else {
            Outcome::Reversal
        }
    }

    #[allow(clippy::too_many_arguments)] // how and when it ended
    fn finish(
        self,
        ports: [PortIndex; 2],
        end_frame: i32,
        end_frame_index: usize,
        damage_now: [u32; 2],
        winner: usize,
        converted_to_kill: bool,
        outcome: Outcome,
    ) -> NeutralHitEvent {
        let (attacker, victim) = (self.attacker, self.victim());
        let dealt = self.damage_dealt(damage_now);
        let total_hits = self.hits[attacker];
        let pre_situation_hits = self.hits_before_situation.unwrap_or(total_hits);
        let spot = self.classification.victim_spot;
        let (attacker_move, attacker_projectile_kind) = match self.attribution {
            Some(a) => (Some(a.move_id), a.projectile_kind),
            None => (None, None::<Cow<'static, str>>),
        };
        NeutralHitEvent {
            frame: self.frame,
            frame_index: self.frame_index,
            end_frame,
            end_frame_index,
            attacker_port: ports[attacker],
            victim_port: ports[victim],
            hit_type: self.hit_type,
            reason: self.classification.reason,
            reason_detail: self.classification.reason_detail,
            attacker_move,
            attacker_projectile_kind,
            victim_move: self.classification.victim_move,
            is_reversal: self.is_reversal,
            victim_zone: spot.map(|s| s.zone),
            victim_cornered: spot.is_some_and(|s| s.cornered),
            winner_port: ports[winner],
            total_hits_landed: total_hits,
            pre_situation_hits,
            situation_hits: total_hits - pre_situation_hits,
            attacker_start_damage: self.damage_at_entry[attacker],
            victim_start_damage: self.damage_at_entry[victim],
            total_damage_dealt: dealt[attacker],
            damage_taken_during_advantage: dealt[victim],
            converted_to_edge_guard: self.edge_guard.is_some(),
            converted_to_ledge_trap: self.ledge_trap.is_some(),
            converted_to_kill,
            outcome,
            opening_end_frame_index: self.frame_index + 30,
            last_hit_frame_index: self.last_hit_frame_index,
            edge_guard_start_frame_index: self.edge_guard.map(|s| s.start),
            edge_guard_end_frame_index: self.edge_guard.map(|s| s.end),
            ledge_trap_start_frame_index: self.ledge_trap.map(|s| s.start),
            ledge_trap_end_frame_index: self.ledge_trap.map(|s| s.end),
            kill_frame_index: self.kill_frame_index,
        }
    }
}

/// What the finder looks up on every frame.
struct Finder<'a, 'g> {
    game: &'a Game<'g>,
    ports: [PortIndex; 2],
    recovery: Vec<Option<PortIndex>>,
    ledge: Vec<Option<PortIndex>>,
    angel: Vec<bool>,
}

impl Finder<'_, '_> {
    fn replay(&self) -> &Replay {
        self.game.replay()
    }

    fn previous_state(&self, index: usize, side: usize) -> Option<&StateFrame> {
        self.game.state(index.checked_sub(1)?, self.ports[side])
    }

    fn damaged(&self, moment: &Moment<'_>, side: usize) -> bool {
        self.previous_state(moment.index, side)
            .is_some_and(|prev| moment.states[side].damage_percent > prev.damage_percent)
    }

    fn in_disadvantage(&self, moment: &Moment<'_>) -> bool {
        self.recovery[moment.index].is_some()
            || self.ledge[moment.index].is_some()
            || self.angel[moment.index]
            || moment
                .states
                .iter()
                .any(|s| is_dead_or_respawning_state(s.action_state_id))
    }

    /// Whether the recovery classifier had already given up on the port: knocking them offstage
    /// then sets up no edge guard.
    fn is_hopeless(&self, port: PortIndex, index: usize) -> bool {
        compute_recovery_verdict_spans(self.game)
            .iter()
            .any(|span| {
                span.port == port
                    && span.verdict == RecoveryVerdict::Dead
                    && (span.verdict_frame_index..=span.hold_end_frame_index).contains(&index)
            })
    }

    fn open(&self, moment: &Moment<'_>, attacker: usize, is_reversal: bool) -> Exchange {
        let index = moment.index;
        let hit_type = if moment.grabbed[attacker] {
            HitType::Grab
        } else {
            HitType::Attack
        };
        let (attacker_port, victim_port) = (self.ports[attacker], self.ports[other(attacker)]);
        let mut hits = [0, 0];
        hits[attacker] = 1;
        Exchange {
            frame: moment.frame,
            frame_index: index,
            attacker,
            hit_type,
            classification: classify_neutral_opening(self.game, index, victim_port, attacker_port),
            attribution: attribute_opening_move(
                self.replay(),
                index,
                attacker_port,
                victim_port,
                hit_type,
            ),
            is_reversal,
            winner: is_reversal.then_some(attacker),
            hits,
            damage_at_entry: [0, 1].map(|side| {
                self.previous_state(index, side)
                    .unwrap_or(moment.states[side])
                    .damage_percent
            }),
            stocks_at_entry: moment.states.map(|s| s.stocks_remaining),
            edge_guard: None,
            ledge_trap: None,
            hits_before_situation: None,
            consecutive_actionable_frames: 0,
            last_hit_frame_index: index,
            kill_frame_index: None,
        }
    }

    /// An exchange that began with both players hitting each other.
    fn open_trade(&self, moment: &Moment<'_>) -> Exchange {
        let mut exchange = self.open(moment, self.trade_winner(moment), false);
        exchange.hits = [1, 1];
        exchange.classification.reason = Reason::Trade;
        exchange.classification.reason_detail = Some("Simultaneous trade".into());
        exchange
    }

    /// Who came out ahead on a trade: the most damage, then the longest hitstun, then what
    /// followed in the next half second, then the opponent closest to a KO.
    fn trade_winner(&self, moment: &Moment<'_>) -> usize {
        let index = moment.index;
        let posts = moment.states;
        // The side with more of something that happened to the other.
        let better = |to_other: [u32; 2]| {
            (to_other[0] != to_other[1]).then(|| usize::from(to_other[1] > to_other[0]))
        };

        let dealt = [0, 1].map(|side| {
            self.previous_state(index, other(side)).map_or(0, |prev| {
                posts[other(side)]
                    .damage_percent
                    .saturating_sub(prev.damage_percent)
            })
        });
        if let Some(winner) = better(dealt) {
            return winner;
        }

        let stun = [0, 1].map(|side| {
            let state = posts[other(side)];
            u32::from(if in_hitstun(state) {
                state.hitstun_counter
            } else {
                0
            })
        });
        if let Some(winner) = better(stun) {
            return winner;
        }

        let mut first_actionable = None;
        let mut last = posts;
        let end = (self.replay().frames.len().saturating_sub(1)).min(index + 30);
        for f in index + 1..=end {
            let [Some(a), Some(b)] = self.ports.map(|port| self.game.state(f, port)) else {
                break;
            };
            last = [a, b];
            if first_actionable.is_none() {
                let free = last.map(|s| is_actionable_state(s.action_state_id, s.hitstun_counter));
                if free[0] != free[1] {
                    first_actionable = Some(usize::from(free[1]));
                }
            }
        }
        let follow_up = [0, 1].map(|side| {
            last[other(side)]
                .damage_percent
                .saturating_sub(posts[other(side)].damage_percent)
        });
        better(follow_up)
            .or(first_actionable)
            .or_else(|| better([0, 1].map(|side| posts[other(side)].damage_percent)))
            .unwrap_or(index % 2)
    }

    /// The opening on a frame of neutral, if any.
    fn opening(&self, moment: &Moment<'_>) -> Option<Exchange> {
        if self.in_disadvantage(moment) {
            return None;
        }
        let traded = [0, 1].into_iter().any(|side| {
            moment.landed[side] && (moment.landed[other(side)] || self.damaged(moment, side))
        });
        if traded {
            return Some(self.open_trade(moment));
        }
        let attacker = moment.landed.iter().position(|&landed| landed)?;
        Some(self.open(moment, attacker, false))
    }

    /// Takes an open exchange one frame on. Returns the exchange that is open afterwards.
    fn advance(
        &self,
        mut active: Exchange,
        moment: &Moment<'_>,
        events: &mut Vec<NeutralHitEvent>,
    ) -> Option<Exchange> {
        let index = moment.index;
        let (att, vic) = (active.attacker, active.victim());
        let damage = moment.states.map(|s| s.damage_percent);
        let lost_stock =
            |side: usize| moment.states[side].stocks_remaining < active.stocks_at_entry[side];

        // The attacker losing a stock is a self-destruct or a reversal KO.
        if lost_stock(vic) || lost_stock(att) {
            let converted = lost_stock(vic);
            let winner = if converted { att } else { vic };
            active.kill_frame_index = Some(index);
            events.push(active.finish(
                self.ports,
                moment.frame,
                index,
                damage,
                winner,
                converted,
                Outcome::Ko,
            ));
            return None;
        }

        let recovering = self.recovery[index];
        if recovering == Some(self.ports[vic]) && !self.is_hopeless(self.ports[vic], index) {
            active.enter_situation(false, index);
        } else if recovering == Some(self.ports[att]) {
            active.winner = Some(vic);
        }
        if self.ledge[index] == Some(self.ports[vic]) {
            active.enter_situation(true, index);
        } else if self.ledge[index] == Some(self.ports[att]) {
            active.winner = Some(vic);
        }

        match (moment.landed[att], moment.landed[vic]) {
            (true, false) => active.count_hit(att, index),
            (true, true) => {
                active.count_hit(att, index);
                active.count_hit(vic, index);
            }
            (false, true) => {
                // The attacker's count can go up on a frame where the victim was also hit.
                let also_hit = self.damaged(moment, vic);
                let recently = |span: Option<Span>| span.is_some_and(|s| index - s.end <= 30);
                let reversal = self.recovery[index].is_some()
                    || self.ledge[index].is_some()
                    || recently(active.edge_guard)
                    || recently(active.ledge_trap)
                    || active.consecutive_actionable_frames <= REVERSAL_MAX_ACTIONABLE_FRAMES;

                if also_hit && reversal {
                    active.count_hit(att, index);
                    active.count_hit(vic, index);
                } else {
                    let (winner, outcome) = if reversal {
                        (vic, Outcome::Reversal)
                    } else {
                        (active.winner_on_damage(damage), Outcome::Reset)
                    };
                    events.push(active.finish(
                        self.ports,
                        moment.frame,
                        index,
                        damage,
                        winner,
                        false,
                        outcome,
                    ));
                    // Neutral had settled, so a trade here is decided on its own merits.
                    return Some(if also_hit {
                        self.open_trade(moment)
                    } else {
                        self.open(moment, vic, reversal)
                    });
                }
            }
            (false, false) => {}
        }

        let both_free = !self.in_disadvantage(moment)
            && [0, 1].into_iter().all(|side| {
                let state = moment.states[side];
                is_actionable_state(state.action_state_id, state.hitstun_counter)
                    && state.combo_hit_count == 0
                    && !moment.in_capture[side]
            });
        if !both_free {
            active.consecutive_actionable_frames = 0;
            return Some(active);
        }
        active.consecutive_actionable_frames += 1;
        if active.consecutive_actionable_frames < NEUTRAL_RESET_FRAMES {
            return Some(active);
        }
        let winner = active.winner_on_damage(damage);
        let outcome = active.outcome_for(winner);
        events.push(active.finish(
            self.ports,
            moment.frame,
            index,
            damage,
            winner,
            false,
            outcome,
        ));
        None
    }

    fn run(&self) -> Vec<NeutralHitEvent> {
        let replay = self.replay();
        let mut events = Vec::new();
        let mut active = None;
        let mut last_combo = [0, 0];
        let mut was_in_capture = [false, false];

        for (index, frame) in replay.frames.iter().enumerate() {
            let [Some(a), Some(b)] = self.ports.map(|port| self.game.state(index, port)) else {
                continue;
            };
            let states = [a, b];
            let in_capture = states.map(|s| is_capture_state(s.action_state_id));
            let grabbed =
                [0, 1].map(|side| in_capture[other(side)] && !was_in_capture[other(side)]);
            let landed = [0, 1].map(|side| {
                let target = other(side);
                (states[target].combo_hit_count > last_combo[target] && !was_in_capture[target])
                    || grabbed[side]
            });
            let moment = Moment {
                index,
                frame: frame.frame,
                states,
                in_capture,
                grabbed,
                landed,
            };

            active = match active {
                None => self.opening(&moment),
                Some(exchange) => self.advance(exchange, &moment, &mut events),
            };

            last_combo = states.map(|s| s.combo_hit_count);
            was_in_capture = in_capture;
        }

        // Still open when the match ends.
        if let Some(active) = active {
            let end = replay.frames.len().saturating_sub(1);
            let damage = self
                .ports
                .map(|port| self.game.state(end, port).map_or(0, |s| s.damage_percent));
            let end_frame = replay.frames.last().map_or(active.frame, |f| f.frame);
            let knocked_out = lost_last_stock(replay, self.ports[active.victim()]);
            // The attacker can also be the one who lost: a KO, but not a conversion.
            let attacker_out = !knocked_out && lost_last_stock(replay, self.ports[active.attacker]);
            let ahead = active.winner_on_damage(damage);
            let (winner, outcome) = if knocked_out {
                (active.attacker, Outcome::Ko)
            } else if attacker_out {
                (active.victim(), Outcome::Ko)
            } else {
                (ahead, active.outcome_for(ahead))
            };
            events.push(active.finish(
                self.ports,
                end_frame,
                end,
                damage,
                winner,
                knocked_out,
                outcome,
            ));
        }

        events
    }
}

fn find_events(game: &Game<'_>) -> Vec<NeutralHitEvent> {
    let replay = game.replay();
    let &[port_a, port_b] = get_seated_ports(replay).as_slice() else {
        return Vec::new();
    };
    if !supports_neutral_analysis(replay.match_settings.as_ref().map(|s| s.stage_id)) {
        return Vec::new();
    }
    let ports = [port_a, port_b];
    Finder {
        game,
        ports,
        recovery: build_recovery_map(game),
        ledge: build_ledge_map(game),
        angel: build_angel_map(replay, ports),
    }
    .run()
}

/// Every exchange of a match in order. Empty unless it is one-on-one on a stage with neutral
/// analysis.
///
/// An exchange runs from the opening hit or grab through follow-ups and edge guards or ledge
/// traps, until both players have been free to act for [`NEUTRAL_RESET_FRAMES`], a stock is lost
/// or the other player turns it around.
pub fn compute_neutral_hit_events<'g>(game: &'g Game<'_>) -> &'g [NeutralHitEvent] {
    game.neutral_hit_events.get_or_init(|| find_events(game))
}
