//! Combos, the kill combos among them, and the chances to escape a string of them.

use std::collections::{BTreeMap, BTreeSet};

use rmgr::{
    get_seated_ports, is_capture_state, is_dead_or_respawning_state, is_item_held,
    is_ledge_grab_state, ItemUpdate, PortIndex, Replay, StateFrame,
};

use crate::action_states::{
    is_dizzy_state, is_down_bound_state, is_missed_tech_state, is_prone_state, is_roll_state,
    is_shield_break_action_state, is_sleep_state,
};
use crate::classified_situations::{
    compute_classified_situations, ClassifiedSituation, SituationCategory,
};
use crate::edge_guard::{is_hitstun_state, EdgeGuardEventKind};
use crate::game::Game;
use crate::match_end::last_stock_loss_unrecorded;

/// Frames before a combo's start to seek to when jumping to it (1 s).
pub const COMBO_JUMP_LEAD_IN_FRAMES: usize = 60;

/// Longest combo meter reset (0.5 s) that [`join_combos_across_gaps`] still treats as one combo.
pub const COMBO_GAP_MAX_FRAMES: u32 = 30;

/// One combo, killing or not.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Combo {
    pub id: String,
    /// Kills are numbered 1, 2, 3...; combos that did not kill are all 0.
    pub combo_index: u32,
    pub attacker_port: PortIndex,
    pub victim_port: PortIndex,
    pub start_frame: i32,
    pub start_frame_index: usize,
    pub end_frame: i32,
    pub end_frame_index: usize,
    pub jump_frame_index: usize,
    pub hit_count: u32,
    pub start_damage: u32,
    pub end_damage: u32,
    pub damage_dealt: u32,
    /// Whether the combo took the stock: see [`compute_kill_combos`].
    pub killed: bool,
    /// The last frame the victim was still being comboed. Gaps between combos are measured from
    /// here.
    pub combo_end_frame: i32,
    pub combo_end_frame_index: usize,
}

/// A [`Combo`] that took the stock.
pub type KillCombo = Combo;

/// The classifier's "entered a recovery situation" and this module's "hitstun ended" see the same
/// event by different rules, so they can land on adjacent frames.
const HOPELESS_MATCH_FRAME_TOLERANCE: usize = 5;

/// Whether one of the victim's recovery situations that opened at about the frame a combo's hitstun
/// ended matches.
fn situation_at_combo_end(
    situations: &[ClassifiedSituation],
    victim_port: PortIndex,
    around_frame_index: usize,
    matches: impl Fn(&ClassifiedSituation) -> bool,
) -> Option<&ClassifiedSituation> {
    situations.iter().find(|situation| {
        situation.recovering_port == victim_port
            && matches(situation)
            && situation.entered_frame_index.abs_diff(around_frame_index)
                <= HOPELESS_MATCH_FRAME_TOLERANCE
    })
}

/// A combo being tracked: still running, or waiting to see whether its victim dies.
#[derive(Debug, Clone, Copy)]
struct Tracker {
    attacker_port: PortIndex,
    victim_port: PortIndex,
    start_frame: i32,
    start_frame_index: usize,
    damage_at_start: u32,
    max_combo_hits: u32,
    last_combo_hit_count: u32,
    stocks_at_start: i8,
    last_combo_frame: i32,
    last_combo_frame_index: usize,
    last_combo_damage: u32,
}

/// Where a combo stopped.
#[derive(Debug, Clone, Copy)]
struct End {
    frame: i32,
    frame_index: usize,
    damage: u32,
}

impl Tracker {
    /// The last frame the victim was comboed.
    fn last_comboed(&self) -> End {
        End {
            frame: self.last_combo_frame,
            frame_index: self.last_combo_frame_index,
            damage: self.last_combo_damage,
        }
    }
}

#[derive(Default)]
struct Found {
    combos: Vec<Combo>,
    kills: u32,
}

impl Found {
    fn push(&mut self, t: &Tracker, end: End, combo_index: u32, id: String) -> &mut Combo {
        let index = self.combos.len();
        self.combos.push(Combo {
            id,
            combo_index,
            attacker_port: t.attacker_port,
            victim_port: t.victim_port,
            start_frame: t.start_frame,
            start_frame_index: t.start_frame_index,
            end_frame: end.frame,
            end_frame_index: end.frame_index,
            jump_frame_index: t
                .start_frame_index
                .saturating_sub(COMBO_JUMP_LEAD_IN_FRAMES),
            hit_count: t.max_combo_hits,
            start_damage: t.damage_at_start,
            end_damage: end.damage,
            damage_dealt: end.damage.saturating_sub(t.damage_at_start),
            killed: false,
            combo_end_frame: end.frame,
            combo_end_frame_index: end.frame_index,
        });
        &mut self.combos[index]
    }

    /// `end` is where the kill happened; the combo itself ended on the last comboed frame.
    fn kill(&mut self, t: &Tracker, end: End, combo_end: End) {
        self.kills += 1;
        let number = self.kills;
        let id = format!("combo-{number}-{}", t.start_frame_index);
        let combo = self.push(t, end, number, id);
        combo.killed = true;
        combo.combo_end_frame = combo_end.frame;
        combo.combo_end_frame_index = combo_end.frame_index;
    }

    fn non_kill(&mut self, t: &Tracker) {
        let id = format!("combo-nokill-{}", t.start_frame_index);
        self.push(t, t.last_comboed(), 0, id);
    }
}

/// The frame scan behind [`compute_kill_combos`] and [`compute_combos`]. Kills are only tracked for
/// combos of at least `min_hits` hits, and are pushed in the order they are resolved.
fn scan_combos(game: &Game<'_>, min_hits: u32) -> Vec<Combo> {
    let replay = game.replay();
    let &[port_a, port_b] = get_seated_ports(replay).as_slice() else {
        return Vec::new();
    };
    let ports = [port_a, port_b];
    let mut found = Found::default();
    let situations = compute_classified_situations(game);

    let mut active_combos: [Option<Tracker>; 2] = [None; 2];
    // Over, but the victim has not landed, grabbed the ledge or been hit again.
    let mut pending_lethal: [Option<Tracker>; 2] = [None; 2];

    for (i, frame) in replay.frames.iter().enumerate() {
        let (Some(state_a), Some(state_b)) = (game.state(i, port_a), game.state(i, port_b)) else {
            continue;
        };
        let frame_number = frame.frame;

        for (side, victim) in [state_a, state_b].into_iter().enumerate() {
            let victim_port = ports[side];
            let attacker_port = ports[1 - side];
            let is_dead = is_dead_or_respawning_state(victim.action_state_id);
            let in_hitstun = is_hitstun_state(victim.action_state_id, victim.hitstun_counter);
            let in_capture = is_capture_state(victim.action_state_id);
            let now = End {
                frame: frame_number,
                frame_index: i,
                damage: victim.damage_percent,
            };

            if let Some(pending) = pending_lethal[side] {
                if victim.stocks_remaining < pending.stocks_at_start || is_dead {
                    let end = End {
                        damage: pending.last_combo_damage,
                        ..now
                    };
                    found.kill(&pending, end, pending.last_comboed());
                    pending_lethal[side] = None;
                    active_combos[side] = None;
                    continue;
                }
                // Landed, grabbed the ledge, or was damaged by a separate exchange.
                if (victim.grounded && !in_hitstun && !in_capture)
                    || is_ledge_grab_state(victim.action_state_id)
                    || victim.damage_percent > pending.last_combo_damage
                {
                    found.non_kill(&pending);
                    pending_lethal[side] = None;
                }
            }

            let active = active_combos[side];

            if is_dead {
                if let Some(active) = active {
                    if active.max_combo_hits >= min_hits {
                        found.kill(&active, now, now);
                    }
                    active_combos[side] = None;
                }
                continue;
            }

            let combo_hits = victim.combo_hit_count;
            if in_hitstun || in_capture || combo_hits > 0 {
                let previous_frame = i
                    .checked_sub(1)
                    .filter(|&p| replay.frames[p].frame == frame_number - 1)
                    .and_then(|p| game.state(p, victim_port));
                // The count dropping ends the previous combo. So does hitstun running out just
                // before a hit on the same frame (1 -> 0 -> 1).
                let restarted = active.is_some_and(|active| {
                    combo_hits > 0
                        && active.last_combo_hit_count > 0
                        && (combo_hits < active.last_combo_hit_count
                            || is_same_frame_hitstun_expiry_rehit(previous_frame, victim))
                });

                match active_combos[side].as_mut() {
                    Some(active) if !restarted => {
                        active.max_combo_hits = active.max_combo_hits.max(combo_hits);
                        if combo_hits > 0 {
                            active.last_combo_hit_count = combo_hits;
                        }
                        active.last_combo_frame = frame_number;
                        active.last_combo_frame_index = i;
                        active.last_combo_damage = victim.damage_percent;

                        // The stock was lost while directly in combo hitstun.
                        if victim.stocks_remaining < active.stocks_at_start {
                            if active.max_combo_hits >= min_hits {
                                found.kill(active, now, now);
                            }
                            active_combos[side] = None;
                        }
                    }
                    _ => {
                        // A new combo cancels any pending lethal tracking.
                        if let Some(stale) = pending_lethal[side].take() {
                            found.non_kill(&stale);
                        }
                        if let Some(active) =
                            active.filter(|a| restarted && a.max_combo_hits >= min_hits)
                        {
                            found.non_kill(&active);
                        }
                        // The previous frame's damage is from before the hit.
                        let damage_before = i
                            .checked_sub(1)
                            .and_then(|p| game.state(p, victim_port))
                            .map_or(victim.damage_percent, |state| state.damage_percent);
                        active_combos[side] = Some(Tracker {
                            attacker_port,
                            victim_port,
                            start_frame: frame_number,
                            start_frame_index: i,
                            damage_at_start: damage_before,
                            max_combo_hits: combo_hits.max(1),
                            last_combo_hit_count: combo_hits,
                            stocks_at_start: victim.stocks_remaining,
                            last_combo_frame: frame_number,
                            last_combo_frame_index: i,
                            last_combo_damage: victim.damage_percent,
                        });
                    }
                }
            } else if let Some(active) = active {
                if active.max_combo_hits >= min_hits {
                    // The classifier knows recovery physics: a hopeless position that did end in a
                    // death is a kill at once, whatever happens in between.
                    let hopeless = situation_at_combo_end(situations, victim_port, i, |s| {
                        s.category == SituationCategory::Hopeless
                            && !s.unresolved
                            && s.resolution_kind == EdgeGuardEventKind::RecoveryFailure
                    });
                    if let Some(situation) = hopeless {
                        let resolution = situation.resolution_frame_index;
                        let end = End {
                            frame: replay
                                .frames
                                .get(resolution)
                                .map_or(frame_number, |f| f.frame),
                            frame_index: resolution,
                            damage: game
                                .state(resolution, victim_port)
                                .map_or(victim.damage_percent, |state| state.damage_percent),
                        };
                        found.kill(&active, end, active.last_comboed());
                    } else if situation_at_combo_end(situations, victim_port, i, |s| {
                        s.category == SituationCategory::Contestable
                    })
                    .is_some()
                    {
                        // They could still get back: even if they die, this combo did not KO.
                        found.non_kill(&active);
                    } else {
                        // No verdict: see whether they die without landing, grabbing the ledge or
                        // taking damage.
                        pending_lethal[side] = Some(Tracker {
                            last_combo_damage: victim.damage_percent,
                            ..active
                        });
                    }
                }
                active_combos[side] = None;
            }
        }
    }

    // A combo still open when its victim lost their last stock killed: the recording stops before
    // the death shows. Whatever else is open never killed.
    for (side, port) in ports.into_iter().enumerate() {
        let pending = pending_lethal[side];
        let active = active_combos[side].filter(|a| a.max_combo_hits >= min_hits);
        let last_index = replay.frames.len().checked_sub(1);
        let lost = last_index.filter(|_| last_stock_loss_unrecorded(replay, port));
        if let Some(last_index) = lost {
            let end = End {
                frame: replay.frames[last_index].frame,
                frame_index: last_index,
                damage: game
                    .state(last_index, port)
                    .map_or(0, |state| state.damage_percent),
            };
            if let Some(active) = active {
                if let Some(pending) = pending {
                    found.non_kill(&pending);
                }
                found.kill(&active, end, active.last_comboed());
            } else if let Some(pending) = pending {
                found.kill(&pending, end, pending.last_comboed());
            }
            continue;
        }
        if let Some(pending) = pending {
            found.non_kill(&pending);
        }
        if let Some(active) = active {
            found.non_kill(&active);
        }
    }

    found.combos
}

/// Every kill combo, in the order they were resolved.
///
/// A kill combo is a continuous combo of at least 3 hits that takes the stock during the combo, or
/// ends in a position the recovery model says cannot be survived and is followed by the death. Where
/// the model has no verdict, dying without first landing, grabbing the ledge or being damaged by
/// another exchange counts too. Where it says the victim could still get back, it does not.
#[must_use]
pub fn compute_kill_combos<'g>(game: &'g Game<'_>) -> &'g [KillCombo] {
    game.kill_combos.get_or_init(|| {
        let mut combos = scan_combos(game, 3);
        combos.retain(|c| c.killed);
        combos
    })
}

/// [`compute_combos`] with every combo, without copying them.
pub(crate) fn all_combos<'g>(game: &'g Game<'_>) -> &'g [Combo] {
    game.combos.get_or_init(|| sorted_combos(game, 1))
}

fn sorted_combos(game: &Game<'_>, min_hits: u32) -> Vec<Combo> {
    let mut combos = scan_combos(game, min_hits);
    combos.sort_by_key(|c| c.start_frame_index);
    combos
}

/// Every true combo (continuous combo meter) with at least `min_hits` hits, killing or not, in
/// start order. `killed` follows the rules of [`compute_kill_combos`]; a combo that did not kill
/// ends on its last comboed frame.
#[must_use]
pub fn compute_combos(game: &Game<'_>, min_hits: u32) -> Vec<Combo> {
    if min_hits <= 1 {
        all_combos(game).to_vec()
    } else {
        sorted_combos(game, min_hits)
    }
}

/// Joins the combos, calling `on_join` with what has been joined so far and the combo that is about
/// to be added to it.
fn join_combos(
    combos: &[Combo],
    max_gap_frames: u32,
    mut on_join: impl FnMut(&Combo, &Combo),
) -> Vec<Combo> {
    let mut sorted: Vec<&Combo> = combos.iter().collect();
    sorted.sort_by_key(|c| c.start_frame);
    let mut joined: Vec<Combo> = Vec::new();
    let mut open_by_victim: BTreeMap<PortIndex, usize> = BTreeMap::new();
    let mut last_comboed_at: BTreeMap<PortIndex, i32> = BTreeMap::new();

    for combo in sorted {
        let open = open_by_victim.get(&combo.victim_port).copied();
        let previous = open.and_then(|index| joined.get_mut(index)).filter(|prev| {
            prev.attacker_port == combo.attacker_port
                && !prev.killed
                && i64::from(combo.start_frame) - i64::from(prev.combo_end_frame)
                    <= i64::from(max_gap_frames)
                // The victim has not comboed the attacker back in between.
                && !last_comboed_at
                    .get(&combo.attacker_port)
                    .is_some_and(|&at| at > prev.combo_end_frame)
        });
        if let Some(prev) = previous {
            on_join(prev, combo);
            prev.end_frame = combo.end_frame;
            prev.end_frame_index = combo.end_frame_index;
            prev.combo_end_frame = combo.combo_end_frame;
            prev.combo_end_frame_index = combo.combo_end_frame_index;
            prev.hit_count += combo.hit_count;
            prev.end_damage = combo.end_damage;
            prev.damage_dealt = combo.end_damage.saturating_sub(prev.start_damage);
            prev.killed = combo.killed;
        } else {
            open_by_victim.insert(combo.victim_port, joined.len());
            joined.push(combo.clone());
        }
        last_comboed_at.insert(combo.victim_port, combo.start_frame);
    }
    joined
}

/// Joins each attacker's consecutive combos on the same victim when the combo meter reset for at
/// most `max_gap_frames` and the victim did not combo the attacker back in between: "combos" in the
/// looser sense players use, where a dropped hit and a quick re-hit still count. Hit counts add up;
/// the joined combo killed if its last part did.
#[must_use]
pub fn join_combos_across_gaps(combos: &[Combo], max_gap_frames: u32) -> Vec<Combo> {
    join_combos(combos, max_gap_frames, |_, _| {})
}

/// Whether a fighter can act on a frame between the parts of a joined combo. Knockdowns lock the
/// player out of inputs, so they do not count.
pub(crate) fn is_actionable_in_combo_gap(action_state_id: u16, hitstun_counter: u16) -> bool {
    !(is_hitstun_state(action_state_id, hitstun_counter)
        || is_dead_or_respawning_state(action_state_id)
        || is_capture_state(action_state_id)
        || is_shield_break_action_state(action_state_id)
        || is_dizzy_state(action_state_id)
        || is_sleep_state(action_state_id)
        || is_prone_state(action_state_id)
        || is_down_bound_state(action_state_id)
        || is_missed_tech_state(action_state_id))
}

/// A window in which the victim of a string of hits could have acted.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ComboEscapeGap {
    pub victim_port: PortIndex,
    pub attacker_port: PortIndex,
    pub gap_start_frame: i32,
    pub gap_end_frame: i32,
    pub gap_start_frame_index: usize,
    pub gap_end_frame_index: usize,
    pub actionable_frame_indices: Vec<usize>,
    pub actionable_frame_count: usize,
    /// Where the victim was on the first actionable frame.
    pub anchor_world_x: f64,
    pub anchor_world_y: f64,
    pub anchor_facing_right: bool,
}

/// The first and last frame of a gap, as frame numbers and indices.
#[derive(Debug, Clone, Copy)]
struct Window {
    start_frame: i32,
    start_frame_index: usize,
    end_frame: i32,
    end_frame_index: usize,
}

/// `None` if the victim could not act on any of the frames.
fn escape_gap(
    game: &Game<'_>,
    victim_port: PortIndex,
    attacker_port: PortIndex,
    window: Window,
    actionable: Vec<usize>,
) -> Option<ComboEscapeGap> {
    let anchor = game.state(*actionable.first()?, victim_port);
    Some(ComboEscapeGap {
        victim_port,
        attacker_port,
        gap_start_frame: window.start_frame,
        gap_end_frame: window.end_frame,
        gap_start_frame_index: window.start_frame_index,
        gap_end_frame_index: window.end_frame_index,
        actionable_frame_count: actionable.len(),
        actionable_frame_indices: actionable,
        anchor_world_x: anchor.map_or(0.0, |state| f64::from(state.position_x)),
        anchor_world_y: anchor.map_or(0.0, |state| f64::from(state.position_y)),
        anchor_facing_right: anchor.is_none_or(|state| state.facing_direction > 0),
    })
}

fn actionable_frames(game: &Game<'_>, port: PortIndex, window: Window) -> Vec<usize> {
    (window.start_frame_index..=window.end_frame_index)
        .filter(|&f| {
            game.state(f, port).is_some_and(|state| {
                is_actionable_in_combo_gap(state.action_state_id, state.hitstun_counter)
            })
        })
        .collect()
}

/// Whether hitstun ran out and a new hit landed on the same frame. The game counts hitstun down
/// (opening a one frame escape window) and resets the combo count before it looks for hits, and only
/// the end of each frame is recorded.
fn is_same_frame_hitstun_expiry_rehit(prev: Option<&StateFrame>, curr: &StateFrame) -> bool {
    let Some(prev) = prev else { return false };
    !is_dead_or_respawning_state(prev.action_state_id)
        && !is_dead_or_respawning_state(curr.action_state_id)
        && curr.stocks_remaining == prev.stocks_remaining
        && prev.hitstun_counter == 1
        && is_hitstun_state(prev.action_state_id, prev.hitstun_counter)
        && prev.combo_hit_count >= 1
        && is_hitstun_state(curr.action_state_id, curr.hitstun_counter)
        && curr.combo_hit_count == 1
        && (curr.damage_percent > prev.damage_percent
            || curr.hitstun_counter > prev.hitstun_counter)
}

/// The windows the victim could have acted in between the parts of the combos that
/// [`join_combos_across_gaps`] joins. A gap with no such frame (locked in a grab, asleep) is left
/// out.
#[must_use]
pub fn compute_combo_escape_gaps(game: &Game<'_>, max_gap_frames: u32) -> Vec<ComboEscapeGap> {
    let mut gaps = Vec::new();
    join_combos(all_combos(game), max_gap_frames, |prev, combo| {
        let victim = combo.victim_port;
        let same_frame_rehit = combo.start_frame_index == prev.combo_end_frame_index + 1
            && i64::from(combo.start_frame) - i64::from(prev.combo_end_frame) == 1
            && game
                .state(combo.start_frame_index, victim)
                .is_some_and(|curr| {
                    let before = game.state(prev.combo_end_frame_index, victim);
                    is_same_frame_hitstun_expiry_rehit(before, curr)
                });
        // Strictly between the two combos, or the re-hit frame itself.
        let window = if same_frame_rehit {
            Window {
                start_frame: combo.start_frame,
                start_frame_index: combo.start_frame_index,
                end_frame: combo.start_frame,
                end_frame_index: combo.start_frame_index,
            }
        } else {
            Window {
                start_frame: prev.combo_end_frame + 1,
                start_frame_index: prev.combo_end_frame_index + 1,
                end_frame: combo.start_frame - 1,
                end_frame_index: combo.start_frame_index.saturating_sub(1),
            }
        };
        let actionable = if same_frame_rehit {
            vec![combo.start_frame_index]
        } else {
            actionable_frames(game, victim, window)
        };
        gaps.extend(escape_gap(
            game,
            victim,
            combo.attacker_port,
            window,
            actionable,
        ));
    });
    gaps
}

/// The first frame, within `max_frames` after `from_index` (inclusive), on which the player is in
/// hitstun or captured.
fn hit_or_grab_index(
    game: &Game<'_>,
    port: PortIndex,
    from_index: usize,
    max_frames: u32,
) -> Option<usize> {
    (from_index..game.replay().frames.len())
        .take((max_frames as usize).saturating_add(1))
        .find(|&f| {
            game.state(f, port).is_some_and(|state| {
                is_hitstun_state(state.action_state_id, state.hitstun_counter)
                    || is_capture_state(state.action_state_id)
            })
        })
}

/// The windows right after a roll (from a shield, a tech, a ledge or the floor) in which the roller
/// could act, when they were hit or grabbed within `max_gap_frames`. The hit need not belong to a
/// combo.
///
/// A window that overlaps one of `existing_gaps` for the same victim is left out, so that a tech
/// chase is not reported twice. `None` means [`compute_combo_escape_gaps`] with the same
/// `max_gap_frames`.
#[must_use]
pub fn compute_roll_escape_gaps(
    game: &Game<'_>,
    max_gap_frames: u32,
    existing_gaps: Option<&[ComboEscapeGap]>,
) -> Vec<ComboEscapeGap> {
    let replay = game.replay();
    let &[port_a, port_b] = get_seated_ports(replay).as_slice() else {
        return Vec::new();
    };
    let computed;
    let existing = match existing_gaps {
        Some(gaps) => gaps,
        None => {
            computed = compute_combo_escape_gaps(game, max_gap_frames);
            &computed
        }
    };
    let mut gaps = Vec::new();

    for (victim_port, attacker_port) in [(port_a, port_b), (port_b, port_a)] {
        let mut was_rolling = false;
        for i in 0..replay.frames.len() {
            let Some(state) = game.state(i, victim_port) else {
                continue;
            };
            let is_rolling = is_roll_state(state.action_state_id);
            // The roll ended on the previous frame: the gap starts here.
            let roll_ended = was_rolling && !is_rolling;
            was_rolling = is_rolling;
            if !roll_ended {
                continue;
            }
            let Some(trigger) = hit_or_grab_index(game, victim_port, i, max_gap_frames) else {
                continue;
            };
            // Hit on the very first frame.
            if trigger == i {
                continue;
            }
            let window = Window {
                start_frame: replay.frames[i].frame,
                start_frame_index: i,
                end_frame: replay.frames[trigger - 1].frame,
                end_frame_index: trigger - 1,
            };
            let overlaps = existing.iter().any(|g| {
                g.victim_port == victim_port
                    && window.start_frame_index <= g.gap_end_frame_index
                    && window.end_frame_index >= g.gap_start_frame_index
            });
            if !overlaps {
                let actionable = actionable_frames(game, victim_port, window);
                gaps.extend(escape_gap(
                    game,
                    victim_port,
                    attacker_port,
                    window,
                    actionable,
                ));
            }
        }
    }

    gaps.sort_by_key(|g| g.gap_start_frame_index);
    gaps
}

/// How many distinct attacks the attacker landed on the victim from `start_frame_index` to
/// `end_frame_index` (inclusive). A hit is a frame where the victim's damage or combo count went up.
/// Hits made while the attacker stays in one action state (restarting if its frame counter resets)
/// are one attack, so a multi-hit down air is 1, while down air, up air, down air is 3. A hit on the
/// frame a projectile disappeared counts as its own attack, and does not use up the state run.
///
/// Projectiles that do damage without disappearing (PK Fire, PK Thunder) only count through the
/// attacker's state. Who owns a vanishing item is not recorded, so the victim's own projectile
/// expiring on a hit frame can add an attack.
#[must_use]
pub fn count_attacks(
    game: &Game<'_>,
    attacker_port: PortIndex,
    victim_port: PortIndex,
    start_frame_index: usize,
    end_frame_index: usize,
) -> u32 {
    let replay: &Replay = game.replay();
    let first = start_frame_index;
    let mut attacks = 0;
    let mut run = 0u32;
    let mut counted_run = None;
    let start = first
        .checked_sub(1)
        .and_then(|i| game.state(i, attacker_port))
        .or_else(|| game.state(first, attacker_port));
    let mut previous_state = start.map(|s| s.action_state_id);
    let mut previous_action_frame = start.map_or(0, |s| s.action_frame_counter);

    let frames = replay.frames.iter().enumerate().skip(first);
    for (i, frame) in frames.take_while(|&(i, _)| i <= end_frame_index) {
        let (Some(attacker), Some(victim)) =
            (game.state(i, attacker_port), game.state(i, victim_port))
        else {
            continue;
        };
        if previous_state != Some(attacker.action_state_id)
            || attacker.action_frame_counter < previous_action_frame
        {
            run += 1;
        }
        previous_state = Some(attacker.action_state_id);
        previous_action_frame = attacker.action_frame_counter;

        let previous_index = i.checked_sub(1);
        let hit = match previous_index.and_then(|p| game.state(p, victim_port)) {
            Some(before) => {
                victim.damage_percent > before.damage_percent
                    || victim.combo_hit_count > before.combo_hit_count
            }
            // Nothing to compare with.
            None => victim.combo_hit_count > 0,
        };
        if !hit {
            continue;
        }

        let previous_items = previous_index.map_or(&[][..], |p| &replay.frames[p].items);
        if item_vanished(previous_items, &frame.items) {
            attacks += 1;
        } else if counted_run != Some(run) {
            attacks += 1;
            counted_run = Some(run);
        }
    }
    attacks
}

/// Whether a free item or weapon of `prev` is gone from `curr`. A held item is carried rather than
/// flying, so one disappearing is not a projectile used up by a hit.
pub(crate) fn item_vanished(prev: &[ItemUpdate], curr: &[ItemUpdate]) -> bool {
    let alive: BTreeSet<u32> = curr.iter().map(|item| item.object_address).collect();
    prev.iter()
        .any(|item| !is_item_held(item) && !alive.contains(&item.object_address))
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_support::check_calls;

    #[test]
    fn matches_the_recorded_calls() {
        let public = [
            "computeKillCombos",
            "computeCombos",
            "joinCombosAcrossGaps",
            "computeComboEscapeGaps",
            "computeRollEscapeGaps",
            "countAttacks",
        ];
        check_calls("combos", &public, |call| {
            let items = |arg: usize| -> Vec<ItemUpdate> {
                let mock = json!({ "items": call.args.get(arg) });
                crate::test_support::mock_frame(&mock).items
            };
            Some(match call.name.as_str() {
                "isActionableInComboGap" => json!(is_actionable_in_combo_gap(
                    call.int(0) as u16,
                    call.opt_int(1).unwrap_or(0) as u16,
                )),
                "itemVanished" => json!(item_vanished(&items(0), &items(1))),
                _ => return None,
            })
        });
    }
}
