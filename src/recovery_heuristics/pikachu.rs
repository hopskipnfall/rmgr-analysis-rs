//! Pikachu's Quick Attack.

use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::sync::LazyLock;

use super::common::*;
use super::frames::{advance, fall, search_waits, Air, Fall, Helpless};
use crate::js::{cos, hypot, sin};

const GRAVITY: f64 = 3.0;
const TVEL_BASE: f64 = 52.0;
/// Air control before the press (`243_PikachuMain.c`).
const AIR_ACCEL: f64 = 0.055;
const AIR_SPEED_MAX_X: f64 = 37.5;
const AIR_FRICTION: f64 = 0.45;
const CLIFFCATCH_X: f64 = 400.0;
const CLIFFCATCH_Y: f64 = 280.0;
const START_TIME: u32 = 20;
const WINDUP_GRAVITY: f64 = 0.8;
const ZIP_TIME: u32 = 5;
const CONTROLLER_RANGE_MAX: f64 = 80.0;
const VEL_BASE: f64 = 3.0;
const VEL_ADD: f64 = 90.0;
const VEL_MUL: f64 = 0.9;
const ANGLE_DIFF_MIN: f64 = (42.0 * PI) / 180.0;
const VEL_BAK_MUL: f64 = 0.2;
const END_WINDOW_FRAME: u32 = 9;
const VEL_Y_DIV: f64 = 9.0;
/// `SpecialAirHiEnd` physics frames: the 46-frame animation
/// (`2089_FTPikachuAnimUpSpecialAirEnd.c`) changes status before its last one.
const END_ANIM_FRAMES: u32 = 45;
/// Drift after the end window (`ftPikachuSpecialAirHiEndProcPhysics`).
const END_DRIFT_MUL: f64 = 0.5;
const FALLSPECIAL_DRIFT: f64 = 0.4;
// Jump formula constants (`243_PikachuMain.c`).
const JUMP_HEIGHT_MUL: f64 = 0.67;
const JUMP_HEIGHT_BASE: f64 = 37.0;
const JUMPAERIAL_HEIGHT: f64 = 1.0;
const JUMPAERIAL_VEL_X: f64 = 0.35;
const ANGLE_STEPS: u32 = 36;
const MAGNITUDE_SAMPLES: [f64; 3] = [60.0, 70.0, 80.0];
/// More than the most the up special can climb.
const MAX_CLIMB: f64 = 3000.0;
/// Coarser than the other fighters' steps: each press searches every pair of zips.
const ACTIVATION_DELAY_STEP: u32 = 5;

/// `FTPIKACHU_QUICKATTACK_HALT_ANGLE`, 135 degrees: a zip hitting a surface more steeply than
/// this ends; shallower, it slides along.
const HALT_ANGLE_COS: f64 = -FRAC_1_SQRT_2;

#[derive(Debug, Clone, Copy)]
enum Angle {
    Radians(f64),
    StraightUp,
}

impl Angle {
    fn radians(self) -> f64 {
        match self {
            Self::Radians(angle) => angle,
            Self::StraightUp => PI / 2.0,
        }
    }
}

/// One stick position to zip with.
#[derive(Debug, Clone, Copy)]
struct Aim {
    angle: Angle,
    magnitude: f64,
}

/// Every angle, at every magnitude, in the order searched.
static FULL_GRID: LazyLock<Vec<Aim>> = LazyLock::new(|| {
    (0..ANGLE_STEPS)
        .map(|i| Angle::Radians((2.0 * PI * f64::from(i)) / f64::from(ANGLE_STEPS)))
        .chain([Angle::StraightUp])
        .flat_map(|angle| MAGNITUDE_SAMPLES.map(|magnitude| Aim { angle, magnitude }))
        .collect()
});

fn zip_velocity(aim: Aim, is_subsequent: bool) -> (f64, f64) {
    let (mut vx, mut vy) = match aim.angle {
        Angle::StraightUp => (0.0, VEL_BASE * CONTROLLER_RANGE_MAX + VEL_ADD),
        Angle::Radians(angle) => {
            let speed = VEL_BASE * aim.magnitude + VEL_ADD;
            (cos(angle) * speed, sin(angle) * speed)
        }
    };
    if is_subsequent {
        vx *= VEL_MUL;
        vy *= VEL_MUL;
    }
    (vx, vy)
}

fn check(prev_x: f64, prev_y: f64, x: f64, y: f64) -> Option<Outcome> {
    outcome_this_frame(prev_x, prev_y, x, y, CLIFFCATCH_X, CLIFFCATCH_Y)
}

fn simulate_windup(x: f64, y: f64) -> Fall {
    let still = Motion {
        x,
        y,
        vx: 0.0,
        vy: 0.0,
    };
    fall(
        still,
        START_TIME,
        WINDUP_GRAVITY,
        TVEL_BASE,
        |vx| vx,
        &HULL_PIKACHU,
        check,
    )
}

/// One zip from `(x, y)`. It ends at the zip's velocity.
fn simulate_zip(x: f64, y: f64, aim: Aim, is_subsequent: bool) -> Fall {
    let (vx, vy) = zip_velocity(aim, is_subsequent);
    let speed = hypot(vx, vy);
    let mut m = Motion { x, y, vx, vy };
    for _ in 0..ZIP_TIME {
        let (outcome, normal) = advance(&mut m, &HULL_PIKACHU, check);
        if let Some(outcome) = outcome {
            return Fall::Reached(outcome);
        }
        // `ftPikachuSpecialAirHiProcMap`: a steep hit halts the zip.
        if normal
            .is_some_and(|(nx, ny)| speed > 0.0 && (vx * nx + vy * ny) / speed < HALT_ANGLE_COS)
        {
            return Fall::Alive(m);
        }
        if m.y < DEATH_Y {
            return Fall::Died;
        }
    }
    Fall::Alive(m)
}

// Early exits that cannot change the answer. Every outcome needs a descending crossing of y = 0 by
// the body or the ledge probe, so a frame only produces one if it starts no lower than
// -CLIFFCATCH_Y and crosses within LEDGE_R_X + CLIFFCATCH_X of the middle. The bounds are loose
// upper bounds on travel, with far more margin than floating-point error.
const PRUNE_MARGIN: f64 = 1.0;
const OUTCOME_ABS_X_MAX: f64 = LEDGE_R_X + CLIFFCATCH_X;
/// The fastest second zip.
const SECOND_ZIP_SPEED_MAX: f64 = (VEL_BASE * CONTROLLER_RANGE_MAX + VEL_ADD) * VEL_MUL;
/// More than a re-aim can ever rise: the zip, the end window, then the fall.
const REAIM_SUBTREE_Y_RISE: f64 = {
    let v = SECOND_ZIP_SPEED_MAX * VEL_BAK_MUL;
    ZIP_TIME as f64 * SECOND_ZIP_SPEED_MAX + (VEL_Y_DIV - 1.0) * v + (v * v) / (2.0 * GRAVITY) + v
};

/// More than `vx` can still carry, decaying only by friction.
fn friction_drift_bound(vx: f64) -> f64 {
    (vx * vx) / (2.0 * AIR_FRICTION)
}

const HELPLESS_SPEED_MAX: f64 = AIR_SPEED_MAX_X * FALLSPECIAL_DRIFT;
const END_SPEED_MAX: f64 = AIR_SPEED_MAX_X * END_DRIFT_MUL;

/// More than the frames from `(y, vy)` during which an outcome check can still fire.
fn frames_above_outcome_floor(y: f64, vy: f64) -> f64 {
    let rising = vy.max(0.0);
    // The end window can lift by up to (VEL_Y_DIV - 1) * vy before gravity takes over.
    let rise = (VEL_Y_DIV - 1.0) * rising + (rising * rising) / (2.0 * GRAVITY) + rising;
    let drop = (y + rise + CLIFFCATCH_Y).max(0.0);
    f64::from(END_WINDOW_FRAME)
        + (rising / GRAVITY).ceil()
        + (TVEL_BASE / GRAVITY).ceil()
        + (drop / TVEL_BASE).ceil()
        + 1.0
}

/// More than the end window, end animation and a steered helpless fall can carry.
fn tail_drift_bound(m: Motion) -> f64 {
    friction_drift_bound(m.vx) + END_SPEED_MAX * frames_above_outcome_floor(m.y, m.vy)
}

fn outcome_still_reachable(x: f64, drift_budget: f64) -> bool {
    x.abs() - drift_budget - PRUNE_MARGIN <= OUTCOME_ABS_X_MAX
}

/// What follows a zip: the end window, with its second zip if unused, the rest of the end
/// animation, then the helpless fall.
fn simulate_end_and_beyond(
    mut m: Motion,
    first_zip_angle: f64,
    used_second_zip: bool,
    re_aim_candidates: &[Aim],
) -> RecoveryOutcomes {
    let mut outcomes = RecoveryOutcomes::default();
    m.vx *= VEL_BAK_MUL;
    m.vy *= VEL_BAK_MUL;

    if used_second_zip && !outcome_still_reachable(m.x, tail_drift_bound(m)) {
        return outcomes;
    }

    for _ in 0..END_WINDOW_FRAME {
        // With no zip left, a fighter this low and not rising stays that way.
        if used_second_zip && m.vy <= 0.0 && m.y < -CLIFFCATCH_Y {
            return outcomes;
        }
        m.vy -= m.vy / VEL_Y_DIV;
        m.vx = apply_friction(m.vx, AIR_FRICTION);
        if let (Some(outcome), _) = advance(&mut m, &HULL_PIKACHU, check) {
            outcomes.record(Some(outcome));
            return outcomes;
        }
        if m.y < DEATH_Y {
            return outcomes;
        }
    }

    // The re-aim, unless no second zip could bring the body back up.
    let re_aim_can_matter = m.y + REAIM_SUBTREE_Y_RISE + PRUNE_MARGIN >= -CLIFFCATCH_Y;
    if !used_second_zip && re_aim_can_matter {
        for &aim in re_aim_candidates {
            if outcomes.can_reach_ledge && outcomes.can_reach_stage {
                break;
            }
            let test_angle = aim.angle.radians();
            // The unsigned angle between the two sticks, as `syVectorAngleDiff3D` gives it.
            let turn = (test_angle - first_zip_angle).abs() % (2.0 * PI);
            if turn.min(2.0 * PI - turn) <= ANGLE_DIFF_MIN {
                continue;
            }
            match simulate_zip(m.x, m.y, aim, true) {
                Fall::Reached(outcome) => outcomes.record(Some(outcome)),
                Fall::Alive(end) => {
                    let sub = simulate_end_and_beyond(end, test_angle, true, re_aim_candidates);
                    outcomes.can_reach_ledge |= sub.can_reach_ledge;
                    outcomes.can_reach_stage |= sub.can_reach_stage;
                }
                Fall::Died => {}
            }
        }
    }
    if outcomes.can_reach_ledge && outcomes.can_reach_stage {
        return outcomes;
    }

    // Also not re-aiming at all.
    if !outcome_still_reachable(m.x, tail_drift_bound(m)) {
        return outcomes;
    }
    // The rest of the end animation can be steered too, and the stick may change again once
    // helpless.
    for end_stick in HELPLESS_STICKS {
        if outcomes.can_reach_ledge && outcomes.can_reach_stage {
            break;
        }
        simulate_end_tail(&mut outcomes, m, end_stick);
    }
    outcomes
}

/// The end animation after the re-aim window with `end_stick` held, then every helpless fall.
fn simulate_end_tail(outcomes: &mut RecoveryOutcomes, mut m: Motion, end_stick: f64) {
    for _ in END_WINDOW_FRAME..END_ANIM_FRAMES {
        if m.vy <= 0.0 && m.y < -CLIFFCATCH_Y {
            return;
        }
        m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
        m.vx = clamp_air_vel_x_stick_range(
            m.vx,
            end_stick,
            AIR_ACCEL * END_DRIFT_MUL,
            END_SPEED_MAX,
            AIR_FRICTION,
        );
        if let (Some(outcome), _) = advance(&mut m, &HULL_PIKACHU, check) {
            outcomes.record(Some(outcome));
            return;
        }
        if m.y < DEATH_Y {
            return;
        }
    }
    m.vx = clamp_magnitude(m.vx, HELPLESS_SPEED_MAX);
    let helpless = Helpless {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        cap: HELPLESS_SPEED_MAX,
        friction: AIR_FRICTION,
        cliffcatch_y: CLIFFCATCH_Y,
        hull: &HULL_PIKACHU,
    };
    for stick_x in HELPLESS_STICKS {
        if outcomes.can_reach_ledge && outcomes.can_reach_stage {
            break;
        }
        outcomes.record(helpless.reaches(m, stick_x, check));
    }
}

/// The usual double Quick Attack, a 45 degree zip and then a level one, tried before the full
/// search: what it reaches is proven reachable.
fn canonical_probe(x0: f64, y0: f64, target_lr: f64) -> RecoveryOutcomes {
    let mut outcomes = RecoveryOutcomes::default();
    let windup = match simulate_windup(x0, y0) {
        Fall::Reached(outcome) => {
            outcomes.record(Some(outcome));
            return outcomes;
        }
        Fall::Died => return outcomes,
        Fall::Alive(windup) => windup,
    };
    let aim = |degrees: f64| {
        let angle = (degrees * PI) / 180.0;
        Aim {
            angle: Angle::Radians(if target_lr == 1.0 { angle } else { PI - angle }),
            magnitude: 80.0,
        }
    };
    let first = aim(45.0);
    match simulate_zip(windup.x, windup.y, first, false) {
        Fall::Reached(outcome) => outcomes.record(Some(outcome)),
        Fall::Died => {}
        Fall::Alive(end) => {
            return simulate_end_and_beyond(end, first.angle.radians(), false, &[aim(0.0)]);
        }
    }
    outcomes
}

/// Every first zip after pressing up-B at `(x0, y0)`: activating zeroes the velocity.
fn try_activation(outcomes: &mut RecoveryOutcomes, x0: f64, y0: f64) {
    let windup = match simulate_windup(x0, y0) {
        Fall::Reached(outcome) => return outcomes.record(Some(outcome)),
        Fall::Died => return,
        Fall::Alive(windup) => windup,
    };
    let mut found = RecoveryOutcomes::default();
    for &aim in FULL_GRID.iter() {
        if found.can_reach_ledge && found.can_reach_stage {
            break;
        }
        match simulate_zip(windup.x, windup.y, aim, false) {
            Fall::Reached(outcome) => found.record(Some(outcome)),
            Fall::Alive(end) => {
                let sub = simulate_end_and_beyond(end, aim.angle.radians(), false, &FULL_GRID);
                found.can_reach_ledge |= sub.can_reach_ledge;
                found.can_reach_stage |= sub.can_reach_stage;
            }
            Fall::Died => {}
        }
    }
    outcomes.can_reach_ledge |= found.can_reach_ledge;
    outcomes.can_reach_stage |= found.can_reach_stage;
}

pub(super) fn recovery_outcomes(start: Motion, jumps: u8) -> RecoveryOutcomes {
    let mut outcomes = RecoveryOutcomes::default();
    for target_lr in [1.0, -1.0] {
        let probe = canonical_probe(start.x, start.y, target_lr);
        // Reaching the stage implies reaching the ledge: nothing is left to find.
        if probe.can_reach_stage {
            return RecoveryOutcomes {
                can_reach_ledge: true,
                can_reach_stage: true,
            };
        }
        outcomes.can_reach_ledge |= probe.can_reach_ledge;
    }

    let air = Air {
        gravity: GRAVITY,
        tvel: TVEL_BASE,
        accel: AIR_ACCEL,
        speed_max: AIR_SPEED_MAX_X,
        jump_vel_x: JUMPAERIAL_VEL_X,
        jump_vy: (80.0 * JUMP_HEIGHT_MUL + JUMP_HEIGHT_BASE) * JUMPAERIAL_HEIGHT,
        hull: &HULL_PIKACHU,
        floor_y: -CLIFFCATCH_Y - MAX_CLIMB,
    };
    search_waits(
        &mut outcomes,
        start,
        jumps,
        &air,
        ACTIVATION_DELAY_STEP,
        |_, prev_x, prev_y, x, y| check(prev_x, prev_y, x, y),
        |outcomes, m, _, _| try_activation(outcomes, m.x, m.y),
    );
    outcomes
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};

    use serde_json::Value;

    use super::*;

    #[test]
    fn quick_attack_from_high_up_reaches_the_ledge_only_from_close_enough() {
        // -10080 would need a second zip at too small a turn.
        for (x, ledge) in [(-12400.0, false), (-10080.0, false), (-9800.0, true)] {
            let mut outcomes = RecoveryOutcomes::default();
            try_activation(&mut outcomes, x, 6886.0);
            assert_eq!(outcomes.can_reach_ledge, ledge, "{x}");
        }
    }

    #[test]
    fn matches_the_recorded_outcomes() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/cases/recoveryHeuristics.jsonl.gz"
        );
        let file = std::fs::File::open(path).expect("case file");
        let mut checked = 0;
        for line in BufReader::new(flate2::read::GzDecoder::new(file)).lines() {
            let line: Value = serde_json::from_str(&line.expect("line")).expect("JSON");
            if line["fn"] != "pikachuRecoveryOutcomes" {
                continue;
            }
            let arg = |i: usize| line["args"][i].as_f64().expect("number");
            let start = Motion {
                x: arg(0),
                y: arg(1),
                vx: arg(2),
                vy: arg(3),
            };
            let outcomes = recovery_outcomes(start, arg(4) as u8);
            assert_eq!(
                (
                    line["result"]["canReachLedge"].as_bool(),
                    line["result"]["canReachStage"].as_bool()
                ),
                (
                    Some(outcomes.can_reach_ledge),
                    Some(outcomes.can_reach_stage)
                ),
                "{line}"
            );
            checked += 1;
        }
        assert_eq!(checked, 23);
    }
}
