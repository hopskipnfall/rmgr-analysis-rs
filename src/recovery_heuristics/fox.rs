//! Fox's Fire Fox.

use std::f64::consts::PI;

use super::common::*;
use super::frames::{advance, search_waits, Air, Fall, Helpless};
use crate::js::{atan2, cos, hypot, sin};

const GRAVITY: f64 = 4.0;
const TVEL_BASE: f64 = 60.0;
/// Air control before the press (`209_FoxMain.c`).
const AIR_ACCEL: f64 = 0.03;
const AIR_SPEED_MAX_X: f64 = 36.0;
const CLIFFCATCH_X: f64 = 400.0;
const CLIFFCATCH_Y: f64 = 400.0;
/// Physics frames from activation to the dash: 7 of `SpecialAirHiStart` (the 8-frame animation,
/// `785_FTFoxAnimFireFoxStartAerial.c`), then `FTFOX_FIREFOX_LAUNCH_DELAY` = 35 of `Hold`. The
/// gravity delay runs across both.
const LAUNCH_DELAY: u32 = 42;
const GRAVITY_DELAY: u32 = 15;
const HOLD_GRAVITY: f64 = 0.5;
const FIREFOX_VEL: f64 = 115.0;
const TRAVEL_TIME: u32 = 30;
const DECELERATE_DELAY: u32 = 2;
const DECELERATE_VEL: f64 = 3.03571438789;
const AIR_FRICTION: f64 = 0.3;
const FALLSPECIAL_DRIFT: f64 = 1.0;
// Jump formula constants (`209_FoxMain.c`).
const JUMP_HEIGHT_MUL: f64 = 1.0;
const JUMP_HEIGHT_BASE: f64 = 23.0;
const JUMPAERIAL_HEIGHT: f64 = 1.1;
const JUMPAERIAL_VEL_X: f64 = 0.5;
const ANGLE_STEPS: u32 = 36;
/// More than the most the up special can climb.
const MAX_CLIMB: f64 = 3500.0;

fn check(prev_x: f64, prev_y: f64, x: f64, y: f64) -> Option<Outcome> {
    outcome_this_frame(prev_x, prev_y, x, y, CLIFFCATCH_X, CLIFFCATCH_Y)
}

/// Fire Fox's start, charge and dash can land but not catch the ledge
/// (`ftFoxSpecialAirHiHoldProcMap`, `ftFoxSpecialAirHiProcMap`).
fn lands_only(prev_x: f64, prev_y: f64, x: f64, y: f64) -> Option<Outcome> {
    check_lands_on_main_floor(prev_x, prev_y, x, y).then_some(Outcome::Both)
}

/// The windup before the dash.
fn simulate_hold(mut m: Motion) -> Fall {
    m.vy = 0.0;
    m.vx /= 2.0;
    for frame in 0..LAUNCH_DELAY {
        if frame >= GRAVITY_DELAY {
            m.vy = apply_gravity(m.vy, HOLD_GRAVITY, TVEL_BASE);
        }
        m.vx = apply_friction(m.vx, AIR_FRICTION);
        if let (Some(outcome), _) = advance(&mut m, &HULL_MEDIUM, lands_only) {
            return Fall::Reached(outcome);
        }
        if m.y < DEATH_Y {
            return Fall::Died;
        }
    }
    Fall::Alive(m)
}

fn simulate_dash(x0: f64, y0: f64, angle: f64) -> RecoveryOutcomes {
    let mut reached = RecoveryOutcomes::default();
    // `FTFOX_FIREFOX_BOUND_ANGLE` (`ftfoxspecialhi.c`): a wall or ceiling hit within 20 degrees
    // of tangent turns the dash along the surface, at the same speed.
    let slide_angle_cos = cos((110.0 * PI) / 180.0);
    let mut dash_angle = angle;
    let mut m = Motion {
        x: x0,
        y: y0,
        vx: cos(dash_angle) * FIREFOX_VEL,
        vy: sin(dash_angle) * FIREFOX_VEL,
    };
    for frame in 0..TRAVEL_TIME {
        if frame >= DECELERATE_DELAY {
            m.vx -= DECELERATE_VEL * cos(dash_angle);
            m.vy -= DECELERATE_VEL * sin(dash_angle);
        }
        let (outcome, normal) = advance(&mut m, &HULL_MEDIUM, lands_only);
        if outcome.is_some() {
            reached.record(outcome);
            return reached;
        }
        if let Some((nx, ny)) = normal {
            let speed = hypot(m.vx, m.vy);
            if speed > 1e-6 {
                // `lbCommonSim2D` divides by |vel| + |normal|, not their product.
                let similarity = (nx * m.vx + ny * m.vy) / (speed + 1.0);
                if similarity <= 0.0 && similarity >= slide_angle_cos {
                    let orientation = if nx * m.vy - ny * m.vx < 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    let mag = speed * orientation;
                    m.vx = -ny * mag;
                    m.vy = nx * mag;
                    dash_angle = atan2(m.vy, m.vx);
                }
            }
        }
        if m.y < DEATH_Y {
            return reached;
        }
    }
    // The end animation drifts like the helpless fall, and the dash leaves less speed than either
    // cap, so one steered fall covers both.
    let helpless = Helpless {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        cap: AIR_SPEED_MAX_X * FALLSPECIAL_DRIFT,
        friction: AIR_FRICTION,
        cliffcatch_y: CLIFFCATCH_Y,
        hull: &HULL_MEDIUM,
    };
    // Falling from here at full drift gets no farther than this before the ledge is out of reach,
    // with room for the last of the rise and the speed-up.
    let farthest = 0.6 * (m.y + 512.0).max(0.0) + 830.0;
    let outside = m.x.abs() - LEDGE_R_X;
    if outside - CLIFFCATCH_X > farthest {
        return reached;
    }
    // Well outside the stage, only drifting toward it can help.
    let toward = [if m.x > 0.0 {
        -STICK_TOWARD
    } else {
        STICK_TOWARD
    }];
    let sticks: &[f64] = if outside > 500.0 {
        &toward
    } else {
        &HELPLESS_STICKS
    };
    for &stick_x in sticks {
        if reached.can_reach_ledge && reached.can_reach_stage {
            break;
        }
        reached.record(helpless.reaches(m, stick_x, check));
    }
    reached
}

/// Every dash angle after pressing up-B at `m`.
fn try_activation(outcomes: &mut RecoveryOutcomes, m: Motion) {
    let held = match simulate_hold(m) {
        Fall::Reached(outcome) => return outcomes.record(Some(outcome)),
        Fall::Died => return,
        Fall::Alive(held) => held,
    };
    let mut found = RecoveryOutcomes::default();
    for i in 0..ANGLE_STEPS {
        if found.can_reach_ledge && found.can_reach_stage {
            break;
        }
        let angle = (2.0 * PI * f64::from(i)) / f64::from(ANGLE_STEPS);
        let dash = simulate_dash(held.x, held.y, angle);
        found.can_reach_ledge |= dash.can_reach_ledge;
        found.can_reach_stage |= dash.can_reach_stage;
    }
    outcomes.can_reach_ledge |= found.can_reach_ledge;
    outcomes.can_reach_stage |= found.can_reach_stage;
}

pub(super) fn recovery_outcomes(start: Motion, jumps: u8) -> RecoveryOutcomes {
    // Activating zeroes `vy`, so the search also covers waiting before pressing.
    let air = Air {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        speed_max: AIR_SPEED_MAX_X,
        jump_vel_x: JUMPAERIAL_VEL_X,
        jump_vy: (80.0 * JUMP_HEIGHT_MUL + JUMP_HEIGHT_BASE) * JUMPAERIAL_HEIGHT,
        hull: &HULL_MEDIUM,
        floor_y: -CLIFFCATCH_Y - MAX_CLIMB,
    };
    let mut outcomes = RecoveryOutcomes::default();
    search_waits(
        &mut outcomes,
        start,
        jumps,
        &air,
        1,
        |_, prev_x, prev_y, x, y| check(prev_x, prev_y, x, y),
        |outcomes, m, _, _| try_activation(outcomes, m),
    );
    outcomes
}
