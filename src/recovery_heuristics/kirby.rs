//! Kirby's Final Cutter.
//!
//! It halves horizontal drift and ends in a fast fall, so the search covers plain falling and every
//! delay before using it.

use super::common::*;
use crate::js::round;

const GRAVITY: f64 = 2.4;
const TVEL_BASE: f64 = 48.0;
const AIR_ACCEL: f64 = 0.04;
const AIR_SPEED_MAX_X: f64 = 28.0;
const AIR_FRICTION: f64 = 0.5;
const CLIFFCATCH_X: f64 = 250.0;
const CLIFFCATCH_Y: f64 = 400.0;
/// The last of his five midair jumps, which is weaker than the first.
const LAST_JUMP_VEL_Y: f64 = 40.0;
const JUMPAERIAL_VEL_X: f64 = 0.45;
const FINAL_CUTTER_AIR_ACCEL_MUL: f64 = 0.5;
const MAX_DELAY_FRAMES: i64 = super::frames::MAX_FALL_FRAMES as i64;
const PRE_JUMP_DELAY_STEP: i64 = 10;

/// The `dy` of each frame of the aerial Final Cutter: the TransN track of
/// `1418_FTKirbyAnimFinalCutter.c`, at the scale of 0.8 the move sets.
const FINAL_CUTTER_DY: [f64; 59] = [
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 30.0, 90.0, 125.9025, 135.6175, 142.1975, 145.6425, 145.9525, 143.1275,
    137.1675, 128.0725, 115.8425, 100.4775, 80.7026, 60.5, 43.1356, 28.6093, 16.9213, 8.0714,
    2.0598, -0.6437, -3.7062, -9.4313, -17.8187, -28.8688, -42.5812, -58.9562, -77.9938, -94.0346,
    -104.5956, -114.0947, -122.5316, -129.9065, -136.2194, -141.4702, -145.6589, -148.7856,
    -150.8502,
];

/// The fall after the move keeps this speed, with no gravity.
const FINAL_CUTTER_FALL_VY: f64 = FINAL_CUTTER_DY[FINAL_CUTTER_DY.len() - 1];

/// Which way to drift: toward `lr`, or else to stop at `aim_x`.
#[derive(Clone, Copy)]
struct Steering {
    lr: f64,
    aim_x: Option<f64>,
}

impl Steering {
    fn stick_x(self, x: f64, vx: f64) -> f64 {
        let Some(aim_x) = self.aim_x else {
            return self.lr * STICK_TOWARD;
        };
        // Where friction would stop him: x + vx * |vx| / (2 * 0.5).
        let diff = aim_x - (x + vx * vx.abs());
        if diff.abs() <= 16.0 {
            0.0
        } else if diff > 0.0 {
            STICK_TOWARD
        } else {
            -STICK_TOWARD
        }
    }

    fn drift(self, m: &mut Motion, accel: f64) {
        m.vx = clamp_air_vel_x_stick_range(
            m.vx,
            self.stick_x(m.x, m.vx),
            accel,
            AIR_SPEED_MAX_X,
            AIR_FRICTION,
        );
    }

    /// One frame of plain falling.
    fn fall(self, m: &mut Motion) -> Option<Outcome> {
        m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
        self.drift(m, AIR_ACCEL);
        let dy = m.vy;
        step(m, dy)
    }
}

fn step(m: &mut Motion, dy: f64) -> Option<Outcome> {
    step_frame(m, dy, &HULL_PUFFBALL, |px, py, x, y| {
        outcome_this_frame(px, py, x, y, CLIFFCATCH_X, CLIFFCATCH_Y)
    })
}

fn simulate_final_cutter_and_beyond(mut m: Motion, steering: Steering) -> Option<Outcome> {
    let accel = AIR_ACCEL * FINAL_CUTTER_AIR_ACCEL_MUL;
    let fall = std::iter::repeat_n(FINAL_CUTTER_FALL_VY, 1000);
    for dy in FINAL_CUTTER_DY.into_iter().chain(fall) {
        steering.drift(&mut m, accel);
        let outcome = step(&mut m, dy);
        if outcome.is_some() {
            return outcome;
        }
        if m.y < DEATH_Y {
            return None;
        }
    }
    None
}

fn simulate_freefall(mut m: Motion, steering: Steering) -> Option<Outcome> {
    for _ in 0..1000 {
        let outcome = steering.fall(&mut m);
        if outcome.is_some() {
            return outcome;
        }
        if m.y < DEATH_Y {
            break;
        }
    }
    None
}

struct Search {
    outcomes: RecoveryOutcomes,
    /// Whether reaching either the ledge or the stage ends the search, rather than both.
    either: bool,
}

impl Search {
    fn done(&self) -> bool {
        let RecoveryOutcomes {
            can_reach_ledge: ledge,
            can_reach_stage: stage,
        } = self.outcomes;
        if self.either {
            ledge || stage
        } else {
            ledge && stage
        }
    }

    fn delay_then_final_cutter(&mut self, mut m: Motion, steering: Steering) {
        // Without the up-B he keeps full drift and a much slower fall.
        self.outcomes.record(simulate_freefall(m, steering));
        for _ in 0..=MAX_DELAY_FRAMES {
            if self.done() {
                return;
            }
            self.outcomes
                .record(simulate_final_cutter_and_beyond(m, steering));
            if self.done() {
                return;
            }
            let outcome = steering.fall(&mut m);
            if outcome.is_some() {
                self.outcomes.record(outcome);
                return;
            }
            if m.y < DEATH_Y {
                return;
            }
        }
    }

    fn direction(&mut self, start: Motion, jumps: u8, steering: Steering) {
        if jumps != 1 {
            self.delay_then_final_cutter(start, steering);
            return;
        }

        // He can fall or ride his rise first and jump later. The apex frame is always tried.
        let apex_frame = if start.vy > 0.0 {
            round(start.vy / GRAVITY) as i64
        } else {
            -1
        };
        let mut m = start;
        for pre in 0..=MAX_DELAY_FRAMES {
            if self.done() {
                break;
            }
            if pre % PRE_JUMP_DELAY_STEP == 0 || pre == apex_frame {
                let jump_stick_x = match steering.aim_x {
                    None => steering.lr * STICK_TOWARD,
                    Some(aim_x) => round((aim_x - m.x) / 10.0).clamp(-STICK_TOWARD, STICK_TOWARD),
                };
                let jumped = Motion {
                    x: m.x,
                    y: m.y,
                    vx: jump_stick_x * JUMPAERIAL_VEL_X,
                    vy: LAST_JUMP_VEL_Y,
                };
                self.delay_then_final_cutter(jumped, steering);
                if self.done() {
                    break;
                }
            }
            let outcome = steering.fall(&mut m);
            if outcome.is_some() {
                self.outcomes.record(outcome);
                break;
            }
            if m.y < DEATH_Y {
                break;
            }
        }
    }
}

pub(super) fn recovery_outcomes(start: Motion, jumps: u8) -> RecoveryOutcomes {
    let mut search = Search {
        outcomes: RecoveryOutcomes::default(),
        either: false,
    };
    for lr in [1.0, -1.0] {
        if search.done() {
            break;
        }
        search.direction(start, jumps, Steering { lr, aim_x: None });
    }

    // Holding full stick through the whole move can carry him past the ledge window from deep
    // below, so also try steering to a point just outside the wall.
    search.either = true;
    for lr in [1.0, -1.0] {
        if search.done() {
            break;
        }
        let aim_x = if lr == -1.0 {
            LEDGE_R_X + CLIFFCATCH_X * 0.5
        } else {
            LEDGE_L_X - CLIFFCATCH_X * 0.5
        };
        let steering = Steering {
            lr,
            aim_x: Some(aim_x),
        };
        search.direction(start, jumps, steering);
    }
    search.outcomes
}
