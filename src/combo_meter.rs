//! Smash Remix's improved combo meter, applied to recordings of games without it.
//!
//! Every frame, the original game zeroes a fighter's combo count unless its hitstun flag is set.
//! Wall bounces and grabs clear that flag, so a combo through either one starts over at zero.
//! Smash Remix also keeps the count in the states below, and while hitstun is still counting down
//! after a wall bounce (`Combo.asm`). Its "Improved Combo Meter" and "Tech Chase Combo Meter"
//! settings are both on by default, and both are applied here, so that a combo counts the same
//! whichever game it was played on.

use std::borrow::Cow;

use rmgr::{Replay, StateFrame, PORT_COUNT};

const fn is_held_state(id: u16) -> bool {
    matches!(
        id,
        0x3c // caught in Hyrule Castle's tornado
        | 0x3d // inside a barrel
        | 0x9f..=0xa4 // shield break: thrown up, landing, getting up, dizzy
        | 0xab | 0xac // being grabbed, held in a grab
        | 0xb1 // swallowed by Yoshi
        | 0xb3 | 0xb4 // caught by Falcon Dive
        | 0xb5..=0xbc // carried or thrown
    )
}

/// Lying on the floor, or teching: the states of the tech chase setting.
const fn is_tech_chase_state(id: u16) -> bool {
    matches!(id, 0x43 | 0x44 | 0x49 | 0x4a | 0x51)
}

/// The last frame of each tech. It is the same for every fighter.
const fn tech_last_frame(id: u16) -> Option<u32> {
    match id {
        0x49 | 0x4a => Some(39),
        0x51 => Some(25),
        _ => None,
    }
}

/// Hitstun counting down in a damage state or a wall bounce; elsewhere the counter is leftover.
fn in_hitstun(state: &StateFrame) -> bool {
    (0x25..=0x38).contains(&state.action_state_id) && state.hitstun_counter > 0
}

fn keeps_combo(state: &StateFrame) -> bool {
    in_hitstun(state)
        || is_held_state(state.action_state_id)
        || is_tech_chase_state(state.action_state_id)
}

/// Whether what kept the combo alive in `state` runs out on the next frame.
fn runs_out_next_frame(state: &StateFrame) -> bool {
    if in_hitstun(state) {
        return state.hitstun_counter == 1;
    }
    tech_last_frame(state.action_state_id).is_some_and(|last| state.action_frame_counter >= last)
}

#[derive(Clone, Copy, Default)]
struct ComboTotals {
    hits: i64,
    damage: i64,
}

impl ComboTotals {
    fn recorded(state: &StateFrame) -> Self {
        Self {
            hits: state.combo_hit_count.into(),
            damage: state.combo_damage.into(),
        }
    }
}

/// The hits that landed on this frame, read from the recorded count.
fn landed_hits(prev: Option<&StateFrame>, curr: &StateFrame) -> ComboTotals {
    let now = ComboTotals::recorded(curr);
    let Some(prev) = prev.filter(|_| now.hits != 0) else {
        return now;
    };
    let before = ComboTotals::recorded(prev);
    if now.hits > before.hits {
        return ComboTotals {
            hits: now.hits - before.hits,
            damage: now.damage - before.damage,
        };
    }
    // The count went back to zero and up again within the frame.
    let restarted = now.hits < before.hits
        || now.damage != before.damage
        || (now.hits == 1
            && in_hitstun(prev)
            && runs_out_next_frame(prev)
            && in_hitstun(curr)
            && curr.damage_percent > prev.damage_percent);
    if restarted {
        now
    } else {
        ComboTotals::default()
    }
}

fn combo_survives(prev: Option<&StateFrame>, curr: &StateFrame, landed: ComboTotals) -> bool {
    let Some(prev) = prev else { return false };
    let before = i64::from(prev.combo_hit_count);
    // The game's own count carried on, so the combo did too.
    if before > 0 && i64::from(curr.combo_hit_count) == before + landed.hits {
        return true;
    }
    // A new hit puts the fighter in hitstun again, so what matters is the state it interrupted.
    if landed.hits > 0 {
        return keeps_combo(prev) && !runs_out_next_frame(prev);
    }
    keeps_combo(curr)
        && !(keeps_combo(prev)
            && runs_out_next_frame(prev)
            && curr.action_state_id != prev.action_state_id
            && !in_hitstun(curr))
}

/// Smash Remix recordings already have the improved count.
fn has_improved_combo_meter(replay: &Replay) -> bool {
    replay
        .header
        .good_name
        .to_ascii_lowercase()
        .contains("remix")
}

/// Returns the replay with `combo_hit_count` and `combo_damage` as Smash Remix would have counted
/// them. Smash Remix recordings are returned as they are.
///
/// [`Game::new`](crate::Game::new) does this itself; use it alone to show a combo meter. Give it
/// the replay as recorded, not one it has already converted.
#[must_use]
pub fn improve_combo_meter(replay: &Replay) -> Cow<'_, Replay> {
    if has_improved_combo_meter(replay) {
        return Cow::Borrowed(replay);
    }
    let mut result = Cow::Borrowed(replay);
    for port in 0..PORT_COUNT {
        let mut prev: Option<&StateFrame> = None;
        let mut total = ComboTotals::default();
        for (index, frame) in replay.frames.iter().enumerate() {
            let state = frame.ports[port].as_ref().and_then(|p| p.state.as_ref());
            let Some(state) = state else {
                prev = None;
                total = ComboTotals::default();
                continue;
            };
            let landed = landed_hits(prev, state);
            let kept = if combo_survives(prev, state, landed) {
                total
            } else {
                ComboTotals::default()
            };
            let recorded = ComboTotals::recorded(state);
            // A recorded count that simply carries on is never lowered.
            total = ComboTotals {
                hits: (kept.hits + landed.hits).max(recorded.hits),
                damage: (kept.damage + landed.damage).max(recorded.damage),
            };
            prev = Some(state);
            if total.hits != recorded.hits || total.damage != recorded.damage {
                let port_data = result.to_mut().frames[index].ports[port].as_mut();
                if let Some(state) = port_data.and_then(|p| p.state.as_mut()) {
                    state.combo_hit_count = total.hits as u32;
                    state.combo_damage = total.damage as u32;
                }
            }
        }
    }
    result
}
