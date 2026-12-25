//! Samus's Screw Attack.

use super::common::*;
use super::frames::{advance, search_delays, Air, Helpless};

const GRAVITY: f64 = 1.9;
const TVEL_BASE: f64 = 42.0;
const AIR_ACCEL: f64 = 0.03;
const AIR_SPEED_MAX_X: f64 = 28.0;
const AIR_FRICTION: f64 = 0.3;
const CLIFFCATCH_X: f64 = 440.0;
const CLIFFCATCH_Y: f64 = 550.0;
const SCREWATTACK_VEL_Y_BASE: f64 = 62.0;
/// Passed to `ftPhysicsClampAirVelXStickRange` as the acceleration per unit of stick, not as a
/// multiplier on `AIR_ACCEL`.
const SCREWATTACK_DRIFT_MUL: f64 = 0.5;
const SCREWATTACK_DRIFT_CLAMP: f64 = 20.0;
const FALLSPECIAL_DRIFT: f64 = 0.66;
/// The 48-frame animation (`1098_FTSamusAnimScrewAttackAir.c`) changes status before its last
/// physics step.
const MOVE_DURATION_FRAMES: u32 = 47;
/// The launch overwrites `vy`, so waiting can keep height that pressing at once would discard.
const MAX_DELAY_FRAMES: u32 = 90;
// Jump formula constants (`217_SamusMain.c`).
const JUMP_HEIGHT_MUL: f64 = 0.5;
const JUMP_HEIGHT_BASE: f64 = 36.0;
const JUMPAERIAL_HEIGHT: f64 = 0.94;
const JUMPAERIAL_VEL_X: f64 = 0.35;

fn check(prev_x: f64, prev_y: f64, x: f64, y: f64) -> Option<Outcome> {
    outcome_this_frame(prev_x, prev_y, x, y, CLIFFCATCH_X, CLIFFCATCH_Y)
}

fn simulate_screw_attack(mut m: Motion, target_lr: f64) -> Option<Outcome> {
    let stick_x = target_lr * STICK_TOWARD;
    m.vy = SCREWATTACK_VEL_Y_BASE;
    m.vx = clamp_magnitude(m.vx, SCREWATTACK_DRIFT_CLAMP);
    for _ in 0..MOVE_DURATION_FRAMES {
        m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
        m.vx = clamp_air_vel_x(
            m.vx,
            stick_x,
            SCREWATTACK_DRIFT_MUL,
            SCREWATTACK_DRIFT_CLAMP,
        );
        if let (Some(outcome), _) = advance(&mut m, &HULL_HEAVY, check) {
            return Some(outcome);
        }
    }
    let helpless = Helpless {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        cap: AIR_SPEED_MAX_X * FALLSPECIAL_DRIFT,
        friction: AIR_FRICTION,
        cliffcatch_y: CLIFFCATCH_Y,
        hull: &HULL_HEAVY,
    };
    helpless.reaches(m, stick_x, check)
}

pub(super) fn recovery_outcomes(start: Motion, jumps: u8) -> RecoveryOutcomes {
    let air = Air {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        speed_max: AIR_SPEED_MAX_X,
        jump_vel_x: JUMPAERIAL_VEL_X,
        jump_vy: (80.0 * JUMP_HEIGHT_MUL + JUMP_HEIGHT_BASE) * JUMPAERIAL_HEIGHT,
        hull: &HULL_HEAVY,
    };
    let mut outcomes = RecoveryOutcomes::default();
    search_delays(
        &mut outcomes,
        start,
        jumps,
        &air,
        0..=MAX_DELAY_FRAMES,
        |_, prev_x, prev_y, x, y| check(prev_x, prev_y, x, y),
        |outcomes, m, target_lr| outcomes.record(simulate_screw_attack(m, target_lr)),
    );
    outcomes
}
