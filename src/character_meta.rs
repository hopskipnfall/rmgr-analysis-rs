//! Situations particular to some fighters: Jigglypuff's forward throw follow-ups, and the shield
//! pressure of Ness and Yoshi.

use rmgr::{
    get_seated_ports, is_capture_state, is_jigglypuff_character, is_ness_character,
    is_shield_break_state, is_shield_stun_state, is_yoshi_character, ActionStateId, PortIndex,
    Replay,
};

use crate::game::Game;

/// Whether there is anything here to say about this character.
#[must_use]
pub const fn has_character_meta(character_id: u8) -> bool {
    is_jigglypuff_character(character_id)
        || is_ness_character(character_id)
        || is_yoshi_character(character_id)
}

fn character_of(replay: &Replay, port: PortIndex) -> Option<u8> {
    let settings = replay.match_settings.as_ref()?;
    settings.character_id.get(usize::from(port)).copied()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum JigglypuffFThrowEventKind {
    FthrowEntered,
    FthrowSuccess,
    FthrowFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct JigglypuffFThrowEvent {
    pub frame: i32,
    pub frame_index: usize,
    pub kind: JigglypuffFThrowEventKind,
    pub puff_port: PortIndex,
    pub victim_port: PortIndex,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub followup_hits: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct JigglypuffFThrowStats {
    pub total_throws: u32,
    pub followup_successes: u32,
    pub no_followups: u32,
    /// A percentage of the throws with an outcome.
    pub followup_rate: Option<f64>,
}

/// How long after the combo counter resets a hit still counts as a follow-up, in frames.
pub const FTHROW_GRACE_WINDOW_FRAMES: usize = 30;

/// Every Jigglypuff forward throw, and whether another hit followed it.
#[must_use]
pub fn compute_jigglypuff_fthrow_events(game: &Game<'_>) -> Vec<JigglypuffFThrowEvent> {
    use JigglypuffFThrowEventKind as Kind;

    let replay = game.replay();
    let mut events = Vec::new();
    let seated = get_seated_ports(replay);
    let [port_0, port_1] = seated[..] else {
        return events;
    };

    for (puff_port, victim_port) in [(port_0, port_1), (port_1, port_0)] {
        if !character_of(replay, puff_port).is_some_and(is_jigglypuff_character) {
            continue;
        }
        let mut push = |f: usize, kind, followup_hits| {
            events.push(JigglypuffFThrowEvent {
                frame: f as i32,
                frame_index: f,
                kind,
                puff_port,
                victim_port,
                followup_hits,
            });
        };

        let mut in_sequence = false;
        let mut throwing = false;
        let mut base_combo = 0;
        let mut base_damage = 0;
        let mut reset_frame: Option<usize> = None;

        for f in 0..replay.frames.len() {
            let (Some(puff), Some(opp)) = (game.state(f, puff_port), game.state(f, victim_port))
            else {
                continue;
            };
            let is_fthrow = puff.action_state_id == ActionStateId::THROW_F;

            if is_fthrow && !throwing {
                throwing = true;
                in_sequence = true;
                reset_frame = None;
                base_combo = opp.combo_hit_count;
                base_damage = opp.damage_percent;
                push(f, Kind::FthrowEntered, None);
            } else if throwing {
                // The throw's own release hit is not a follow-up.
                base_combo = base_combo.max(opp.combo_hit_count);
                base_damage = base_damage.max(opp.damage_percent);
                if !is_fthrow {
                    throwing = false;
                }
            }

            if !in_sequence || throwing {
                continue;
            }
            let hit_landed = opp.damage_percent > base_damage
                || match reset_frame {
                    None => opp.combo_hit_count > base_combo,
                    Some(_) => opp.combo_hit_count > 0,
                };
            if hit_landed {
                push(f, Kind::FthrowSuccess, Some(opp.combo_hit_count.max(1)));
                in_sequence = false;
                reset_frame = None;
            } else if opp.combo_hit_count == 0 {
                match reset_frame {
                    None => reset_frame = Some(f),
                    Some(reset) if f - reset >= FTHROW_GRACE_WINDOW_FRAMES => {
                        push(f, Kind::FthrowFailure, None);
                        in_sequence = false;
                        reset_frame = None;
                    }
                    Some(_) => {}
                }
            }
        }

        // The replay ended without a follow-up.
        if in_sequence {
            push(replay.frames.len() - 1, Kind::FthrowFailure, None);
        }
    }

    events.sort_by_key(|e| e.frame_index);
    events
}

#[must_use]
pub fn compute_jigglypuff_fthrow_stats(
    events: &[JigglypuffFThrowEvent],
    puff_port: PortIndex,
) -> JigglypuffFThrowStats {
    let count = |kind| {
        events
            .iter()
            .filter(|e| e.puff_port == puff_port && e.kind == kind)
            .count() as u32
    };
    let followup_successes = count(JigglypuffFThrowEventKind::FthrowSuccess);
    let no_followups = count(JigglypuffFThrowEventKind::FthrowFailure);
    let resolved = followup_successes + no_followups;
    JigglypuffFThrowStats {
        total_throws: count(JigglypuffFThrowEventKind::FthrowEntered),
        followup_successes,
        no_followups,
        followup_rate: (resolved > 0)
            .then(|| (f64::from(followup_successes) / f64::from(resolved)) * 100.0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum JigglypuffFThrowOutcome {
    Success,
    Failure,
    Open,
}

/// One forward throw with its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct JigglypuffFThrowSituation {
    pub entered_frame: i32,
    pub entered_frame_index: usize,
    pub outcome_frame_index: usize,
    pub puff_port: PortIndex,
    pub victim_port: PortIndex,
    pub followup_hits: u32,
    pub outcome: JigglypuffFThrowOutcome,
}

/// Pairs each throw with the event that resolved it.
#[must_use]
pub fn get_jigglypuff_fthrow_situations(
    events: &[JigglypuffFThrowEvent],
    puff_port: PortIndex,
) -> Vec<JigglypuffFThrowSituation> {
    use JigglypuffFThrowEventKind as Kind;

    let situation =
        |entered: &JigglypuffFThrowEvent, end, followup_hits, outcome| JigglypuffFThrowSituation {
            entered_frame: entered.frame,
            entered_frame_index: entered.frame_index,
            outcome_frame_index: end,
            puff_port: entered.puff_port,
            victim_port: entered.victim_port,
            followup_hits,
            outcome,
        };
    let mut situations = Vec::new();
    let mut entered: Option<&JigglypuffFThrowEvent> = None;

    for event in events.iter().filter(|e| e.puff_port == puff_port) {
        let outcome = match event.kind {
            Kind::FthrowEntered => {
                if let Some(open) = entered.replace(event) {
                    let end = event.frame_index;
                    situations.push(situation(open, end, 0, JigglypuffFThrowOutcome::Open));
                }
                continue;
            }
            Kind::FthrowSuccess => JigglypuffFThrowOutcome::Success,
            Kind::FthrowFailure => JigglypuffFThrowOutcome::Failure,
        };
        if let Some(open) = entered.take() {
            let hits = event.followup_hits.unwrap_or(0);
            situations.push(situation(open, event.frame_index, hits, outcome));
        }
    }

    if let Some(open) = entered {
        let end = open.frame_index;
        situations.push(situation(open, end, 0, JigglypuffFThrowOutcome::Open));
    }
    situations
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum ShieldPressureEventKind {
    ShieldPressureEntered,
    ShieldBreak,
    ShieldGrab,
    ShieldEscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum ShieldPressureOutcome {
    ShieldBreak,
    ShieldGrab,
    ShieldEscape,
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ShieldPressureEvent {
    pub frame: i32,
    pub frame_index: usize,
    pub kind: ShieldPressureEventKind,
    pub attacker_port: PortIndex,
    pub defender_port: PortIndex,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub hits_on_shield: Option<u32>,
}

/// One run of pressure with its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ShieldPressureSituation {
    pub entered_frame: i32,
    pub entered_frame_index: usize,
    pub outcome_frame_index: usize,
    pub attacker_port: PortIndex,
    pub defender_port: PortIndex,
    pub hits_on_shield: u32,
    pub outcome: ShieldPressureOutcome,
}

/// Pairs each run of pressure with the event that resolved it.
#[must_use]
pub fn get_shield_pressure_situations(
    events: &[ShieldPressureEvent],
    attacker_port: PortIndex,
) -> Vec<ShieldPressureSituation> {
    use ShieldPressureEventKind as Kind;

    let situation =
        |entered: &ShieldPressureEvent, end, hits: Option<u32>, outcome| ShieldPressureSituation {
            entered_frame: entered.frame,
            entered_frame_index: entered.frame_index,
            outcome_frame_index: end,
            attacker_port: entered.attacker_port,
            defender_port: entered.defender_port,
            hits_on_shield: hits.or(entered.hits_on_shield).unwrap_or(2),
            outcome,
        };
    let mut situations = Vec::new();
    let mut entered: Option<&ShieldPressureEvent> = None;

    for event in events.iter().filter(|e| e.attacker_port == attacker_port) {
        let outcome = match event.kind {
            Kind::ShieldPressureEntered => {
                if let Some(open) = entered.replace(event) {
                    let end = event.frame_index;
                    situations.push(situation(open, end, None, ShieldPressureOutcome::Open));
                }
                continue;
            }
            Kind::ShieldBreak => ShieldPressureOutcome::ShieldBreak,
            Kind::ShieldGrab => ShieldPressureOutcome::ShieldGrab,
            Kind::ShieldEscape => ShieldPressureOutcome::ShieldEscape,
        };
        if let Some(open) = entered.take() {
            let hits = event.hits_on_shield;
            situations.push(situation(open, event.frame_index, hits, outcome));
        }
    }

    if let Some(open) = entered {
        let end = open.frame_index;
        situations.push(situation(open, end, None, ShieldPressureOutcome::Open));
    }
    situations
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ShieldPressureStats {
    /// Runs of at least two hits on shield.
    pub total_pressures: u32,
    pub shield_breaks: u32,
    pub grabs: u32,
    pub neither: u32,
    pub shield_break_rate: Option<f64>,
    pub grab_rate: Option<f64>,
    pub conversion_rate: Option<f64>,
}

/// How long after the last hit on shield a grab still counts, in frames.
pub const SHIELD_PRESSURE_GRACE_WINDOW_FRAMES: usize = 30;

/// Attacks of Ness and Yoshi that hit a shield at least twice, and what came of them: a shield
/// break, a grab, or neither.
#[must_use]
pub fn compute_shield_pressure_events(replay: &Replay) -> Vec<ShieldPressureEvent> {
    use ShieldPressureEventKind as Kind;

    let mut events = Vec::new();
    let seated = get_seated_ports(replay);
    let [port_0, port_1] = seated[..] else {
        return events;
    };

    for (attacker_port, defender_port) in [(port_0, port_1), (port_1, port_0)] {
        let presses = character_of(replay, attacker_port)
            .is_some_and(|id| is_ness_character(id) || is_yoshi_character(id));
        if !presses {
            continue;
        }
        let mut push = |f: usize, kind, hits| {
            events.push(ShieldPressureEvent {
                frame: f as i32,
                frame_index: f,
                kind,
                attacker_port,
                defender_port,
                hits_on_shield: Some(hits),
            });
        };

        let mut in_pressure = false;
        let mut hits = 0;
        let mut last_defender_state = 0;
        let mut two_hits = false;
        let mut last_stun_frame = 0;
        let mut resolved = false;

        for (f, frame) in replay.frames.iter().enumerate() {
            let state = |port| frame.port(port).and_then(|p| p.state.as_ref());
            let (Some(attacker), Some(defender)) = (state(attacker_port), state(defender_port))
            else {
                continue;
            };

            let in_shield_stun = is_shield_stun_state(defender.action_state_id);
            let in_shield_break = is_shield_break_state(defender.action_state_id);
            let attacker_grabbing = (ActionStateId::GRAB..=ActionStateId::THROW_B)
                .contains(&attacker.action_state_id)
                || is_capture_state(defender.action_state_id);

            if in_shield_stun {
                if !in_pressure {
                    in_pressure = true;
                    hits = 1;
                    two_hits = false;
                    resolved = false;
                } else if last_defender_state != ActionStateId::SHIELD_STUN
                    || defender.action_frame_counter == 0
                {
                    hits += 1;
                    if hits >= 2 && !two_hits {
                        two_hits = true;
                        push(f, Kind::ShieldPressureEntered, hits);
                    }
                }
                last_stun_frame = f;
            }

            let expired = f - last_stun_frame > SHIELD_PRESSURE_GRACE_WINDOW_FRAMES;
            if in_pressure && two_hits && !resolved {
                let outcome = if in_shield_break {
                    Some(Kind::ShieldBreak)
                } else if attacker_grabbing && !expired {
                    Some(Kind::ShieldGrab)
                } else if expired {
                    Some(Kind::ShieldEscape)
                } else {
                    None
                };
                if let Some(kind) = outcome {
                    push(f, kind, hits);
                    resolved = true;
                    in_pressure = false;
                }
            } else if in_pressure && !two_hits && expired {
                in_pressure = false;
            }

            last_defender_state = defender.action_state_id;
        }

        if in_pressure && two_hits && !resolved {
            push(replay.frames.len() - 1, Kind::ShieldEscape, hits);
        }
    }

    events.sort_by_key(|e| e.frame_index);
    events
}

#[must_use]
pub fn compute_shield_pressure_stats(
    events: &[ShieldPressureEvent],
    attacker_port: PortIndex,
) -> ShieldPressureStats {
    let count = |kind| {
        events
            .iter()
            .filter(|e| e.attacker_port == attacker_port && e.kind == kind)
            .count() as u32
    };
    let total_pressures = count(ShieldPressureEventKind::ShieldPressureEntered);
    let shield_breaks = count(ShieldPressureEventKind::ShieldBreak);
    let grabs = count(ShieldPressureEventKind::ShieldGrab);
    let rate =
        |n| (total_pressures > 0).then(|| (f64::from(n) / f64::from(total_pressures)) * 100.0);
    ShieldPressureStats {
        total_pressures,
        shield_breaks,
        grabs,
        neither: count(ShieldPressureEventKind::ShieldEscape),
        shield_break_rate: rate(shield_breaks),
        grab_rate: rate(grabs),
        conversion_rate: rate(shield_breaks + grabs),
    }
}
