//! PK Thunder 1: Ness holding still while he steers the head back into himself.

use std::collections::HashSet;
use std::f64::consts::PI;

use crate::js::{atan2, cos, round, sin};

use super::super::common::*;
use super::jibaku::{settle, step_friction_only_vx};
use super::tables::*;
use super::{Mode, Search};

const HOLD_LEN: usize = PKT_START_FRAMES + PKT1_LIFETIME + PKT_END_DELAY_US + 2;

/// Ness's path through `SpecialAirHiStart` and `Hold`, which the steering does not change.
pub(super) struct Hold {
    pub x: [f64; HOLD_LEN],
    pub y: [f64; HOLD_LEN],
    pub vx: [f64; HOLD_LEN],
    pub vy: [f64; HOLD_LEN],
}

impl Hold {
    pub fn new() -> Self {
        Self {
            x: [0.0; HOLD_LEN],
            y: [0.0; HOLD_LEN],
            vx: [0.0; HOLD_LEN],
            vy: [0.0; HOLD_LEN],
        }
    }
}

/// Whether PK Thunder's head, moving from `prev` to `p`, hits Dream Land's floor, walls,
/// underside or (with `platforms`) pass-through platforms, which ends the move without a Jibaku.
pub fn ness_pkt1_hits_dream_land(
    prev_x: f64,
    prev_y: f64,
    px: f64,
    py: f64,
    platforms: bool,
) -> bool {
    // The head's lowest point is 100 below it.
    let descends_between = |plane_y: f64, left_x: f64, right_x: f64| {
        if prev_y >= plane_y && py < plane_y {
            let t = (plane_y - prev_y) / (py - prev_y);
            let cross_x = prev_x + t * (px - prev_x);
            cross_x >= left_x && cross_x <= right_x
        } else {
            false
        }
    };
    if descends_between(100.0, -LEDGE_R_X, LEDGE_R_X) {
        return true;
    }
    if platforms
        && py < prev_y
        && PKT1_PLATFORMS
            .iter()
            .any(|p| descends_between(p.y + 100.0, p.left_x, p.right_x))
    {
        return true;
    }
    // Just above the floor, the lower half of the diamond still meets its lip.
    if (0.0..100.0).contains(&py) && px.abs() < LEDGE_R_X + (100.0 - py) {
        return true;
    }
    (py < 0.0 || prev_y < 0.0)
        && (is_inside_dream_land_ecb_hull(px, py, &HULL_NESS_PKT1)
            || resolve_dream_land_underside_collision(prev_x, prev_y, px, py, &HULL_NESS_PKT1)
                .collided)
}

/// Whether PK Thunder spawned here hits the flat underside however it is steered.
pub(super) fn pkt1_guaranteed_hits_flat_ceiling(spawn_x: f64, spawn_y: f64) -> bool {
    let ceil_y = HULL_NESS_PKT1.ceil_y;
    if spawn_y > ceil_y {
        return false;
    }
    (1..=15).any(|i| {
        spawn_y + PKT1_BOUNDS.ceil_min_dy[i] > ceil_y
            && spawn_x.abs() + PKT1_BOUNDS.ceil_max_dx[i] < DREAM_LAND_HULL_BOTTOM_HALF_X
    })
}

/// What the templates of one PK Thunder share.
struct Launch {
    max_k: usize,
    spawn_x: f64,
    spawn_y: f64,
    target_lr: i32,
    saw_missed: bool,
    /// In the fast mode, the launch angles and times already tried.
    tried: Option<HashSet<i32>>,
}

impl Search {
    /// Fills the Start and Hold path, recording any stage or ledge it touches, and returns its
    /// last frame alive.
    pub(super) fn populate_hold(&mut self, x0: f64, y0: f64, vx0: f64) -> usize {
        let mut m = Motion {
            x: x0,
            y: y0,
            vx: vx0 / 2.0,
            vy: 0.0,
        };
        let mut grav_delay = PKT_GRAVITY_DELAY;
        let mut max_k = 0;
        self.hold.x[0] = m.x;
        self.hold.y[0] = m.y;
        self.hold.vx[0] = m.vx;
        self.hold.vy[0] = m.vy;
        // Hold outlasts the thunder by the end delay.
        for k in 1..=PKT_START_FRAMES + PKT1_LIFETIME + PKT_END_DELAY_US {
            let (prev_x, prev_y) = (m.x, m.y);
            if grav_delay > 0 {
                grav_delay -= 1;
            } else {
                m.vy = apply_gravity(m.vy, PKT_GRAVITY, TVEL_BASE);
            }
            m.vx = step_friction_only_vx(m.vx);
            m.x += m.vx;
            m.y += m.vy;
            if let Some((outcome, x)) = settle(prev_x, prev_y, &mut m).outcome {
                self.tally
                    .record(outcome, facing_toward_stage(x, self.facing));
                if self.tally.done() {
                    return k;
                }
            }
            if m.y < DEATH_Y {
                break;
            }
            self.hold.x[k] = m.x;
            self.hold.y[k] = m.y;
            self.hold.vx[k] = m.vx;
            self.hold.vy[k] = m.vy;
            max_k = k;
        }
        max_k
    }

    /// Looks for a way back with real steering: PK Thunder 1 along the templates, then 2.
    pub(super) fn constructive(&mut self, x0: f64, y0: f64, vx0: f64, target_lr: i32) {
        if self.tally.done() {
            return;
        }
        let stage_only = self.tally.ledge;
        let target_y = if stage_only { 0.0 } else { -CLIFFCATCH_Y };
        let target_x = if stage_only {
            LEDGE_R_X
        } else {
            LEDGE_R_X + CLIFFCATCH_X
        };
        let safe_target_x = f64::max(target_x, HULL_NESS.max_half_x + 5.0);
        if y0 + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < target_y {
            return;
        }

        let open_air_margin_x = LEDGE_R_X + CLIFFCATCH_X + 50.0;
        let v_init = vx0.abs() * 0.5;
        let hold_decay_steps = f64::ceil(v_init / AIR_FRICTION);
        let max_hold_dx = 0.5 * v_init * (hold_decay_steps + 1.0) + 2.0;
        if x0.abs() - max_hold_dx > open_air_margin_x {
            let max_reach = max_pkt2_open_air_horiz_reach(y0, target_y);
            if x0.abs() - max_hold_dx - max_reach > safe_target_x {
                return;
            }
        }

        let max_k = self.populate_hold(x0, y0, vx0);
        if self.tally.done() {
            return;
        }

        // Let the thunder expire: the latest, and so longest-drifting, missed exit.
        self.missed_pkt1(max_k, PKT1_LIFETIME, target_lr);
        if self.tally.done() {
            return;
        }

        let min_hit_k = PKT_START_FRAMES + PKT_JIBAKU_DELAY;
        if max_k < min_hit_k {
            return;
        }
        let last_hit_k = max_k.min(PKT_START_FRAMES + PKT1_LIFETIME);

        let hit_y_min = self.hold.y[min_hit_k];
        if hit_y_min + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < target_y {
            return;
        }

        let spawn_x = self.hold.x[PKT_START_FRAMES];
        let spawn_y = self.hold.y[PKT_START_FRAMES] + PKT_SPAWN_OFFSET_Y;
        if pkt1_guaranteed_hits_flat_ceiling(spawn_x, spawn_y) {
            self.missed_pkt1(max_k, 1, target_lr);
            return;
        }
        let nx_lo = self.hold.x[min_hit_k].min(self.hold.x[last_hit_k]);
        let nx_hi = self.hold.x[min_hit_k].max(self.hold.x[last_hit_k]);
        if nx_lo > open_air_margin_x || nx_hi < -open_air_margin_x {
            let max_reach = max_pkt2_open_air_horiz_reach(hit_y_min, target_y);
            if nx_lo > open_air_margin_x && nx_lo - max_reach > safe_target_x {
                return;
            }
            if nx_hi < -open_air_margin_x && nx_hi + max_reach < -safe_target_x {
                return;
            }
        }

        let mut launch = Launch {
            max_k,
            spawn_x,
            spawn_y,
            target_lr,
            saw_missed: false,
            tried: (self.mode == Mode::Fast).then(HashSet::new),
        };
        let other_dir = -target_lr;
        if self.mode != Mode::Dense {
            for template in PKT1_FAST_TEMPLATES {
                self.run_template(&mut launch, target_lr, template);
                if self.tally.done() {
                    return;
                }
            }
            if self.mode == Mode::FastFine
                || spawn_x.abs() < LEDGE_R_X + 600.0
                || vx0 * f64::from(target_lr) > 20.0
                || spawn_y <= HULL_NESS.ceil_y + 400.0
            {
                for template in PKT1_FAST_SECONDARY {
                    self.run_template(&mut launch, other_dir, template);
                    if self.tally.done() {
                        return;
                    }
                }
            }
        } else {
            let both = spawn_x.abs() <= LEDGE_R_X + 1200.0 || spawn_y <= HULL_NESS.ceil_y + 600.0;
            let dirs = [target_lr, other_dir];
            for &dir in &dirs[..if both { 2 } else { 1 }] {
                for &template in PKT1_DENSE_TEMPLATES.iter() {
                    self.run_template(&mut launch, dir, template);
                    if self.tally.done() {
                        return;
                    }
                }
            }
        }
    }

    /// Steers one PK Thunder until it hits the stage or Ness, and flies the Jibaku if it hits him.
    fn run_template(&mut self, launch: &mut Launch, turn_dir: i32, [s0, t1, s2]: [usize; 3]) {
        if self.tally.done() {
            return;
        }
        let mut px = launch.spawn_x;
        let mut py = launch.spawn_y;
        // A head that hits the stage still leaves Ness the end of the move and a fall.
        let miss = |search: &mut Self, launch: &mut Launch, h| {
            if !launch.saw_missed {
                launch.saw_missed = true;
                search.missed_pkt1(launch.max_k, h, launch.target_lr);
            }
        };
        if ness_pkt1_hits_dream_land(px, py, px, py, self.platforms) {
            miss(self, launch, 0);
            return;
        }
        let turn = f64::from(turn_dir) * PKT1_ANGLE_STEP;
        let mut phi = PI / 2.0;
        let phase1_end = s0 + t1;
        let phase2_end = phase1_end + s2;
        let phase3_end = phase2_end + 20;
        let max_h = launch.max_k.min(PKT_START_FRAMES + PKT1_LIFETIME) - PKT_START_FRAMES;
        let loop_max_h = if self.mode == Mode::Dense {
            max_h.min(phase3_end + 40)
        } else {
            max_h
        };

        for h in 1..=loop_max_h {
            let k = PKT_START_FRAMES + h;
            let nx = self.hold.x[k];
            let ny = self.hold.y[k] + PKT_CENTER_OFFSET_Y;
            let dphi = if h <= s0 {
                0.0
            } else if h <= phase1_end {
                turn
            } else if h <= phase2_end {
                0.0
            } else if h <= phase3_end {
                turn
            } else {
                // Homing back onto Ness.
                let want = atan2(ny - py, nx - px);
                let mut diff = want - phi;
                while diff > PI {
                    diff -= 2.0 * PI;
                }
                while diff < -PI {
                    diff += 2.0 * PI;
                }
                if diff.abs() >= PKT1_ANGLE_SMALL {
                    if diff > 0.0 {
                        PKT1_ANGLE_STEP
                    } else {
                        -PKT1_ANGLE_STEP
                    }
                } else {
                    diff / PKT1_ANGLE_DIV
                }
            };
            phi += dphi;
            let prev_px = px;
            let prev_py = py;
            px += cos(phi) * PKT1_VEL;
            py += sin(phi) * PKT1_VEL;

            if ness_pkt1_hits_dream_land(prev_px, prev_py, px, py, self.platforms) {
                miss(self, launch, h);
                return;
            }

            if h >= PKT_JIBAKU_DELAY
                && (nx - px).abs() < PKT_COLLIDE_X
                && (ny - py).abs() < PKT_COLLIDE_Y
            {
                let launch_angle = atan2(ny - py, nx - px);
                if let Some(tried) = &mut launch.tried {
                    let angle_bucket = round((launch_angle * 180.0) / PI / 6.0) as i32;
                    let k_bucket = (h / 4) as i32;
                    if !tried.insert((k_bucket << 8) | (angle_bucket & 0xff)) {
                        return;
                    }
                }
                let (x, y) = (self.hold.x[k], self.hold.y[k]);
                self.pkt2(x, y, launch_angle, launch.target_lr);
                return;
            }
        }
    }
}
