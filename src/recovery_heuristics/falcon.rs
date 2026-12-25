//! Captain Falcon's Falcon Dive.
//!
//! The dive moves by its animation, so there is no angle to search, only when to use it: activating
//! resets the momentum, so drifting closer first can be better. An aerial Falcon Punch, for its
//! release burst, can come before it.

use std::f64::consts::PI;

use super::common::*;
use super::frames::{Air, MAX_FALL_FRAMES, PRE_JUMP_STEP};
use crate::js::{cos, sign, sin};

struct Attr {
    gravity: f64,
    tvel_base: f64,
    air_accel: f64,
    air_speed_max_x: f64,
    air_friction: f64,
    cliffcatch_x: f64,
    cliffcatch_y: f64,
    jump_height_mul: f64,
    jump_height_base: f64,
    jumpaerial_height: f64,
    jumpaerial_vel_x: f64,
    dive_air_accel_mul: f64,
    dive_air_speed_max_mul: f64,
    fall_special_drift: f64,
}

const NA: Attr = Attr {
    gravity: 3.4,
    tvel_base: 66.0,
    air_accel: 0.04,
    air_speed_max_x: 31.0,
    air_friction: 0.2,
    cliffcatch_x: 440.0,
    cliffcatch_y: 550.0,
    jump_height_mul: 1.0,
    jump_height_base: 24.0,
    jumpaerial_height: 0.9,
    jumpaerial_vel_x: 0.35,
    dive_air_accel_mul: 1.1,
    dive_air_speed_max_mul: 0.8,
    fall_special_drift: 0.72,
};

const JP: Attr = Attr {
    tvel_base: 60.0,
    jump_height_base: 25.0,
    jumpaerial_height: 0.95,
    dive_air_accel_mul: 1.2,
    dive_air_speed_max_mul: 0.84,
    ..NA
};

/// Descending frames of the dive that can neither catch the ledge nor land
/// (`ftCaptainSpecialHiProcMap`, `FTCAPTAIN_FALCONDIVE_UNK_TIMER`).
const DIVE_NO_CATCH_FRAMES: u32 = 15;

/// The `dy` of each frame of the aerial Falcon Dive: the TransN track of
/// `1661_FTCaptainAnimFalconDiveEnd2.c`, at his size of 1.05.
const DIVE_DY: [f64; 64] = [
    0.1622, 0.1518, 0.1313, 0.1008, 0.0603, 0.0097, -0.0509, -0.1215, -0.2022, -0.2929, -0.3937,
    -0.5045, -0.6253, 104.5716, 98.7019, 92.991, 87.4389, 82.0456, 76.8111, 71.7353, 66.8183,
    62.0602, 57.4607, 53.0201, 48.7383, 44.6152, 40.651, 36.8455, 33.1988, 29.7109, 26.3817,
    23.2114, 20.1998, 17.3471, 14.6531, 12.1179, 9.7414, 7.5238, 5.4649, 3.5649, 1.8236, 0.2411,
    -1.1827, -2.4476, -3.5537, -4.5011, -7.7133, -13.1059, -18.2128, -23.0343, -27.5701, -31.8204,
    -35.7851, -39.4642, -42.8578, -45.9658, -48.7882, -51.325, -53.5763, -55.5421, -57.2222,
    -58.6168, -59.7258, -60.5493,
];

/// More than the most the dive can climb.
const MAX_CLIMB: f64 = 2000.0;

/// The dive's TransN forward velocity, from this frame on.
const DIVE_FORWARD_START_FRAME: usize = 13;
const DIVE_FORWARD_DZ: f64 = ((2502.0 - -6.0) / 52.0) * 0.25 * 1.05;

/// Where the helpless fall takes over.
const DIVE_FINAL_VY: f64 = DIVE_DY[DIVE_DY.len() - 1];

// Aerial Falcon Punch (`ftcaptainspecialn.c`): a charge, then a burst at the release that decays
// without gravity, then ordinary falling until the animation ends. It cannot be cancelled and does
// not catch the ledge.
const PUNCH_CHARGE_FRAMES: u32 = 40;
const PUNCH_VEL_BASE: f64 = 65.0;
const PUNCH_VEL_MUL: f64 = 0.92;
const PUNCH_DECAY_END_FRAME: u32 = 55;
const PUNCH_TOTAL_FRAMES: u32 = 89;

/// The release angles tried: straight ahead for distance, 30 degrees up for height.
const PUNCH_ANGLES: [f64; 2] = [0.0, PI / 6.0];

/// Frames of falling before the punch.
const PUNCH_DELAYS: [u32; 6] = [0, 4, 8, 12, 16, 20];

fn ledge_step(m: &mut Motion, dy: f64, attr: &Attr) -> Option<Outcome> {
    step_frame(m, dy, &HULL_MEDIUM, |px, py, x, y| {
        outcome_this_frame(px, py, x, y, attr.cliffcatch_x, attr.cliffcatch_y)
    })
}

/// Applies gravity and drift for one frame of ordinary falling.
fn accelerate(m: &mut Motion, lr: f64, attr: &Attr) {
    m.vy = apply_gravity(m.vy, attr.gravity, attr.tvel_base);
    m.vx = clamp_air_vel_x(
        m.vx,
        lr * STICK_TOWARD,
        attr.air_accel,
        attr.air_speed_max_x,
    );
}

fn simulate_dive_and_beyond(x: f64, y: f64, target_lr: f64, attr: &Attr) -> Option<Outcome> {
    let mut m = Motion {
        x,
        y,
        vx: 0.0,
        vy: 0.0,
    };
    let mut special_vel_x: f64 = 0.0;
    let dive_cap = attr.air_speed_max_x * attr.dive_air_speed_max_mul;
    let dive_accel = attr.air_accel * attr.dive_air_accel_mul;

    let mut blocked_frames = DIVE_NO_CATCH_FRAMES;

    for (t, &dy) in DIVE_DY.iter().enumerate() {
        if special_vel_x.abs() > dive_cap {
            special_vel_x += if special_vel_x >= 0.0 { -1.0 } else { 1.0 };
            if special_vel_x.abs() < dive_cap {
                special_vel_x = sign(special_vel_x) * dive_cap;
            }
        } else {
            special_vel_x = clamp_air_vel_x_stick_range(
                special_vel_x,
                target_lr * STICK_TOWARD,
                dive_accel,
                dive_cap,
                attr.air_friction,
            );
        }
        let trans_n_z = if t >= DIVE_FORWARD_START_FRAME {
            target_lr * DIVE_FORWARD_DZ
        } else {
            0.0
        };
        m.vx = special_vel_x + trans_n_z;
        if dy < 0.0 && blocked_frames > 0 {
            blocked_frames -= 1;
            // The floor still holds him up.
            let crossed = step_frame(&mut m, dy, &HULL_MEDIUM, |px, py, x, y| {
                descending_crossing_x(px, py, x, y)
                    .is_some_and(|x| (LEDGE_L_X..=LEDGE_R_X).contains(&x))
                    .then_some(())
            });
            if crossed.is_some() {
                m.y = 0.0;
            }
        } else {
            let outcome = ledge_step(&mut m, dy, attr);
            if outcome.is_some() {
                return outcome;
            }
        }
        if m.y < DEATH_Y {
            return None;
        }
    }

    // FallSpecial clamps the carried speed at once to a lower cap than the dive's.
    let fall_special_cap = attr.air_speed_max_x * attr.fall_special_drift;
    m.vx = clamp_magnitude(
        special_vel_x + target_lr * DIVE_FORWARD_DZ,
        fall_special_cap,
    );
    m.vy = DIVE_FINAL_VY;
    for _ in 0..1000 {
        if m.vy <= 0.0 && m.y < -attr.cliffcatch_y {
            break;
        }
        m.vy = apply_gravity(m.vy, attr.gravity, attr.tvel_base);
        m.vx = clamp_air_vel_x_stick_range(
            m.vx,
            target_lr * STICK_TOWARD,
            attr.air_accel,
            fall_special_cap,
            attr.air_friction,
        );
        let dy = m.vy;
        let outcome = ledge_step(&mut m, dy, attr);
        if outcome.is_some() {
            return outcome;
        }
        if m.y < DEATH_Y {
            return None;
        }
    }
    None
}

/// Falls for `frames`, returning what it reached and the motion then, or `None` if it died.
fn freefall(
    mut m: Motion,
    frames: u32,
    target_lr: f64,
    attr: &Attr,
) -> Option<(Option<Outcome>, Motion)> {
    for _ in 0..frames {
        accelerate(&mut m, target_lr, attr);
        let dy = m.vy;
        let outcome = ledge_step(&mut m, dy, attr);
        if outcome.is_some() {
            return Some((outcome, m));
        }
        if m.y < DEATH_Y {
            return None;
        }
    }
    Some((None, m))
}

/// Falcon Dive after every delay, until something ends the fall.
fn delay_then_dive(
    mut m: Motion,
    target_lr: f64,
    attr: &Attr,
    drift_lr: f64,
    outcomes: &mut RecoveryOutcomes,
) {
    // Its own flags: the delays stop only once this fall has reached both.
    let mut found = RecoveryOutcomes::default();
    for _ in 0..=MAX_FALL_FRAMES {
        found.record(simulate_dive_and_beyond(m.x, m.y, target_lr, attr));
        if found.can_reach_ledge && found.can_reach_stage {
            break;
        }

        accelerate(&mut m, drift_lr, attr);
        let dy = m.vy;
        let fall_outcome = ledge_step(&mut m, dy, attr);
        if fall_outcome.is_some() {
            found.record(fall_outcome);
            break;
        }
        if m.y < DEATH_Y || (m.vy <= 0.0 && m.y < -attr.cliffcatch_y - MAX_CLIMB) {
            break;
        }
    }
    outcomes.can_reach_ledge |= found.can_reach_ledge;
    outcomes.can_reach_stage |= found.can_reach_stage;
}

enum Punch {
    /// Touched down on the stage during the move.
    Landed,
    Died,
    /// The motion as the move ends.
    Ended(Motion),
}

fn simulate_punch(mut m: Motion, target_lr: f64, attr: &Attr, angle: f64) -> Punch {
    let release_vx = cos(angle) * target_lr * PUNCH_VEL_BASE;
    let release_vy = sin(angle) * PUNCH_VEL_BASE;
    for frame in 0..PUNCH_TOTAL_FRAMES {
        if frame < PUNCH_CHARGE_FRAMES {
            m.vy = apply_gravity(m.vy, attr.gravity, attr.tvel_base);
            m.vx = apply_friction(m.vx, attr.air_friction);
        } else if frame < PUNCH_DECAY_END_FRAME {
            if frame == PUNCH_CHARGE_FRAMES {
                m.vx = release_vx;
                m.vy = release_vy;
            }
            m.vx *= PUNCH_VEL_MUL;
            m.vy *= PUNCH_VEL_MUL;
        } else {
            accelerate(&mut m, target_lr, attr);
        }
        let dy = m.vy;
        let landed = step_frame(&mut m, dy, &HULL_MEDIUM, |px, py, x, y| {
            check_lands_on_main_floor(px, py, x, y).then_some(())
        });
        if landed.is_some() {
            return Punch::Landed;
        }
        if m.y < DEATH_Y {
            return Punch::Died;
        }
    }
    Punch::Ended(m)
}

pub(super) fn recovery_outcomes(start: Motion, jumps: u8, jp: bool) -> RecoveryOutcomes {
    let attr = if jp { &JP } else { &NA };
    let mut outcomes = RecoveryOutcomes::default();
    let done = |o: &RecoveryOutcomes| o.can_reach_ledge && o.can_reach_stage;
    let air = Air {
        gravity: attr.gravity,
        tvel: attr.tvel_base,
        accel: attr.air_accel,
        speed_max: attr.air_speed_max_x,
        jump_vel_x: attr.jumpaerial_vel_x,
        jump_vy: (80.0 * attr.jump_height_mul + attr.jump_height_base) * attr.jumpaerial_height,
        hull: &HULL_MEDIUM,
        floor_y: -attr.cliffcatch_y - MAX_CLIMB,
    };
    let check = |_, prev_x, prev_y, x, y| {
        outcome_this_frame(prev_x, prev_y, x, y, attr.cliffcatch_x, attr.cliffcatch_y)
    };
    let jump_states = |outcomes: &mut RecoveryOutcomes, lr: f64| -> Vec<Motion> {
        if jumps == 1 {
            let frames = air.jump_frames(outcomes, start, lr, PRE_JUMP_STEP, check);
            frames.into_iter().map(|m| air.jumped(m, lr)).collect()
        } else {
            vec![start]
        }
    };
    let searches = [1.0, -1.0].map(|target_lr| (target_lr, jump_states(&mut outcomes, target_lr)));
    // Every dive first: a punch costs far more to try.
    for (target_lr, roots) in &searches {
        let target_lr = *target_lr;
        for &after_jump in roots {
            if done(&outcomes) {
                break;
            }
            delay_then_dive(after_jump, target_lr, attr, target_lr, &mut outcomes);
        }

        // Under the stage, also drift outward around the corner before diving back in.
        if start.y <= HULL_MEDIUM.ceil_y && !done(&outcomes) {
            let clear_lr = -target_lr;
            for clear_start in jump_states(&mut outcomes, clear_lr) {
                delay_then_dive(clear_start, target_lr, attr, clear_lr, &mut outcomes);
                if done(&outcomes) {
                    break;
                }
            }
        }
    }

    for (target_lr, roots) in &searches {
        let target_lr = *target_lr;
        for &after_jump in roots {
            if done(&outcomes) {
                break;
            }
            for punch_delay in PUNCH_DELAYS {
                if done(&outcomes) {
                    break;
                }
                let Some((outcome, before_punch)) =
                    freefall(after_jump, punch_delay, target_lr, attr)
                else {
                    continue;
                };
                if outcome.is_some() {
                    outcomes.record(outcome);
                    continue;
                }
                for angle in PUNCH_ANGLES {
                    if done(&outcomes) {
                        break;
                    }
                    match simulate_punch(before_punch, target_lr, attr, angle) {
                        Punch::Died => {}
                        Punch::Landed => outcomes.record(Some(Outcome::Both)),
                        Punch::Ended(end) => {
                            delay_then_dive(end, target_lr, attr, target_lr, &mut outcomes);
                        }
                    }
                }
            }
        }
    }
    outcomes
}
