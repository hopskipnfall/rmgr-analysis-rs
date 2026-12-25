//! The frame-by-frame stepping the searches share.

use super::common::*;

/// One frame's move at `m`'s velocity, against the underside: what `check` says it reached, and
/// the normal of the surface it hit. Coming from below the stage, the collision comes first; from
/// above, a landing does.
pub(super) fn advance(
    m: &mut Motion,
    hull: &DreamLandEcbHull,
    check: impl FnOnce(f64, f64, f64, f64) -> Option<Outcome>,
) -> (Option<Outcome>, Option<(f64, f64)>) {
    let (prev_x, prev_y) = (m.x, m.y);
    m.x += m.vx;
    m.y += m.vy;
    let collide = |m: &mut Motion| {
        let coll = resolve_dream_land_underside_collision(prev_x, prev_y, m.x, m.y, hull);
        coll.collided.then(|| {
            m.x = coll.x;
            m.y = coll.y;
            (coll.nx, coll.ny)
        })
    };
    let mut normal = None;
    if prev_y < 0.0 {
        normal = collide(m);
    }
    let outcome = check(prev_x, prev_y, m.x, m.y);
    if outcome.is_none() && prev_y >= 0.0 {
        normal = collide(m);
    }
    (outcome, normal)
}

/// How a stretch of falling ended.
#[derive(Debug, Clone, Copy)]
pub(super) enum Fall {
    Reached(Outcome),
    Died,
    /// Still falling after the last frame.
    Alive(Motion),
}

/// Falls for up to `frames` frames, `drift` giving each frame's `vx` from the last.
pub(super) fn fall(
    mut m: Motion,
    frames: u32,
    gravity: f64,
    tvel: f64,
    drift: impl Fn(f64) -> f64,
    hull: &DreamLandEcbHull,
    check: impl Fn(f64, f64, f64, f64) -> Option<Outcome>,
) -> Fall {
    for _ in 0..frames {
        m.vy = apply_gravity(m.vy, gravity, tvel);
        m.vx = drift(m.vx);
        if let (Some(outcome), _) = advance(&mut m, hull, &check) {
            return Fall::Reached(outcome);
        }
        if m.y < DEATH_Y {
            return Fall::Died;
        }
    }
    Fall::Alive(m)
}

/// A fighter's physics once helpless (`FallSpecial`).
pub(super) struct Helpless {
    pub gravity: f64,
    pub tvel: f64,
    pub accel: f64,
    /// `air_speed_max_x * drift`.
    pub cap: f64,
    pub friction: f64,
    pub cliffcatch_y: f64,
    pub hull: &'static DreamLandEcbHull,
}

impl Helpless {
    /// What falling from `m` with the stick held at `stick_x` reaches. The speed is cut to the
    /// cap on entry; each frame the stick then accelerates up to it, and friction applies.
    pub(super) fn reaches(
        &self,
        mut m: Motion,
        stick_x: f64,
        check: impl Fn(f64, f64, f64, f64) -> Option<Outcome>,
    ) -> Option<Outcome> {
        m.vx = clamp_magnitude(m.vx, self.cap);
        for _ in 0..MAX_HELPLESS_FRAMES {
            // Falling below the lowest height any outcome check can fire from.
            if m.vy <= 0.0 && m.y < -self.cliffcatch_y {
                break;
            }
            m.vy = apply_gravity(m.vy, self.gravity, self.tvel);
            m.vx = clamp_air_vel_x_stick_range(m.vx, stick_x, self.accel, self.cap, self.friction);
            if let (Some(outcome), _) = advance(&mut m, self.hull, &check) {
                return Some(outcome);
            }
            if m.y < DEATH_Y {
                break;
            }
        }
        None
    }
}

/// A fighter's air physics before it presses up-B.
pub(super) struct Air {
    pub gravity: f64,
    pub tvel: f64,
    pub accel: f64,
    pub speed_max: f64,
    pub jump_vel_x: f64,
    pub jump_vy: f64,
    pub hull: &'static DreamLandEcbHull,
}

/// Tries each direction, using the jump if there is one, and waiting each of `delays` frames
/// before `activate` presses up-B. Stops once both the ledge and the stage are reached.
pub(super) fn search_delays(
    outcomes: &mut RecoveryOutcomes,
    start: Motion,
    jumps: u8,
    air: &Air,
    delays: impl Iterator<Item = u32> + Clone,
    check: impl Fn(f64, f64, f64, f64, f64) -> Option<Outcome>,
    mut activate: impl FnMut(&mut RecoveryOutcomes, Motion, f64),
) {
    for target_lr in [1.0, -1.0] {
        if outcomes.can_reach_ledge && outcomes.can_reach_stage {
            break;
        }
        let mut jumped = start;
        if jumps == 1 {
            jumped.vx = target_lr * STICK_TOWARD * air.jump_vel_x;
            jumped.vy = air.jump_vy;
        }
        for delay in delays.clone() {
            if outcomes.can_reach_ledge && outcomes.can_reach_stage {
                break;
            }
            let fallen = fall(
                jumped,
                delay,
                air.gravity,
                air.tvel,
                |vx| clamp_air_vel_x(vx, target_lr * STICK_TOWARD, air.accel, air.speed_max),
                air.hull,
                |prev_x, prev_y, x, y| check(target_lr, prev_x, prev_y, x, y),
            );
            match fallen {
                Fall::Reached(outcome) => outcomes.record(Some(outcome)),
                Fall::Died => {}
                Fall::Alive(m) => activate(outcomes, m, target_lr),
            }
        }
    }
}
