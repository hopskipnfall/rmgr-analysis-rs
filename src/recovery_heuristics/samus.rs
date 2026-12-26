//! Samus's Screw Attack.

use std::sync::OnceLock;

use super::common::*;
use super::frames::{advance, search_waits, Air, Helpless};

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
/// More than the most the Bomb's hop and then the up special can climb.
const MAX_CLIMB: f64 = 1600.0;
// The aerial Bomb (`ftsamusspeciallw.c`, `ftsamus.h`): 40 - 10 up, horizontal speed cut to 0.66 of
// her air speed, for the 57-frame animation (`1100_FTSamusAnimBombAir.c`) less the last step.
const BOMB_VEL_Y: f64 = 30.0;
const BOMB_DRIFT: f64 = 0.66;
const BOMB_DURATION_FRAMES: u32 = 56;
/// Frames of falling after a Bomb in which her speed is still picking up.
const BOMB_SETTLE_FRAMES: u32 = 8;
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

enum Bomb {
    /// Touched down on the stage during the move.
    Landed,
    Died,
    /// The motion as the move ends.
    Ended(Motion),
}

/// The aerial Bomb, a move she can use again and again: it takes the double jump with it, cannot
/// catch the ledge, and ends in an ordinary fall.
fn simulate_bomb(mut m: Motion, target_lr: f64) -> Bomb {
    let cap = AIR_SPEED_MAX_X * BOMB_DRIFT;
    m.vx = clamp_magnitude(m.vx, cap);
    m.vy = BOMB_VEL_Y;
    for _ in 0..BOMB_DURATION_FRAMES {
        m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
        m.vx = clamp_air_vel_x_stick_range(
            m.vx,
            target_lr * STICK_TOWARD,
            AIR_ACCEL * BOMB_DRIFT,
            cap,
            AIR_FRICTION,
        );
        let landed = advance(&mut m, &HULL_HEAVY, |prev_x, prev_y, x, y| {
            check_lands_on_main_floor(prev_x, prev_y, x, y).then_some(Outcome::Both)
        });
        if landed.0.is_some() {
            return Bomb::Landed;
        }
        if m.y < DEATH_Y {
            return Bomb::Died;
        }
    }
    Bomb::Ended(m)
}

/// The most Screw Attack then the helpless fall can do in open air, and what one Bomb moves her
/// by, both at full speed.
struct FreePaths {
    /// Screw Attack's offset from where it starts, frame by frame.
    screw_attack: Vec<(f64, f64)>,
    apex: f64,
    bomb_x: f64,
    bomb_y: f64,
}

fn free_paths() -> &'static FreePaths {
    static PATHS: OnceLock<FreePaths> = OnceLock::new();
    PATHS.get_or_init(|| {
        let mut screw_attack = vec![(0.0, 0.0)];
        let mut apex: f64 = 0.0;
        let (mut x, mut y) = (0.0, 0.0);
        let mut vx = SCREWATTACK_DRIFT_CLAMP;
        let mut vy = SCREWATTACK_VEL_Y_BASE;
        let cap = AIR_SPEED_MAX_X * FALLSPECIAL_DRIFT;
        // Far enough below the start for any height the search can use it from.
        for i in 0.. {
            if y <= DEATH_Y * 5.0 {
                break;
            }
            vy = apply_gravity(vy, GRAVITY, TVEL_BASE);
            if i < MOVE_DURATION_FRAMES {
                vx = clamp_air_vel_x(
                    vx,
                    STICK_TOWARD,
                    SCREWATTACK_DRIFT_MUL,
                    SCREWATTACK_DRIFT_CLAMP,
                );
            } else {
                if i == MOVE_DURATION_FRAMES {
                    vx = clamp_magnitude(vx, cap);
                }
                vx = clamp_air_vel_x_stick_range(vx, STICK_TOWARD, AIR_ACCEL, cap, AIR_FRICTION);
            }
            x += vx;
            y += vy;
            screw_attack.push((x, y));
            apex = apex.max(y);
        }
        // From high enough above that nothing is in the way.
        let start = Motion {
            x: -100_000.0,
            y: 100_000.0,
            vx: AIR_SPEED_MAX_X,
            vy: 0.0,
        };
        let Bomb::Ended(end) = simulate_bomb(start, 1.0) else {
            unreachable!("nothing is in the way")
        };
        FreePaths {
            screw_attack,
            apex,
            bomb_x: end.x - start.x,
            bomb_y: end.y - start.y,
        }
    })
}

/// Whether Screw Attack from `(x, y)` could get far enough across before it is too low to catch
/// the ledge. The stage only ever gets in the way, so false is certain.
fn screw_attack_could_reach(x: f64, y: f64) -> bool {
    let paths = free_paths();
    let path = &paths.screw_attack;
    let lowest = -CLIFFCATCH_Y - y;
    if paths.apex < lowest {
        return false;
    }
    // The last frame still high enough: heights only fall after the apex.
    let (mut lo, mut hi) = (0, path.len() - 1);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if path[mid].1 >= lowest || path[mid].1 > path[mid - 1].1 {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let farthest = path[(lo + 1).min(path.len() - 1)].0;
    x.abs() - farthest <= LEDGE_R_X + CLIFFCATCH_X + 1.0
}

/// Screw Attack from `m`, or after any number of Bombs and a short fall. Falling between Bombs or
/// for longer gets about where waiting before them does, except after a Bomb used at once, which
/// stops any speed away from the stage, so `whole` follows each of those falls to its end.
fn activate(outcomes: &mut RecoveryOutcomes, m: Motion, target_lr: f64, whole: bool, air: &Air) {
    // Simulate only as many Bombs as leave her able to reach something.
    let paths = free_paths();
    let mut most = None;
    for n in 0.. {
        let y = m.y + f64::from(n) * paths.bomb_y;
        if y + MAX_CLIMB < -CLIFFCATCH_Y {
            break;
        }
        if screw_attack_could_reach(m.x.abs() - f64::from(n) * paths.bomb_x, y) {
            most = Some(n);
        }
    }
    let Some(most) = most else { return };
    let screw_attack = |outcomes: &mut RecoveryOutcomes, from: Motion| {
        if screw_attack_could_reach(from.x, from.y) {
            outcomes.record(simulate_screw_attack(from, target_lr));
        }
    };
    screw_attack(outcomes, m);
    let mut from = m;
    for _ in 0..most {
        from = match simulate_bomb(from, target_lr) {
            Bomb::Landed => {
                outcomes.record(Some(Outcome::Both));
                return;
            }
            Bomb::Died => return,
            Bomb::Ended(end) => end,
        };
        let reached = air.walk(
            from,
            target_lr,
            air.floor_y,
            |_, prev_x, prev_y, x, y| check(prev_x, prev_y, x, y),
            |fallen, frame| {
                screw_attack(outcomes, fallen);
                !whole && frame >= BOMB_SETTLE_FRAMES
            },
        );
        outcomes.record(reached);
    }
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
        |outcomes, m, target_lr, frame| activate(outcomes, m, target_lr, frame == 0, &air),
    );
    outcomes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screw_attack_ends_in_a_slow_drift() {
        for (x, y, vx) in [(-5460.0, 1557.0, 0.0), (-4800.0, 466.0, -5.0)] {
            let start = Motion { x, y, vx, vy: 0.0 };
            assert_eq!(simulate_screw_attack(start, 1.0), None);
        }
    }
}
