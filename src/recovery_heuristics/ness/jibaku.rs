//! Ness's airborne moves after PK Thunder: the Jibaku flight, its bounce off the stage, the end
//! of the move and the falls.

use std::f64::consts::PI;

use crate::js::{acos, atan2, cos, hypot, sign, sin};

use super::super::common::*;
use super::tables::*;
use super::Search;

pub(super) fn step_air_vx(mut vx: f64, stick_x: f64) -> f64 {
    if vx.abs() > AIR_SPEED_MAX_X {
        vx += if vx >= 0.0 { -1.0 } else { 1.0 };
        if vx.abs() < AIR_SPEED_MAX_X {
            vx = sign(vx) * AIR_SPEED_MAX_X;
        }
        return vx;
    }
    clamp_air_vel_x_stick_range(vx, stick_x, AIR_ACCEL, AIR_SPEED_MAX_X, AIR_FRICTION)
}

pub(super) fn step_friction_only_vx(mut vx: f64) -> f64 {
    if vx.abs() > AIR_SPEED_MAX_X {
        vx += if vx >= 0.0 { -1.0 } else { 1.0 };
        if vx.abs() < AIR_SPEED_MAX_X {
            vx = sign(vx) * AIR_SPEED_MAX_X;
        }
        return vx;
    }
    apply_friction(vx, AIR_FRICTION)
}

pub(super) struct Settled {
    /// What the step reached, and the `x` it was reached at.
    pub outcome: Option<(Outcome, f64)>,
    pub hit: Option<UndersideCollision>,
}

/// Resolves the step from `prev` to `m` against the underside and the ledge. A step from below
/// the stage collides before it can grab, one from above only after.
pub(super) fn settle(prev_x: f64, prev_y: f64, m: &mut Motion) -> Settled {
    let mut hit = None;
    let mut collide = |m: &mut Motion| {
        let coll = resolve_dream_land_underside_collision(prev_x, prev_y, m.x, m.y, &HULL_NESS);
        if coll.collided {
            m.x = coll.x;
            m.y = coll.y;
            hit = Some(coll);
        }
    };
    if prev_y < 0.0 {
        collide(m);
    }
    let outcome = outcome_this_frame(prev_x, prev_y, m.x, m.y, CLIFFCATCH_X, CLIFFCATCH_Y)
        .map(|outcome| (outcome, m.x));
    if prev_y >= 0.0 {
        collide(m);
    }
    Settled { outcome, hit }
}

impl Search {
    /// Records what a step reached, and whether that ends the trajectory.
    fn land(&mut self, settled: &Settled, lr: i32) -> bool {
        let Some((outcome, x)) = settled.outcome else {
            return false;
        };
        self.tally.record(outcome, facing_toward_stage(x, lr));
        true
    }

    fn fall_special(&mut self, mut m: Motion, target_lr: i32, current_lr: i32) {
        m.vx = clamp_magnitude(m.vx, FALL_SPECIAL_CAP);
        if m.vy <= 0.0 {
            if m.y < -CLIFFCATCH_Y {
                return;
            }
            let frames = f64::ceil((m.y + CLIFFCATCH_Y) / f64::max(-m.vy, GRAVITY));
            if m.x.abs() - frames * FALL_SPECIAL_CAP > LEDGE_R_X + CLIFFCATCH_X {
                return;
            }
        }
        for _ in 0..MAX_HELPLESS_FRAMES {
            if m.vy <= 0.0 && m.y < -CLIFFCATCH_Y {
                return;
            }
            let (prev_x, prev_y) = (m.x, m.y);
            m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
            m.vx = clamp_air_vel_x_stick_range(
                m.vx,
                f64::from(target_lr) * STICK_TOWARD,
                AIR_ACCEL,
                FALL_SPECIAL_CAP,
                AIR_FRICTION,
            );
            m.x += m.vx;
            m.y += m.vy;
            let settled = settle(prev_x, prev_y, &mut m);
            if self.land(&settled, current_lr) || m.y < DEATH_Y {
                return;
            }
        }
    }

    fn special_air_hi_end(&mut self, mut m: Motion, target_lr: i32, current_lr: i32) {
        for _ in 0..PKT2_END_FRAMES {
            let (prev_x, prev_y) = (m.x, m.y);
            m.vy = apply_gravity(m.vy, PKT_GRAVITY, TVEL_BASE);
            m.vx = step_friction_only_vx(m.vx);
            m.x += m.vx;
            m.y += m.vy;
            let settled = settle(prev_x, prev_y, &mut m);
            if self.land(&settled, current_lr) || m.y < DEATH_Y {
                return;
            }
        }
        self.fall_special(m, target_lr, current_lr);
    }

    pub(super) fn freefall(&mut self, mut m: Motion, target_lr: i32) {
        for _ in 0..MAX_HELPLESS_FRAMES {
            if m.vy <= 0.0 && m.y < -CLIFFCATCH_Y {
                return;
            }
            let (prev_x, prev_y) = (m.x, m.y);
            m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
            m.vx = step_air_vx(m.vx, f64::from(target_lr) * STICK_TOWARD);
            m.x += m.vx;
            m.y += m.vy;
            let settled = settle(prev_x, prev_y, &mut m);
            if self.land(&settled, self.facing) || m.y < DEATH_Y {
                return;
            }
        }
    }

    /// PK Thunder 2 (`SpecialAirHiJibaku`), sliding along walls or bouncing off the stage, then
    /// the end of the move and `FallSpecial`.
    pub(super) fn pkt2(&mut self, x0: f64, y0: f64, launch_angle: f64, target_lr: i32) {
        let cos_a = cos(launch_angle);
        let sin_a = sin(launch_angle);
        let lr_i = if cos_a >= 0.0 { 1 } else { -1 };
        let lr = f64::from(lr_i);
        let mut jibaku_angle = atan2(sin_a, lr * cos_a);
        let mut m = Motion {
            x: x0,
            y: y0,
            vx: cos(jibaku_angle) * PKT2_VEL * lr,
            vy: sin(jibaku_angle) * PKT2_VEL,
        };

        for _ in 0..PKT2_FRAMES {
            let prev = m;
            m.vx -= PKT2_DECEL * cos(jibaku_angle) * lr;
            m.vy -= PKT2_DECEL * sin(jibaku_angle);
            if m.vx.abs() > prev.vx.abs() {
                m.vx = prev.vx;
            }
            if m.vy.abs() > prev.vy.abs() {
                m.vy = prev.vy;
            }
            m.x += m.vx;
            m.y += m.vy;

            let settled = settle(prev.x, prev.y, &mut m);
            if self.land(&settled, lr_i) {
                return;
            }

            if let Some(hit) = settled.hit {
                let speed = hypot(m.vx, m.vy);
                if speed > 1e-6 {
                    let dot_n = (m.vx * hit.nx + m.vy * hit.ny) / speed;
                    let angle_diff = acos(dot_n.clamp(-1.0, 1.0));
                    if angle_diff > PKT2_HALT_ANGLE {
                        self.bound(m, &hit, target_lr);
                        return;
                    }
                    if hit.kind == Some(SurfaceKind::Wall) {
                        // `ftNessSpecialHiCollideWallPhysics`.
                        let two_pi = 2.0 * PI;
                        let half_pi = PI / 2.0;
                        let mut angle_old = if lr_i == 1 {
                            jibaku_angle
                        } else {
                            PI - jibaku_angle
                        };
                        if angle_old > two_pi {
                            angle_old -= two_pi;
                        }
                        let mut angle_new = atan2(hit.ny, hit.nx);
                        if angle_new > two_pi {
                            angle_new -= two_pi;
                        }
                        let add = if hit.nx < 0.0 {
                            angle_old + PI < angle_new
                        } else {
                            angle_new + PI < angle_old
                        };
                        angle_new = if add {
                            angle_new + half_pi
                        } else {
                            angle_new - half_pi
                        };
                        let rot = angle_new - jibaku_angle * lr;
                        let cr = cos(rot);
                        let sr = sin(rot);
                        let nvx = m.vx * cr - m.vy * sr;
                        let nvy = m.vx * sr + m.vy * cr;
                        m.vx = nvx;
                        m.vy = nvy;
                        jibaku_angle = atan2(m.vy, m.vx * lr);
                    }
                }
            }
            if m.y < DEATH_Y {
                return;
            }
        }

        self.special_air_hi_end(m, target_lr, lr_i);
    }

    /// `SpecialAirHiBound`: a head-on hit reflects Ness at half speed, facing the surface.
    fn bound(&mut self, mut m: Motion, hit: &UndersideCollision, target_lr: i32) {
        let vn = m.vx * hit.nx + m.vy * hit.ny;
        m.vx = clamp_magnitude(
            (m.vx - 2.0 * vn * hit.nx) * PKT2_REBOUND_VEL_MAG,
            AIR_SPEED_MAX_X,
        );
        m.vy = (m.vy - 2.0 * vn * hit.ny) * PKT2_REBOUND_VEL_MAG;
        let bound_lr = if m.vx < 0.0 { 1 } else { -1 };
        for _ in 0..PKT2_BOUND_FRAMES {
            let (prev_x, prev_y) = (m.x, m.y);
            m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
            m.vx = step_friction_only_vx(m.vx);
            m.x += m.vx;
            m.y += m.vy;
            let settled = settle(prev_x, prev_y, &mut m);
            if self.land(&settled, bound_lr) || m.y < DEATH_Y {
                return;
            }
        }
        self.fall_special(m, target_lr, bound_lr);
    }

    /// PK Thunder hits something else at frame `hit_h`: Ness holds on a while, ends the move and
    /// falls.
    pub(super) fn missed_pkt1(&mut self, max_k: usize, hit_h: usize, target_lr: i32) {
        let end_hold_h = PKT_JIBAKU_DELAY.max(hit_h + self.end_delay);
        let k = PKT_START_FRAMES + end_hold_h;
        if k > max_k {
            return;
        }
        let m = Motion {
            x: self.hold.x[k],
            y: self.hold.y[k],
            vx: self.hold.vx[k],
            vy: self.hold.vy[k],
        };
        self.special_air_hi_end(m, target_lr, self.facing);
    }
}
