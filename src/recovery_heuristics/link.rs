//! Link's Spin Attack.

use super::common::*;
use super::frames::{advance, search_waits, Air, Helpless};

struct Attr {
    gravity: f64,
    spinattack_air_vel_y: f64,
    fallspecial_drift: f64,
}

const US: Attr = Attr {
    gravity: 3.4,
    spinattack_air_vel_y: 69.0,
    fallspecial_drift: 0.6,
};
const JP: Attr = Attr {
    gravity: 3.2,
    spinattack_air_vel_y: 71.0,
    fallspecial_drift: 0.75,
};

const TVEL_BASE: f64 = 64.0;
const AIR_ACCEL: f64 = 0.04;
const AIR_SPEED_MAX_X: f64 = 31.0;
const CLIFFCATCH_X: f64 = 280.0;
const CLIFFCATCH_Y: f64 = 400.0;
const SPINATTACK_GRAVITY_MUL: f64 = 0.23;
const SPINATTACK_AIR_DRIFT_MUL: f64 = 0.5;
/// Gravity is full from the motion script's `SetFlag1`, at animation frame 12
/// (`224_LinkMainMotion.c`).
const SPINATTACK_GRAVITY_SWITCH_FRAME: u32 = 12;
/// `SpecialAirHi` frames before `FallSpecial`: the 100-frame animation
/// (`1250_FTLinkAnimUpSpecialAir.c`) changes status before its last physics step.
const SPINATTACK_DURATION_FRAMES: u32 = 99;
/// More than the most the up special can climb.
const MAX_CLIMB: f64 = 1600.0;
// Jump formula constants (`225_LinkMain.c`).
const JUMP_HEIGHT_MUL: f64 = 0.7;
const JUMP_HEIGHT_BASE: f64 = 36.0;
const JUMPAERIAL_HEIGHT: f64 = 0.9;
const JUMPAERIAL_VEL_X: f64 = 0.35;

/// Like [`outcome_this_frame`], but Spin Attack has no aim: only the ledge drifted toward can be
/// caught.
fn link_outcome_this_frame(
    target_lr: f64,
    prev_x: f64,
    prev_y: f64,
    x: f64,
    y: f64,
) -> Option<Outcome> {
    if check_lands_on_main_floor(prev_x, prev_y, x, y) {
        return Some(Outcome::Both);
    }
    let cross_x = descending_crossing_x(
        prev_x + target_lr * CLIFFCATCH_X,
        prev_y + CLIFFCATCH_Y,
        x + target_lr * CLIFFCATCH_X,
        y + CLIFFCATCH_Y,
    )?;
    let from_corner = if target_lr == 1.0 {
        cross_x - LEDGE_L_X
    } else {
        LEDGE_R_X - cross_x
    };
    ((LEDGE_L_X..=LEDGE_R_X).contains(&cross_x) && from_corner < CORNER_WINDOW)
        .then_some(Outcome::Ledge)
}

fn simulate_up_b(mut m: Motion, target_lr: f64, attr: &Attr) -> Option<Outcome> {
    let stick_x = target_lr * STICK_TOWARD;
    let check = |prev_x, prev_y, x, y| link_outcome_this_frame(target_lr, prev_x, prev_y, x, y);
    m.vy = attr.spinattack_air_vel_y;
    for frame in 0..SPINATTACK_DURATION_FRAMES {
        let gravity = if frame >= SPINATTACK_GRAVITY_SWITCH_FRAME {
            attr.gravity
        } else {
            attr.gravity * SPINATTACK_GRAVITY_MUL
        };
        m.vy = apply_gravity(m.vy, gravity, TVEL_BASE);
        m.vx = clamp_air_vel_x(
            m.vx,
            stick_x,
            AIR_ACCEL * SPINATTACK_AIR_DRIFT_MUL,
            AIR_SPEED_MAX_X,
        );
        if let (Some(outcome), _) = advance(&mut m, &HULL_MEDIUM, check) {
            return Some(outcome);
        }
    }
    let helpless = Helpless {
        gravity: attr.gravity,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        cap: AIR_SPEED_MAX_X * attr.fallspecial_drift,
        // Link has no air friction.
        friction: 0.0,
        cliffcatch_y: CLIFFCATCH_Y,
        hull: &HULL_MEDIUM,
    };
    helpless.reaches(m, stick_x, check)
}

pub(super) fn recovery_outcomes(start: Motion, jumps: u8, jp: bool) -> RecoveryOutcomes {
    let attr = if jp { &JP } else { &US };
    let air = Air {
        gravity: attr.gravity,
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
        link_outcome_this_frame,
        |outcomes, m, target_lr, _| outcomes.record(simulate_up_b(m, target_lr, attr)),
    );
    outcomes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spin_attack_ends_after_99_frames_into_a_slow_drift() {
        let reached = |x, y, attr| {
            let start = Motion {
                x,
                y,
                vx: 0.0,
                vy: 0.0,
            };
            simulate_up_b(start, 1.0, attr)
        };
        assert_eq!(reached(-5750.0, 3000.0, &US), None);
        assert_eq!(reached(-6500.0, 6886.0, &US), Some(Outcome::Ledge));
        assert_eq!(reached(-5875.0, 3000.0, &JP), None);
        assert_eq!(reached(-7000.0, 6886.0, &JP), Some(Outcome::Ledge));
    }
}
