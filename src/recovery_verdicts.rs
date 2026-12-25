//! What the recovery model says at the moments a fighter's fate changes: leaving hitstun, drifting
//! off, and using the double jump.

use rmgr::{
    get_seated_ports, is_dead_or_respawning_state, is_ledge_state, ActionStateId, PortIndex,
    Replay, StateFrame,
};

use crate::edge_guard::{is_hitstun_state, is_outside_zone};
use crate::game::Game;
use crate::recovery_heuristics::{
    classify, is_committed_special_air_hi_state, is_committed_special_air_lw_state, RecoveryInput,
    RecoveryVerdict, ACTION_STATE_JUMP_AERIAL_B, ACTION_STATE_JUMP_AERIAL_F, LEDGE_L_X, LEDGE_R_X,
};
use crate::stage_geometry::{has_dream_land_layout, supports_neutral_analysis, LedgeSide};

/// What prompted a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum RecoveryVerdictEventKind {
    RecoveryVerdict,
    JumpedVerdict,
}

/// The verdict to display on one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct RecoveryVerdictFrame {
    pub port: PortIndex,
    pub verdict: RecoveryVerdict,
    /// The side the fighter was on, for highlighting that ledge.
    pub side: LedgeSide,
}

/// One verdict and how long it stays relevant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct VerdictSpan {
    pub port: PortIndex,
    pub kind: RecoveryVerdictEventKind,
    /// The frame the verdict was computed on, which may be after the one that prompted it.
    pub verdict_frame_index: usize,
    pub verdict: RecoveryVerdict,
    pub side: LedgeSide,
    /// The last frame the verdict should be shown on.
    pub hold_end_frame_index: usize,
}

fn state_at(replay: &Replay, index: usize, port: PortIndex) -> Option<&StateFrame> {
    replay.frames.get(index)?.port(port)?.state.as_ref()
}

fn outside(state: &StateFrame) -> bool {
    is_outside_zone(f64::from(state.position_x), f64::from(state.position_y))
}

fn in_hitstun(state: &StateFrame) -> bool {
    is_hitstun_state(state.action_state_id, state.hitstun_counter)
}

fn side(state: &StateFrame) -> LedgeSide {
    if state.position_x < 0.0 {
        LedgeSide::Left
    } else {
        LedgeSide::Right
    }
}

/// The model's verdict on a frame. `None` if it has none.
pub(crate) fn classify_state(replay: &Replay, state: &StateFrame) -> Option<RecoveryVerdict> {
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    classify(&RecoveryInput {
        character_id: state.character_id,
        x: f64::from(state.position_x),
        y: f64::from(state.position_y),
        vx: f64::from(state.velocity_x),
        vy: f64::from(state.velocity_y),
        jumps_remaining: state.jumps_remaining,
        action_state_id: state.action_state_id,
        facing_direction: state.facing_direction,
        platforms: has_dream_land_layout(stage_id),
    })
}

fn is_fresh_double_jump(state: &StateFrame) -> bool {
    matches!(
        state.action_state_id,
        ACTION_STATE_JUMP_AERIAL_F | ACTION_STATE_JUMP_AERIAL_B
    ) && state.action_frame_counter == 0
}

/// Locked into a recovery move that cannot be interrupted.
fn is_committed(state: &StateFrame) -> bool {
    is_committed_special_air_hi_state(state.character_id, state.action_state_id)
        || is_committed_special_air_lw_state(state.character_id, state.action_state_id)
}

/// The model assumes the fighter can act from this frame on.
fn is_non_actionable_for_recovery(state: &StateFrame) -> bool {
    in_hitstun(state)
        || state.action_state_id == ActionStateId::FALL_SPECIAL
        || is_committed(state)
        || is_dead_or_respawning_state(state.action_state_id)
}

/// A safety cap on how far to look for a verdict, well over any jump's duration.
const MAX_VERDICT_LOOKAHEAD_FRAMES: usize = 180;

#[derive(Clone, Copy)]
struct Found {
    frame_index: usize,
    verdict: RecoveryVerdict,
}

fn assessed(replay: &Replay, state: &StateFrame) -> Option<RecoveryVerdict> {
    classify_state(replay, state).filter(|&v| v != RecoveryVerdict::NotImplemented)
}

/// The first frame from `start_index` on which the model has a verdict: it can have none for a
/// while, such as during Yoshi's double jump. Gives up once the fighter is back inside the zone,
/// dies or, with `abort_on_fresh_jump`, jumps again (which starts a search of its own).
fn find_first_verdict_frame(
    replay: &Replay,
    port: PortIndex,
    start_index: usize,
    abort_on_fresh_jump: bool,
) -> Option<Found> {
    let end = replay
        .frames
        .len()
        .min(start_index + MAX_VERDICT_LOOKAHEAD_FRAMES);
    for i in start_index..end {
        let state = state_at(replay, i, port)?;
        if !outside(state) || is_dead_or_respawning_state(state.action_state_id) {
            return None;
        }
        if abort_on_fresh_jump && i != start_index && is_fresh_double_jump(state) {
            return None;
        }
        if is_non_actionable_for_recovery(state) {
            continue;
        }
        if let Some(verdict) = assessed(replay, state) {
            return Some(Found {
                frame_index: i,
                verdict,
            });
        }
    }
    None
}

/// The frame on which a verdict stops mattering: the fighter dies, grabs the ledge or gets back
/// over the stage.
fn find_hold_end_frame_index(
    replay: &Replay,
    port: PortIndex,
    verdict_frame_index: usize,
) -> usize {
    let mut prev = state_at(replay, verdict_frame_index, port);
    for i in verdict_frame_index + 1..replay.frames.len() {
        let Some(state) = state_at(replay, i, port) else {
            return i - 1;
        };
        let x = f64::from(state.position_x);
        if is_dead_or_respawning_state(state.action_state_id)
            || prev.is_some_and(|p| state.stocks_remaining < p.stocks_remaining)
            || is_ledge_state(state.action_state_id)
            || (state.position_y >= 0.0 && (LEDGE_L_X..=LEDGE_R_X).contains(&x))
        {
            return i;
        }
        prev = Some(state);
    }
    replay.frames.len().saturating_sub(1)
}

/// The verdicts for one port, in the order they were prompted.
struct PortSpans<'a> {
    replay: &'a Replay,
    port: PortIndex,
    spans: &'a mut Vec<VerdictSpan>,
    /// The damage at which the fighter was last found dead, in the current trip off stage.
    dead_at_damage: Option<u32>,
}

impl PortSpans<'_> {
    fn push(
        &mut self,
        kind: RecoveryVerdictEventKind,
        frame_index: usize,
        verdict: RecoveryVerdict,
        state: &StateFrame,
    ) {
        self.spans.push(VerdictSpan {
            port: self.port,
            kind,
            verdict_frame_index: frame_index,
            verdict,
            side: side(state),
            hold_end_frame_index: find_hold_end_frame_index(self.replay, self.port, frame_index),
        });
    }

    fn record(&mut self, kind: RecoveryVerdictEventKind, found: Found) {
        let Some(state) = state_at(self.replay, found.frame_index, self.port) else {
            return;
        };
        self.push(kind, found.frame_index, found.verdict, state);
        self.dead_at_damage =
            (found.verdict == RecoveryVerdict::Dead).then_some(state.damage_percent);
    }

    /// A verdict for the frame hitstun ends, or the fighter leaves the zone able to act.
    fn check_free_to_act(&mut self, i: usize, prev: &StateFrame, state: &StateFrame) {
        let was_in_hitstun = in_hitstun(prev);
        // Momentum from an earlier jump or hit can carry a fighter out with neither other trigger.
        let just_crossed_out = !was_in_hitstun && !outside(prev);
        if in_hitstun(state) || !(was_in_hitstun || just_crossed_out) {
            return;
        }
        // Up-B or Tornado buffered on the tick hitstun ended leaves no free frame recorded, and has
        // already spent the jump or changed the velocity. Judge the frame before it instead.
        let pre_input = (was_in_hitstun
            && state.action_frame_counter == 0
            && is_committed(state)
            && outside(prev))
        .then(|| {
            let falling = StateFrame {
                action_state_id: ActionStateId::FALL,
                ..prev.clone()
            };
            assessed(self.replay, &falling)
        })
        .flatten()
        .map(|verdict| Found {
            frame_index: i,
            verdict,
        });
        let found = pre_input.or_else(|| find_first_verdict_frame(self.replay, self.port, i, true));
        if let Some(found) = found {
            self.record(RecoveryVerdictEventKind::RecoveryVerdict, found);
        }
    }

    fn check_double_jump(&mut self, i: usize, state: &StateFrame) {
        // A dead verdict with the jump still in hand already allowed for using it. Only damage
        // since, which could have sent the fighter somewhere else, is reason to look again.
        if self
            .dead_at_damage
            .is_some_and(|damage| state.damage_percent <= damage)
        {
            self.push(
                RecoveryVerdictEventKind::JumpedVerdict,
                i,
                RecoveryVerdict::Dead,
                state,
            );
        } else if let Some(found) = find_first_verdict_frame(self.replay, self.port, i, false) {
            self.record(RecoveryVerdictEventKind::JumpedVerdict, found);
        }
    }
}

/// Every verdict of a match, ordered by the frame it was computed on. The model is costly, so it
/// runs once per trigger and the verdict is held, not recomputed every frame. Empty unless the
/// match is one-on-one on a stage with Dream Land's ground.
pub fn compute_recovery_verdict_spans<'g>(game: &'g Game<'_>) -> &'g [VerdictSpan] {
    game.verdict_spans.get_or_init(|| find_spans(game.replay()))
}

fn find_spans(replay: &Replay) -> Vec<VerdictSpan> {
    let mut spans = Vec::new();
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    if !supports_neutral_analysis(stage_id) {
        return spans;
    }
    let ports = get_seated_ports(replay);
    if ports.len() != 2 {
        return spans;
    }

    for port in ports {
        let mut of_port = PortSpans {
            replay,
            port,
            spans: &mut spans,
            dead_at_damage: None,
        };
        let mut prev: Option<&StateFrame> = None;
        for i in 0..replay.frames.len() {
            let Some(state) = state_at(replay, i, port) else {
                prev = None;
                continue;
            };
            if !outside(state) {
                of_port.dead_at_damage = None;
                prev = Some(state);
                continue;
            }
            let just_died = is_dead_or_respawning_state(state.action_state_id)
                || prev.is_some_and(|p| state.stocks_remaining < p.stocks_remaining);
            if let Some(prev) = prev.filter(|_| !just_died) {
                of_port.check_free_to_act(i, prev, state);
            }
            if is_fresh_double_jump(state) {
                of_port.check_double_jump(i, state);
            }
            prev = Some(state);
        }
    }

    spans.sort_by_key(|span| span.verdict_frame_index);
    spans
}

/// The verdict to show on each frame of the replay, for drawing it over the stage.
#[must_use]
pub fn compute_recovery_verdict_frames(game: &Game<'_>) -> Vec<Option<RecoveryVerdictFrame>> {
    let mut frames = vec![None; game.replay().frames.len()];
    for span in compute_recovery_verdict_spans(game) {
        let shown = frames
            .iter_mut()
            .take(span.hold_end_frame_index.saturating_add(1))
            .skip(span.verdict_frame_index);
        for slot in shown {
            *slot = Some(RecoveryVerdictFrame {
                port: span.port,
                verdict: span.verdict,
                side: span.side,
            });
        }
    }
    frames
}
