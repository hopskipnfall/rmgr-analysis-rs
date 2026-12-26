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

/// Longer than any fall from the top blast zone to the bottom one, so loops bounded by it end on
/// height.
pub(super) const MAX_FALL_FRAMES: u32 = 600;

/// Frames between the tries of the double jump during the fall before it.
pub(super) const PRE_JUMP_STEP: u32 = 6;

/// A fighter's air physics before it presses up-B.
pub(super) struct Air {
    pub gravity: f64,
    pub tvel: f64,
    pub accel: f64,
    pub speed_max: f64,
    pub jump_vel_x: f64,
    pub jump_vy: f64,
    pub hull: &'static DreamLandEcbHull,
    /// Falling below this, nothing the fighter can still do reaches anything.
    pub floor_y: f64,
}

impl Air {
    /// Falls from `m` with the stick toward `lr`, calling `visit` before each frame, until it
    /// reaches something, is too low, or `visit` says stop.
    pub(super) fn walk(
        &self,
        mut m: Motion,
        lr: f64,
        floor_y: f64,
        check: impl Fn(f64, f64, f64, f64, f64) -> Option<Outcome>,
        mut visit: impl FnMut(Motion, u32) -> bool,
    ) -> Option<Outcome> {
        for frame in 0.. {
            if visit(m, frame) || (m.vy <= 0.0 && m.y < floor_y) {
                break;
            }
            m.vy = apply_gravity(m.vy, self.gravity, self.tvel);
            m.vx = clamp_air_vel_x(m.vx, lr * STICK_TOWARD, self.accel, self.speed_max);
            let reached = advance(&mut m, self.hull, |prev_x, prev_y, x, y| {
                check(lr, prev_x, prev_y, x, y)
            });
            if let (Some(outcome), _) = reached {
                return Some(outcome);
            }
            if m.y < DEATH_Y {
                break;
            }
        }
        None
    }

    pub(super) fn jumped(&self, m: Motion, lr: f64) -> Motion {
        Motion {
            vx: lr * STICK_TOWARD * self.jump_vel_x,
            vy: self.jump_vy,
            ..m
        }
    }

    /// The frames of the fall from `start` to try the double jump on. Once the fall is at full
    /// speed and the fighter is no faster than its drift, jumping at once is at least as high and
    /// as far at every later moment, so no later frame is tried. Every frame is tried while
    /// momentum still carries the fighter faster than it can drift, and under the stage, where one
    /// frame decides what the underside stops.
    pub(super) fn jump_frames(
        &self,
        outcomes: &mut RecoveryOutcomes,
        start: Motion,
        lr: f64,
        step: u32,
        check: impl Fn(f64, f64, f64, f64, f64) -> Option<Outcome>,
    ) -> Vec<Motion> {
        let mut frames = Vec::new();
        let mut between = Vec::new();
        let jump_rise = (self.jump_vy * self.jump_vy) / (2.0 * self.gravity);
        let reached = self.walk(start, lr, self.floor_y - jump_rise, check, |m, frame| {
            let under_stage = m.y < 0.0 && m.x.abs() < LEDGE_R_X + 800.0;
            let settled = !under_stage && m.vy <= -self.tvel && m.vx * lr <= self.speed_max;
            if settled || frame % step == 0 {
                frames.push(m);
            } else if under_stage || m.vx * lr > self.speed_max {
                between.push(m);
            }
            settled
        });
        outcomes.record(reached);
        // The evenly spaced frames first: they usually settle the search.
        frames.append(&mut between);
        frames
    }
}

/// Fall, double jump if there is one, fall, then `activate` on every `step`th frame for as long as
/// that fall lasts, both ways. Stops once both the ledge and the stage are reached.
pub(super) fn search_waits(
    outcomes: &mut RecoveryOutcomes,
    start: Motion,
    jumps: u8,
    air: &Air,
    step: u32,
    check: impl Fn(f64, f64, f64, f64, f64) -> Option<Outcome>,
    mut activate: impl FnMut(&mut RecoveryOutcomes, Motion, f64, u32),
) {
    let done = |o: &RecoveryOutcomes| o.can_reach_ledge && o.can_reach_stage;
    // Toward the stage first: it usually settles the search.
    let order = if start.x > 0.0 {
        [-1.0, 1.0]
    } else {
        [1.0, -1.0]
    };
    let searches = order.map(|lr| {
        let roots = if jumps == 1 {
            let frames = air.jump_frames(outcomes, start, lr, PRE_JUMP_STEP, &check);
            frames.into_iter().map(|m| air.jumped(m, lr)).collect()
        } else {
            vec![start]
        };
        (lr, roots)
    });
    // Then a spread of delays before every delay, for the same reason.
    for spread in [true, false] {
        for (lr, roots) in &searches {
            let lr = *lr;
            for &root in roots {
                if done(outcomes) {
                    return;
                }
                let reached = air.walk(root, lr, air.floor_y, &check, |m, frame| {
                    if frame % step == 0 && (frame % (8 * step) == 0) == spread {
                        activate(outcomes, m, lr, frame);
                    }
                    done(outcomes)
                });
                outcomes.record(reached);
            }
        }
    }
}
