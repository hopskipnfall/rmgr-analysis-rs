//! Yoshi and Jigglypuff, who recover without an up-B: jumping and falling.

use super::common::*;
use super::frames::Air;

struct Attr {
    gravity: f64,
    tvel_base: f64,
    air_accel: f64,
    air_speed_max_x: f64,
    cliffcatch_x: f64,
    cliffcatch_y: f64,
    jump_height_mul: f64,
    jump_height_base: f64,
    jumpaerial_height: f64,
    jumpaerial_vel_x: f64,
    hull: &'static DreamLandEcbHull,
    /// Yoshi's double jump moves him by its animation.
    double_jump_dy_curve: Option<&'static [f64]>,
}

/// The `dy` of each frame of Yoshi's double jump: the TransN track of
/// `1827_FTYoshiAnimJumpAerialB.c`, at his size of 1.1. `x` drifts as usual, and `vy` resets.
const YOSHI_DOUBLE_JUMP_DY_CURVE: [f64; 70] = [
    -24.4409, -20.9982, -17.4437, -13.7773, -9.999, -6.1089, -2.107, 8.2143, 20.1032, 30.7515,
    40.1593, 48.3264, 55.253, 60.9389, 65.3843, 68.589, 70.5532, 71.2768, 70.9747, 70.4116,
    69.7546, 69.0036, 68.1588, 67.2201, 66.1874, 65.0609, 63.8404, 62.5261, 61.1179, 59.6157,
    58.0197, 56.3298, 54.5459, 52.6682, 50.6966, 48.631, 46.4716, 44.2183, 41.871, 39.4299,
    36.8949, 34.2659, 31.5431, 28.7264, 25.8158, 22.8112, 19.7128, 16.5205, 13.2342, 9.8541,
    6.3801, 2.8121, -0.9434, -4.7399, -8.4104, -11.9549, -15.3733, -18.6656, -21.8319, -24.8722,
    -27.7865, -30.5747, -33.2368, -35.7729, -38.183, -40.467, -42.625, -44.6569, -46.5628,
    -48.3427,
];

/// The speed the curve ends at, where ordinary falling takes over.
const YOSHI_DOUBLE_JUMP_FINAL_VY: f64 =
    YOSHI_DOUBLE_JUMP_DY_CURVE[YOSHI_DOUBLE_JUMP_DY_CURVE.len() - 1];

fn yoshi_attr(jp: bool) -> Attr {
    Attr {
        gravity: if jp { 2.7 } else { 2.8 },
        tvel_base: if jp { 55.0 } else { 58.0 },
        air_accel: 0.04,
        air_speed_max_x: if jp { 40.0 } else { 44.0 },
        cliffcatch_x: 420.0,
        cliffcatch_y: 400.0,
        jump_height_mul: 0.7,
        jump_height_base: 27.5,
        jumpaerial_height: 1.2,
        jumpaerial_vel_x: if jp { 0.35 } else { 0.4 },
        hull: &HULL_YOSHI,
        // The animation is the same in both regions.
        double_jump_dy_curve: Some(&YOSHI_DOUBLE_JUMP_DY_CURVE),
    }
}

fn jigglypuff_attr() -> Attr {
    Attr {
        gravity: 2.0,
        tvel_base: 38.0,
        air_accel: 0.07,
        air_speed_max_x: 35.0,
        cliffcatch_x: 250.0,
        cliffcatch_y: 400.0,
        jump_height_mul: 0.7,
        jump_height_base: 20.0,
        jumpaerial_height: 0.7,
        jumpaerial_vel_x: 0.35,
        hull: &HULL_PUFFBALL,
        double_jump_dy_curve: None,
    }
}

pub(super) fn yoshi_recovery_outcomes(start: Motion, jumps: u8, jp: bool) -> RecoveryOutcomes {
    recovery_outcomes(start, jumps, &yoshi_attr(jp))
}

pub(super) fn jigglypuff_recovery_outcomes(start: Motion, jumps: u8) -> RecoveryOutcomes {
    recovery_outcomes(start, jumps, &jigglypuff_attr())
}

/// Moves `m` by one frame's `dy` and its `vx`, against the underside and the ledge.
fn step(m: &mut Motion, dy: f64, attr: &Attr) -> Option<Outcome> {
    let (prev_x, prev_y) = (m.x, m.y);
    m.x += m.vx;
    m.y += dy;
    let collide = |m: &mut Motion| {
        let coll = resolve_dream_land_underside_collision(prev_x, prev_y, m.x, m.y, attr.hull);
        if coll.collided {
            m.x = coll.x;
            m.y = coll.y;
        }
    };
    if prev_y < 0.0 {
        collide(m);
    }
    let outcome = outcome_this_frame(
        prev_x,
        prev_y,
        m.x,
        m.y,
        attr.cliffcatch_x,
        attr.cliffcatch_y,
    );
    if outcome.is_none() && prev_y >= 0.0 {
        collide(m);
    }
    outcome
}

fn drift(vx: f64, target_lr: f64, attr: &Attr) -> f64 {
    clamp_air_vel_x(
        vx,
        target_lr * STICK_TOWARD,
        attr.air_accel,
        attr.air_speed_max_x,
    )
}

fn simulate_freefall(mut m: Motion, attr: &Attr, target_lr: f64) -> Option<Outcome> {
    for _ in 0..1000 {
        m.vy = apply_gravity(m.vy, attr.gravity, attr.tvel_base);
        m.vx = drift(m.vx, target_lr, attr);
        let dy = m.vy;
        let outcome = step(&mut m, dy, attr);
        if outcome.is_some() {
            return outcome;
        }
        if m.y < DEATH_Y {
            break;
        }
    }
    None
}

/// Yoshi's double jump, then falling. With `clear_ceiling_first`, holds neutral under the stage
/// until past the underside's corner.
fn simulate_yoshi_double_jump(
    mut m: Motion,
    curve: &[f64],
    target_lr: f64,
    attr: &Attr,
    clear_ceiling_first: bool,
) -> Option<Outcome> {
    for &dy in curve {
        let hold_neutral = clear_ceiling_first
            && m.y <= attr.hull.ceil_y
            && m.x.abs() > DREAM_LAND_HULL_BOTTOM_HALF_X;
        m.vx = if hold_neutral {
            apply_friction(m.vx, 0.4)
        } else {
            drift(m.vx, target_lr, attr)
        };
        let outcome = step(&mut m, dy, attr);
        if outcome.is_some() {
            return outcome;
        }
        if m.y < DEATH_Y {
            return None;
        }
    }
    m.vy = YOSHI_DOUBLE_JUMP_FINAL_VY;
    simulate_freefall(m, attr, target_lr)
}

fn recovery_outcomes(start: Motion, jumps: u8, attr: &Attr) -> RecoveryOutcomes {
    let air = Air {
        gravity: attr.gravity,
        tvel: attr.tvel_base,
        accel: attr.air_accel,
        speed_max: attr.air_speed_max_x,
        jump_vel_x: attr.jumpaerial_vel_x,
        jump_vy: (80.0 * attr.jump_height_mul + attr.jump_height_base) * attr.jumpaerial_height,
        hull: attr.hull,
        floor_y: DEATH_Y,
    };
    let check = |_, prev_x, prev_y, x, y| {
        outcome_this_frame(prev_x, prev_y, x, y, attr.cliffcatch_x, attr.cliffcatch_y)
    };
    let mut outcomes = RecoveryOutcomes::default();
    let done = |o: &RecoveryOutcomes| o.can_reach_ledge && o.can_reach_stage;
    for target_lr in [1.0, -1.0] {
        if done(&outcomes) {
            break;
        }
        // The jump sinks before it climbs, or may not help, so keeping it counts.
        outcomes.record(simulate_freefall(start, attr, target_lr));
        if jumps != 1 {
            continue;
        }
        // A fall costs little to simulate, so every frame is tried.
        for m in air.jump_frames(&mut outcomes, start, target_lr, 1, check) {
            if done(&outcomes) {
                break;
            }
            let Some(curve) = attr.double_jump_dy_curve else {
                outcomes.record(simulate_freefall(air.jumped(m, target_lr), attr, target_lr));
                continue;
            };
            outcomes.record(simulate_yoshi_double_jump(m, curve, target_lr, attr, false));
            // Rise past the flat underside before drifting in.
            if m.y <= attr.hull.ceil_y && m.x.abs() > DREAM_LAND_HULL_BOTTOM_HALF_X {
                outcomes.record(simulate_yoshi_double_jump(m, curve, target_lr, attr, true));
            }
        }
    }
    outcomes
}
