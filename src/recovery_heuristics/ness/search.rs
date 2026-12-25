//! A search pass: which way to drift, when to double jump and when to start PK Thunder.

use crate::js::round;

use super::super::common::*;
use super::jibaku::{settle, step_air_vx};
use super::tables::*;
use super::{Mode, Search};

/// The frame nearest the peak of the rise, or -1.
fn apex_frame(vy0: f64) -> i64 {
    if vy0 > 0.0 {
        round(vy0 / GRAVITY) as i64
    } else {
        -1
    }
}

impl Search {
    fn pk_thunder(&mut self, m: Motion, target_lr: i32) {
        if self.mode == Mode::UpperBound {
            self.upper_bound(m.x, m.y, m.vx, target_lr);
        } else {
            self.constructive(m.x, m.y, m.vx, target_lr);
        }
    }

    /// One frame of falling while drifting toward `drift_lr`. False once that ends the path, on
    /// the stage, the ledge or below the blast zone.
    fn fall_frame(&mut self, m: &mut Motion, drift_lr: i32) -> bool {
        let (prev_x, prev_y) = (m.x, m.y);
        m.vy = apply_gravity(m.vy, GRAVITY, TVEL_BASE);
        m.vx = step_air_vx(m.vx, f64::from(drift_lr) * STICK_TOWARD);
        m.x += m.vx;
        m.y += m.vy;
        if let Some((outcome, x)) = settle(prev_x, prev_y, m).outcome {
            self.tally
                .record(outcome, facing_toward_stage(x, self.facing));
            return false;
        }
        m.y >= DEATH_Y
    }

    /// Falls while drifting toward `drift_lr`, starting PK Thunder at each delay tried.
    fn delay_then_pkt(&mut self, start: Motion, target_lr: i32, drift_lr: i32) {
        if self.tally.done() {
            return;
        }
        if drift_lr == target_lr {
            self.freefall(start, target_lr);
            if self.tally.done() {
                return;
            }
            if self.mode == Mode::UpperBound {
                self.freefall(start, -target_lr);
                if self.tally.done() {
                    return;
                }
            }
        }

        let open_air_margin_x = LEDGE_R_X + CLIFFCATCH_X + 50.0;
        let apex = apex_frame(start.vy);
        let mut m = start;
        for delay in 0..=MAX_DELAY_FRAMES {
            if self.tally.done() {
                return;
            }
            let stage_only = self.tally.ledge;
            let min_target_y = if stage_only { 0.0 } else { -CLIFFCATCH_Y };
            if m.vy <= 0.0 && m.y + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < min_target_y {
                return;
            }
            // Falling in open air without speed or drift toward the stage.
            if m.vy <= 0.0 && m.x.abs() > open_air_margin_x {
                let toward = if m.x > 0.0 { -1 } else { 1 };
                if m.vx * f64::from(toward) <= 0.0 && drift_lr * toward <= 0 {
                    let safe_target_x = f64::max(
                        if stage_only {
                            LEDGE_R_X
                        } else {
                            LEDGE_R_X + CLIFFCATCH_X
                        },
                        HULL_NESS.max_half_x + 5.0,
                    );
                    if m.x.abs() - max_pkt2_open_air_horiz_reach(m.y, min_target_y) > safe_target_x
                    {
                        return;
                    }
                }
            }

            let at_apex = delay as i64 == apex;
            let eval = (delay > 0 || drift_lr == target_lr)
                && match self.mode {
                    Mode::Fast => {
                        let near_ceil = m.y <= HULL_NESS.ceil_y + 100.0
                            && m.y >= HULL_NESS.ceil_y - 1200.0
                            && m.x.abs() < LEDGE_R_X + 400.0;
                        let step = if near_ceil { 2 } else { FAST_DELAY_STEP };
                        delay % step == 0 || at_apex
                    }
                    Mode::Dense => delay % 2 == 0 || at_apex,
                    Mode::FastFine | Mode::UpperBound => true,
                };
            if eval {
                self.pk_thunder(m, target_lr);
                if self.tally.done() {
                    return;
                }
            }

            if !self.fall_frame(&mut m, drift_lr) {
                return;
            }
        }
    }

    /// The double jump toward `drift_lr`, with PK Thunder during it or in the fall after it.
    /// `force_forward` starts with the stick just inside the forward jump's range, for the taller
    /// jump while drifting backward.
    fn double_jump(
        &mut self,
        x0: f64,
        y0: f64,
        drift_lr: i32,
        target_lr: i32,
        force_forward: bool,
    ) {
        if self.tally.done() {
            return;
        }
        let stage_only = self.tally.ledge;
        let min_target_y = if stage_only { 0.0 } else { -CLIFFCATCH_Y };
        let target_x = if stage_only {
            LEDGE_R_X
        } else {
            LEDGE_R_X + CLIFFCATCH_X
        };
        let safe_target_x = f64::max(target_x, HULL_NESS.max_half_x + 5.0);
        let max_peak_y = y0 + 1515.0;
        if max_peak_y + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < min_target_y {
            return;
        }
        let open_air_margin_x = LEDGE_R_X + CLIFFCATCH_X + 50.0;
        if x0.abs() > open_air_margin_x {
            let toward = if x0 > 0.0 { -1 } else { 1 };
            let (max_toward, end_toward) = if drift_lr == toward {
                (2350.0, 2350.0)
            } else if drift_lr == 0 {
                (350.0, 350.0)
            } else {
                (200.0, -1500.0)
            };
            let min_fall_y = f64::max(
                DEATH_Y,
                min_target_y - PKT2_MAX_TRAVEL - *PKT2_MAX_POST_RISE,
            );
            // Interrupted during the jump.
            let mut best_reach =
                max_toward + 1150.0 + max_pkt2_open_air_horiz_reach(max_peak_y, min_target_y);
            // Or after it, some frames into the fall.
            let mut fy = y0 + 1350.0;
            let mut fvy = -26.0;
            for d in 0..=MAX_DELAY_FRAMES {
                if fy < min_fall_y {
                    break;
                }
                let reach = end_toward
                    + d as f64 * AIR_SPEED_MAX_X
                    + 500.0
                    + max_pkt2_open_air_horiz_reach(fy, min_target_y);
                if reach > best_reach {
                    best_reach = reach;
                }
                fvy = apply_gravity(fvy, GRAVITY, TVEL_BASE);
                fy += fvy;
            }
            if x0.abs() - best_reach > safe_target_x {
                return;
            }
        }

        let forward = force_forward || drift_lr == 0 || drift_lr == self.facing;
        let (dy_curve, dz_curve) = if forward {
            (&DJ_F_DY, &DJ_F_DZ)
        } else {
            (&DJ_B_DY, &DJ_B_DZ)
        };
        let stick_x = f64::from(drift_lr) * STICK_TOWARD;
        let init_stick_x = if force_forward && drift_lr != 0 && drift_lr != self.facing {
            f64::from(drift_lr * 10)
        } else {
            stick_x
        };

        // Frame 0 does not move by the animation.
        let mut vel_x = step_air_vx(init_stick_x * JUMPAERIAL_VEL_X, init_stick_x);
        let mut m = Motion {
            x: x0 + vel_x,
            y: y0,
            vx: vel_x,
            vy: 0.0,
        };
        let coll = resolve_dream_land_underside_collision(x0, y0, m.x, m.y, &HULL_NESS);
        if coll.collided {
            m.x = coll.x;
            m.y = coll.y;
        }
        if let Some(outcome) = outcome_this_frame(x0, y0, m.x, m.y, CLIFFCATCH_X, CLIFFCATCH_Y) {
            self.tally
                .record(outcome, facing_toward_stage(m.x, self.facing));
            if self.tally.done() {
                return;
            }
        }
        if m.y < DEATH_Y {
            return;
        }

        if self.mode != Mode::Fast {
            self.pk_thunder(m, target_lr);
            if self.tally.done() {
                return;
            }
        }

        for (i, (&dy, &dz)) in dy_curve.iter().zip(dz_curve).enumerate() {
            let (prev_x, prev_y) = (m.x, m.y);
            let dz = dz * f64::from(self.facing);
            vel_x = step_air_vx(vel_x, stick_x);
            m.vx = vel_x + dz;
            m.vy = dy;
            m.x += m.vx;
            m.y += m.vy;
            if let Some((outcome, x)) = settle(prev_x, prev_y, &mut m).outcome {
                self.tally
                    .record(outcome, facing_toward_stage(x, self.facing));
                if self.tally.done() {
                    return;
                }
            }
            if m.y < DEATH_Y {
                return;
            }

            let k = i + 1;
            let interrupt = match self.mode {
                Mode::UpperBound | Mode::FastFine => true,
                Mode::Dense if k % 4 == 0 => true,
                Mode::Fast | Mode::Dense => matches!(k, 15 | 30 | 45 | 55 | 61 | 68),
            };
            if interrupt {
                self.pk_thunder(m, target_lr);
                if self.tally.done() {
                    return;
                }
            }
        }

        // Frame 75 on is an ordinary fall.
        self.delay_then_pkt(m, target_lr, target_lr);
        if self.tally.done() || self.mode != Mode::UpperBound {
            return;
        }
        self.delay_then_pkt(m, target_lr, 0);
        if self.tally.done() {
            return;
        }
        self.delay_then_pkt(m, target_lr, -target_lr);
    }

    /// Every double jump tried from one point of the fall before it.
    fn jumps_from(&mut self, m: Motion, target_lr: i32) {
        let clear_lr = -target_lr;
        self.double_jump(m.x, m.y, target_lr, target_lr, false);
        if self.tally.done() {
            return;
        }
        // The forward jump peaks a little higher than the backward one.
        if self.mode != Mode::Fast && target_lr != self.facing {
            self.double_jump(m.x, m.y, target_lr, target_lr, true);
            if self.tally.done() {
                return;
            }
        }
        if self.mode == Mode::UpperBound {
            self.double_jump(m.x, m.y, 0, target_lr, false);
            if self.tally.done() {
                return;
            }
            self.double_jump(m.x, m.y, clear_lr, target_lr, false);
            if self.tally.done() {
                return;
            }
            if clear_lr != self.facing {
                self.double_jump(m.x, m.y, clear_lr, target_lr, true);
            }
        } else if m.y < 0.0 && m.x.abs() <= LEDGE_R_X + 400.0 {
            self.double_jump(m.x, m.y, clear_lr, target_lr, false);
        }
    }

    pub(super) fn run_pass(&mut self, mode: Mode, start: Motion, jumps: u8) {
        self.mode = mode;
        let (x0, y0, vx0, vy0) = (start.x, start.y, start.vx, start.vy);
        let primary_lr = if x0 < 0.0 {
            1
        } else if x0 > 0.0 {
            -1
        } else {
            self.facing
        };
        let secondary_lr = -primary_lr;
        let can_cross_under_stage = y0 < 0.0 && vx0.abs() > 60.0 && x0 * vx0 < 0.0;
        // The upper bound drifts every way inside one pass, so one side covers both.
        let one_side =
            mode == Mode::UpperBound || (x0.abs() > LEDGE_R_X + 600.0 && !can_cross_under_stage);
        let target_lrs = [primary_lr, secondary_lr];

        for &target_lr in &target_lrs[..if one_side { 1 } else { 2 }] {
            if self.tally.done() {
                break;
            }
            let clear_lr = -target_lr;

            // Without the double jump, which is tried with a jump left too.
            let all = [target_lr, 0, clear_lr];
            let near = [target_lr, clear_lr];
            let no_jump_drifts: &[i32] = if mode == Mode::UpperBound {
                &all
            } else if y0 < 0.0 && x0.abs() <= LEDGE_R_X + 400.0 {
                &near
            } else {
                &near[..1]
            };
            for &drift_lr in no_jump_drifts {
                self.delay_then_pkt(start, target_lr, drift_lr);
                if self.tally.done() {
                    break;
                }
            }
            if self.tally.done() {
                break;
            }

            if jumps != 1 {
                continue;
            }
            let apex = apex_frame(vy0);
            let pre_drifts = if mode == Mode::UpperBound {
                &all[..]
            } else {
                &all[..1]
            };
            for &pre_drift in pre_drifts {
                if self.tally.done() {
                    break;
                }
                let mut m = start;
                for pre in 0..=MAX_PRE_JUMP_DELAY {
                    if self.tally.done() {
                        break;
                    }
                    let min_target_y = if self.tally.ledge { 0.0 } else { -CLIFFCATCH_Y };
                    if m.vy <= 0.0
                        && m.y + 1515.0 + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < min_target_y
                    {
                        break;
                    }
                    let should_jump = (pre > 0 || pre_drift == target_lr)
                        && (mode == Mode::UpperBound
                            || mode == Mode::FastFine
                            || (mode == Mode::Dense && pre % 4 == 0)
                            || pre % FAST_PRE_JUMP_STEP == 0
                            || pre as i64 == apex);
                    if should_jump {
                        self.jumps_from(m, target_lr);
                        if self.tally.done() {
                            break;
                        }
                    }
                    if !self.fall_frame(&mut m, pre_drift) {
                        break;
                    }
                    // Falling away from the stage for good.
                    if mode != Mode::UpperBound
                        && m.vy <= 0.0
                        && m.vx * f64::from(target_lr) <= STICK_TOWARD * JUMPAERIAL_VEL_X
                        && (m.y > 0.0 || m.x.abs() > LEDGE_R_X + 400.0)
                    {
                        break;
                    }
                }
            }
        }
    }
}
