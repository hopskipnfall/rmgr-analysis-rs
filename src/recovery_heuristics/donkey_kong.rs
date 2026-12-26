//! Donkey Kong's Spinning Kong.

use super::common::*;
use super::frames::{fall, Air, Fall, Helpless, PRE_JUMP_STEP};

const GRAVITY: f64 = 3.0;
const TVEL_BASE: f64 = 56.0;
/// Air control before the press.
const AIR_ACCEL: f64 = 0.025;
const AIR_SPEED_MAX_X: f64 = 30.0;
const AIR_FRICTION: f64 = 0.3;
const CLIFFCATCH_X: f64 = 500.0;
const CLIFFCATCH_Y: f64 = 600.0;
const SPINNINGKONG_AIR_VEL_Y: f64 = 20.3;
/// The only value that differs in the JP region.
const SPINNINGKONG_AIR_VEL_Y_JP: f64 = 18.0;
const SPINNINGKONG_AIR_ACCEL: f64 = 0.05;
const SPINNINGKONG_AIR_VEL_MAX: f64 = 38.0;
const SPINNINGKONG_START_GRAVITY_MUL: f64 = 0.07;
const SPINNINGKONG_END_GRAVITY_MUL: f64 = 1.0;
const SPINNINGKONG_FALLSPECIAL_DRIFT: f64 = 1.0;
const GRAVITY_SWITCH_FRAME: u32 = 57;
/// The 100-frame animation (`941_FTDonkeyAnimSpinningKongAir.c`) changes status before its last
/// physics step. The hitbox script ends at 73, but the move's physics carry on.
const MOVE_DURATION_FRAMES: u32 = 99;
/// More than the most Spinning Kong can climb.
const MAX_CLIMB: f64 = 1000.0;
// Jump formula constants (`213_DonkeyMain.c`).
const JUMP_HEIGHT_MUL: f64 = 0.47;
const JUMP_HEIGHT_BASE: f64 = 55.0;
const JUMPAERIAL_HEIGHT: f64 = 0.91;
const JUMPAERIAL_VEL_X: f64 = 0.5;

/// Whether the phase's bounding box meets the underside's.
#[allow(clippy::too_many_arguments)]
fn phase_may_touch_hull(
    start: Motion,
    gravity: f64,
    tvel: f64,
    drift_target: f64,
    drift_step: f64,
    n_max: u32,
    hull: &DreamLandEcbHull,
) -> bool {
    if n_max == 0 {
        return false;
    }
    let n_max = i64::from(n_max);
    let Motion {
        x: x0,
        y: y0,
        vx: vx0,
        vy: vy0,
    } = start;
    let n_hit = Some(gravity_hit_frame(vy0, gravity, tvel));
    let y_end = y_at_frame(y0, vy0, gravity, tvel, n_max, n_hit);
    let k_peak = if vy0 > 0.0 {
        n_max.min((vy0 / gravity).floor() as i64)
    } else {
        0
    };
    let max_y = if k_peak == 0 {
        y0
    } else {
        y_at_frame(y0, vy0, gravity, tvel, k_peak, n_hit)
    };
    if y0.min(y_end) >= 0.0 || max_y <= hull.ceil_y {
        return false;
    }

    let x_at = |k| x_at_frame(x0, vx0, drift_target, drift_step, k);
    let x_end = x_at(n_max);
    let mut min_x = x0.min(x_end);
    let mut max_x = x0.max(x_end);
    if vx0 * drift_target < 0.0 && drift_step > 0.0 {
        let k_floor = n_max.min((vx0.abs() / drift_step).floor() as i64);
        for k in [k_floor, (k_floor + 1).min(n_max)] {
            let x_turn = x_at(k);
            min_x = min_x.min(x_turn);
            max_x = max_x.max(x_turn);
        }
    }
    !(max_x <= -hull.max_half_x || min_x >= hull.max_half_x)
}

/// A phase of constant physics: in closed form while it stays clear of the underside, and frame
/// by frame when it may touch it.
fn evaluate_dk_phase(
    start: Motion,
    gravity: f64,
    target_lr: f64,
    air_accel: f64,
    air_speed_max: f64,
    n_max: u32,
) -> Fall {
    let drift_target = target_lr * air_speed_max;
    let drift_step = air_accel * 80.0;
    if !phase_may_touch_hull(
        start,
        gravity,
        TVEL_BASE,
        drift_target,
        drift_step,
        n_max,
        &HULL_HEAVY,
    ) {
        let phase = Phase {
            gravity,
            tvel: TVEL_BASE,
            drift_target,
            drift_step,
            cliffcatch_x: CLIFFCATCH_X,
            cliffcatch_y: CLIFFCATCH_Y,
            n_max: i64::from(n_max),
            death_y: DEATH_Y,
        };
        let result = evaluate_phase(start, &phase);
        return match (result.outcome, result.end_state) {
            (Some(outcome), _) => Fall::Reached(outcome),
            (None, Some(end)) if !result.died => Fall::Alive(end),
            _ => Fall::Died,
        };
    }
    if start.y < DEATH_Y {
        return Fall::Died;
    }
    fall(
        start,
        n_max,
        gravity,
        TVEL_BASE,
        |vx| clamp_air_vel_x(vx, target_lr * STICK_TOWARD, air_accel, air_speed_max),
        &HULL_HEAVY,
        |prev_x, prev_y, x, y| outcome_this_frame(prev_x, prev_y, x, y, CLIFFCATCH_X, CLIFFCATCH_Y),
    )
}

fn simulate_spinning_kong(
    mut m: Motion,
    target_lr: f64,
    spinning_kong_air_vel_y: f64,
) -> Option<Outcome> {
    m.vy = spinning_kong_air_vel_y;
    m.vx = clamp_magnitude(m.vx, SPINNINGKONG_AIR_VEL_MAX);

    let duration_early = GRAVITY_SWITCH_FRAME.min(MOVE_DURATION_FRAMES);
    let phases = [
        (
            GRAVITY * SPINNINGKONG_START_GRAVITY_MUL,
            SPINNINGKONG_AIR_VEL_MAX,
            duration_early,
        ),
        (
            GRAVITY * SPINNINGKONG_END_GRAVITY_MUL,
            SPINNINGKONG_AIR_VEL_MAX,
            MOVE_DURATION_FRAMES - duration_early,
        ),
    ];
    for (gravity, speed_max, frames) in phases {
        if frames == 0 {
            continue;
        }
        match evaluate_dk_phase(
            m,
            gravity,
            target_lr,
            SPINNINGKONG_AIR_ACCEL,
            speed_max,
            frames,
        ) {
            Fall::Reached(outcome) => return Some(outcome),
            Fall::Died => return None,
            Fall::Alive(end) => m = end,
        }
    }
    // Frame by frame: the stick, its clamp and then friction don't make one velocity ramp.
    let helpless = Helpless {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        cap: AIR_SPEED_MAX_X * SPINNINGKONG_FALLSPECIAL_DRIFT,
        friction: AIR_FRICTION,
        cliffcatch_y: CLIFFCATCH_Y,
        hull: &HULL_HEAVY,
    };
    helpless.reaches(m, target_lr * STICK_TOWARD, |prev_x, prev_y, x, y| {
        outcome_this_frame(prev_x, prev_y, x, y, CLIFFCATCH_X, CLIFFCATCH_Y)
    })
}

pub(super) fn recovery_outcomes(start: Motion, jumps: u8, jp: bool) -> RecoveryOutcomes {
    let spinning_kong_air_vel_y = if jp {
        SPINNINGKONG_AIR_VEL_Y_JP
    } else {
        SPINNINGKONG_AIR_VEL_Y
    };
    let air = Air {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        speed_max: AIR_SPEED_MAX_X,
        jump_vel_x: JUMPAERIAL_VEL_X,
        jump_vy: (80.0 * JUMP_HEIGHT_MUL + JUMP_HEIGHT_BASE) * JUMPAERIAL_HEIGHT,
        hull: &HULL_HEAVY,
        floor_y: -CLIFFCATCH_Y - MAX_CLIMB,
    };
    let check = |_, prev_x, prev_y, x, y| {
        outcome_this_frame(prev_x, prev_y, x, y, CLIFFCATCH_X, CLIFFCATCH_Y)
    };
    let mut outcomes = RecoveryOutcomes::default();
    let done = |o: &RecoveryOutcomes| o.can_reach_ledge && o.can_reach_stage;
    for target_lr in [1.0, -1.0] {
        if done(&outcomes) {
            break;
        }
        let roots = if jumps == 1 {
            let frames = air.jump_frames(&mut outcomes, start, target_lr, PRE_JUMP_STEP, check);
            frames
                .into_iter()
                .map(|m| air.jumped(m, target_lr))
                .collect()
        } else {
            vec![start]
        };
        for root in roots {
            for delay in 0.. {
                if done(&outcomes) {
                    break;
                }
                let waited =
                    evaluate_dk_phase(root, GRAVITY, target_lr, AIR_ACCEL, AIR_SPEED_MAX_X, delay);
                let m = match waited {
                    Fall::Reached(outcome) => {
                        outcomes.record(Some(outcome));
                        break;
                    }
                    Fall::Died => break,
                    Fall::Alive(m) => m,
                };
                outcomes.record(simulate_spinning_kong(
                    m,
                    target_lr,
                    spinning_kong_air_vel_y,
                ));
                if m.vy <= 0.0 && m.y < air.floor_y {
                    break;
                }
            }
        }
    }
    outcomes
}
