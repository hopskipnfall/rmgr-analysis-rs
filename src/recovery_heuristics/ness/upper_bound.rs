//! An upper bound on PK Thunder over every launch angle and time, by interval arithmetic. What it
//! cannot reach, no stick input can.

use crate::js::{cos, sin};

use super::super::common::*;
use super::jibaku::step_friction_only_vx;
use super::pk_thunder1::pkt1_guaranteed_hits_flat_ceiling;
use super::tables::*;
use super::Search;

/// An angle range is halved at most this often, down to 1/64 degree.
const MAX_BISECT_DEPTH: u32 = 6;

#[derive(Debug, Clone, Copy, Default)]
struct Reach {
    stage: bool,
    ledge: bool,
}

/// An interval of positions.
#[derive(Debug, Clone, Copy)]
struct Area {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
}

impl Area {
    fn point(x: f64, y: f64) -> Self {
        Self {
            x_min: x,
            x_max: x,
            y_min: y,
            y_max: y,
        }
    }

    /// What a step from `self` to `to` sweeps.
    fn sweep(&self, to: &Self) -> Self {
        Self {
            x_min: if self.x_min < to.x_min {
                self.x_min
            } else {
                to.x_min
            },
            x_max: if self.x_max > to.x_max {
                self.x_max
            } else {
                to.x_max
            },
            y_min: if self.y_min < to.y_min {
                self.y_min
            } else {
                to.y_min
            },
            y_max: if self.y_max > to.y_max {
                self.y_max
            } else {
                to.y_max
            },
        }
    }

    fn touches_hull(&self) -> bool {
        self.y_min < 0.0
            && self.y_max > HULL_NESS.ceil_y
            && self.x_min < HULL_NESS.max_half_x
            && self.x_max > -HULL_NESS.max_half_x
    }
}

/// What a step from somewhere in `prev` to somewhere in `to` may reach.
fn step_outcomes(prev: &Area, to: &Area, need_ledge: bool) -> Reach {
    let sx_min = if prev.x_min < to.x_min {
        prev.x_min
    } else {
        to.x_min
    };
    let sx_max = if prev.x_max > to.x_max {
        prev.x_max
    } else {
        to.x_max
    };
    let stage = sx_max >= LEDGE_L_X
        && sx_min <= LEDGE_R_X
        && ((prev.y_max > 0.0 && to.y_max > 0.0)
            || (prev.y_max >= 0.0 && to.y_min <= 0.0 && to.y_min < prev.y_max));
    if stage {
        return Reach {
            stage: true,
            ledge: true,
        };
    }
    let ledge = need_ledge
        && prev.y_max >= -CLIFFCATCH_Y
        && to.y_min <= -CLIFFCATCH_Y
        && to.y_min < prev.y_max
        && ((sx_max >= LEDGE_L_X - CLIFFCATCH_X
            && sx_min <= LEDGE_L_X + CORNER_WINDOW - CLIFFCATCH_X)
            || (sx_max >= LEDGE_R_X - CORNER_WINDOW + CLIFFCATCH_X
                && sx_min <= LEDGE_R_X + CLIFFCATCH_X));
    Reach {
        stage: false,
        ledge,
    }
}

/// Widens a box that may have met the underside to take in where the collision can put it.
fn widen_at_hull(prev: &Area, to: &mut Area) {
    let swept = prev.sweep(to);
    if !swept.touches_hull() {
        return;
    }
    if to.x_max > 0.0 {
        to.x_max = f64::max(to.x_max, HULL_NESS.max_half_x + HULL_SURFACE_EPS);
    }
    if to.x_min < 0.0 {
        to.x_min = f64::min(to.x_min, -(HULL_NESS.max_half_x + HULL_SURFACE_EPS));
    }
    if swept.y_min <= HULL_NESS.ceil_y + 50.0 {
        to.y_min = f64::min(to.y_min, HULL_NESS.ceil_y - HULL_SURFACE_EPS);
    }
}

/// Carries a box of positions and velocities through `SpecialAirHiEnd` or `Bound`, then
/// `FallSpecial` with any stick input.
#[allow(clippy::too_many_arguments)]
fn propagate_post_jibaku(
    mut at: Area,
    mut vx_min: f64,
    mut vx_max: f64,
    mut vy_min: f64,
    mut vy_max: f64,
    phase_frames: usize,
    phase_gravity: f64,
    need_ledge: bool,
) -> Reach {
    let mut reach = Reach::default();

    for _ in 0..phase_frames {
        let prev = at;
        vy_min = apply_gravity(vy_min, phase_gravity, TVEL_BASE);
        vy_max = apply_gravity(vy_max, phase_gravity, TVEL_BASE);
        vx_min = step_friction_only_vx(vx_min);
        vx_max = step_friction_only_vx(vx_max);
        at.x_min += vx_min;
        at.x_max += vx_max;
        at.y_min += vy_min;
        at.y_max += vy_max;
        widen_at_hull(&prev, &mut at);
        let out = step_outcomes(&prev, &at, need_ledge && !reach.ledge);
        if out.stage {
            return out;
        }
        reach.ledge |= out.ledge;
        if at.y_max < DEATH_Y {
            return reach;
        }
    }

    let min_target_y = if need_ledge && !reach.ledge {
        -CLIFFCATCH_Y
    } else {
        0.0
    };
    for _ in 0..MAX_HELPLESS_FRAMES {
        if vy_max <= 0.0 && at.y_max < min_target_y {
            break;
        }
        let prev = at;
        vy_min = apply_gravity(vy_min, GRAVITY, TVEL_BASE);
        vy_max = apply_gravity(vy_max, GRAVITY, TVEL_BASE);
        vx_min = clamp_air_vel_x_stick_range(
            vx_min,
            -STICK_TOWARD,
            AIR_ACCEL,
            FALL_SPECIAL_CAP,
            AIR_FRICTION,
        );
        vx_max = clamp_air_vel_x_stick_range(
            vx_max,
            STICK_TOWARD,
            AIR_ACCEL,
            FALL_SPECIAL_CAP,
            AIR_FRICTION,
        );
        at.x_min += vx_min;
        at.x_max += vx_max;
        at.y_min += vy_min;
        at.y_max += vy_max;
        widen_at_hull(&prev, &mut at);
        let out = step_outcomes(&prev, &at, need_ledge && !reach.ledge);
        if out.stage {
            return out;
        }
        reach.ledge |= out.ledge;
        if at.y_max < DEATH_Y {
            break;
        }
    }
    reach
}

/// One Hold frame to launch from, and what PK Thunder's head must manage to hit Ness there.
struct Aim {
    nx: f64,
    ny: f64,
    /// Ness's hit box from the head's spawn.
    cx: f64,
    cy: f64,
    /// The head's least rise by now.
    min_dy: f64,
    /// The head's least squared distance from its spawn by now.
    min_dist_sq: Option<f64>,
    target_lr: i32,
}

impl Aim {
    /// Whether the head can be in the hit box where a launch at this angle would have it.
    fn passes_gate(&self, ray: &Ray) -> bool {
        let end_x = self.cx - ray.r_max * ray.cos;
        let end_y = self.cy - ray.r_max * ray.sin;
        if self.cy < self.min_dy && end_y < self.min_dy {
            return false;
        }
        if let Some(min_sq) = self.min_dist_sq {
            let d0 = self.cx * self.cx + self.cy * self.cy;
            let d1 = end_x * end_x + end_y * end_y;
            if d0 < min_sq && d1 < min_sq {
                return false;
            }
        }
        true
    }
}

impl Search {
    /// Bounds the launch angles from `from` to `to`, within one 1-degree cell, halving the range
    /// while it may still reach something new.
    fn angle_cell(&mut self, aim: &Aim, from: Ray, to: Ray, corner: Option<Corner>, depth: u32) {
        if self.tally.done() {
            return;
        }
        let (cx, cy) = (aim.cx, aim.cy);

        // The gate over the whole wedge of the hit box that these angles cover.
        let v1x = cx - from.r_max * from.cos;
        let v1y = cy - from.r_max * from.sin;
        let v2x = cx - to.r_max * to.cos;
        let v2y = cy - to.r_max * to.sin;
        let mut max_vert_y = cy;
        if v1y > max_vert_y {
            max_vert_y = v1y;
        }
        if v2y > max_vert_y {
            max_vert_y = v2y;
        }
        let corner = corner.filter(|c| c.rad >= from.rad && c.rad <= to.rad);
        if let Some(c) = corner {
            if cy + c.dy > max_vert_y {
                max_vert_y = cy + c.dy;
            }
        }
        if max_vert_y < aim.min_dy {
            return;
        }

        if let Some(min_sq) = aim.min_dist_sq {
            let mut max_d2 = cx * cx + cy * cy;
            let d1 = v1x * v1x + v1y * v1y;
            let d2 = v2x * v2x + v2y * v2y;
            if d1 > max_d2 {
                max_d2 = d1;
            }
            if d2 > max_d2 {
                max_d2 = d2;
            }
            if let Some(c) = corner {
                let (vcx, vcy) = (cx + c.dx, cy + c.dy);
                let dc = vcx * vcx + vcy * vcy;
                if dc > max_d2 {
                    max_d2 = dc;
                }
            }
            if max_d2 < min_sq {
                return;
            }
        }

        // The box holding every Jibaku in the range, until it meets the underside.
        let cos_min = if from.cos < to.cos { from.cos } else { to.cos };
        let cos_max = if from.cos > to.cos { from.cos } else { to.cos };
        let sin_min = if from.sin < to.sin { from.sin } else { to.sin };
        let sin_max = if from.sin > to.sin { from.sin } else { to.sin };

        let need_ledge = !self.tally.ledge;
        let (nx, ny) = (aim.nx, aim.ny);
        let mut prev = Area::point(nx, ny);
        let mut cell = Reach::default();
        // The first frame that may meet the underside, and the boxes before and after it.
        let mut hull_step = None;

        #[allow(clippy::needless_range_loop)] // `k` is a frame number, not only an index
        for k in 1..=PKT2_FRAMES {
            let dist = PKT2_STEPS.dist[k];
            let at = Area {
                x_min: nx + dist * cos_min,
                x_max: nx + dist * cos_max,
                y_min: ny + dist * sin_min,
                y_max: ny + dist * sin_max,
            };
            if prev.sweep(&at).touches_hull() {
                hull_step = Some((k, prev, at));
                break;
            }
            let out = step_outcomes(&prev, &at, need_ledge && !cell.ledge);
            if out.stage {
                cell = out;
                break;
            }
            cell.ledge |= out.ledge;
            if at.y_max < DEATH_Y {
                break;
            }
            prev = at;
        }

        if hull_step.is_none() && !cell.stage && prev.y_max >= DEATH_Y {
            let end_speed = PKT2_STEPS.speed[PKT2_FRAMES];
            let post = propagate_post_jibaku(
                prev,
                end_speed * cos_min,
                end_speed * cos_max,
                end_speed * sin_min,
                end_speed * sin_max,
                PKT2_END_FRAMES,
                PKT_GRAVITY,
                need_ledge && !cell.ledge,
            );
            cell.stage |= post.stage;
            cell.ledge |= post.ledge;
        }

        let mut hull = Reach::default();
        let mut hull_needs_bisect = false;
        if let Some((hull_k, before, after)) = hull_step {
            let max_possible_y = after.y_max + PKT2_STEPS.remaining[hull_k] + *PKT2_MAX_POST_RISE;
            let target_y = if self.tally.ledge { 0.0 } else { -CLIFFCATCH_Y };
            if max_possible_y >= target_y {
                if depth < MAX_BISECT_DEPTH {
                    hull_needs_bisect = true;
                } else {
                    let swept = before.sweep(&after);
                    // Every angle bounces off the flat underside, down and away.
                    let ceil_bound = before.y_max <= HULL_NESS.ceil_y
                        && after.y_min > HULL_NESS.ceil_y
                        && swept.x_min > -DREAM_LAND_HULL_BOTTOM_HALF_X + 1.0
                        && swept.x_max < DREAM_LAND_HULL_BOTTOM_HALF_X - 1.0
                        && sin_min > -*PKT2_HALT_COS;
                    if !ceil_bound {
                        let need_ledge = !self.tally.ledge && !cell.ledge;
                        if let Some(post) =
                            wall_bound(&from, &to, hull_k, &before, &after, need_ledge)
                        {
                            hull = post;
                        } else if max_possible_y >= 0.0 {
                            hull = Reach {
                                stage: true,
                                ledge: true,
                            };
                        } else if max_possible_y >= -CLIFFCATCH_Y {
                            hull.ledge = true;
                        }
                    }
                }
            }
        }

        let any_stage = cell.stage || hull.stage;
        let any_ledge = cell.ledge || hull.ledge;
        if !(any_stage || hull_needs_bisect || (any_ledge && !self.tally.ledge)) {
            return;
        }

        // Try the middle angle for real: a witness ends the search early.
        let tm = 0.5 * (from.rad + to.rad);
        let cos_m = cos(tm);
        let sin_m = sin(tm);
        let mid = Ray {
            rad: tm,
            cos: cos_m,
            sin: sin_m,
            r_max: self_hit_r_max(cos_m, sin_m),
        };
        if aim.passes_gate(&mid) {
            self.pkt2(nx, ny, tm, aim.target_lr);
            if self.tally.done() {
                return;
            }
        }

        if !any_stage && !hull_needs_bisect && self.tally.ledge {
            return;
        }

        if depth < MAX_BISECT_DEPTH {
            self.angle_cell(aim, from, mid, corner, depth + 1);
            if self.tally.done() {
                return;
            }
            self.angle_cell(aim, mid, to, corner, depth + 1);
            return;
        }

        // At full depth, whatever is unresolved counts.
        if any_stage {
            self.tally.record(Outcome::Stage, true);
        } else if any_ledge {
            self.tally.record(Outcome::Ledge, true);
        }
    }

    /// The bound over PK Thunder from one state: every Hold frame and every launch angle.
    pub(super) fn upper_bound(&mut self, x0: f64, y0: f64, vx0: f64, target_lr: i32) {
        if self.tally.done() {
            return;
        }
        let target = |ledge_reached: bool| {
            if ledge_reached {
                (0.0, LEDGE_R_X)
            } else {
                (-CLIFFCATCH_Y, LEDGE_R_X + CLIFFCATCH_X)
            }
        };
        let (init_target_y, init_target_x) = target(self.tally.ledge);
        if y0 + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < init_target_y {
            return;
        }

        let open_air_margin_x = LEDGE_R_X + CLIFFCATCH_X + 50.0;
        let safe_x = |x: f64| f64::max(x, HULL_NESS.max_half_x + 5.0);
        let v_init = vx0.abs() * 0.5;
        let hold_decay_steps = f64::ceil(v_init / AIR_FRICTION);
        let max_hold_dx = 0.5 * v_init * (hold_decay_steps + 1.0) + 2.0;
        if x0.abs() - max_hold_dx > open_air_margin_x {
            let max_reach = max_pkt2_open_air_horiz_reach(y0, init_target_y);
            if x0.abs() - max_hold_dx - max_reach > safe_x(init_target_x) {
                return;
            }
        }

        let max_k = self.populate_hold(x0, y0, vx0);
        if self.tally.done() {
            return;
        }

        // Missed PK Thunder exits, the earliest and thunder expiry, drifting either way.
        for hit_h in [0, PKT1_LIFETIME] {
            for lr in [target_lr, -target_lr] {
                self.missed_pkt1(max_k, hit_h, lr);
                if self.tally.done() {
                    return;
                }
            }
        }

        let min_hit_k = PKT_START_FRAMES + PKT_JIBAKU_DELAY;
        if max_k < min_hit_k {
            return;
        }
        let last_hit_k = max_k.min(PKT_START_FRAMES + PKT1_LIFETIME);

        let hit_y_min = self.hold.y[min_hit_k];
        let (after_target_y, after_target_x) = target(self.tally.ledge);
        let safe_after_x = safe_x(after_target_x);
        if hit_y_min + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < after_target_y {
            return;
        }

        let spawn_x = self.hold.x[PKT_START_FRAMES];
        let spawn_y = self.hold.y[PKT_START_FRAMES] + PKT_SPAWN_OFFSET_Y;
        if pkt1_guaranteed_hits_flat_ceiling(spawn_x, spawn_y) {
            return;
        }

        // Ness's `x` is monotone over the Hold, so its ends bound it.
        let nx_lo = self.hold.x[min_hit_k].min(self.hold.x[last_hit_k]);
        let nx_hi = self.hold.x[min_hit_k].max(self.hold.x[last_hit_k]);
        if nx_lo > open_air_margin_x || nx_hi < -open_air_margin_x {
            let max_reach = max_pkt2_open_air_horiz_reach(hit_y_min, after_target_y);
            if nx_lo > open_air_margin_x && nx_lo - max_reach > safe_after_x {
                return;
            }
            if nx_hi < -open_air_margin_x && nx_hi + max_reach < -safe_after_x {
                return;
            }
        }

        #[allow(clippy::needless_range_loop)] // `h` is a frame number, not only an index
        for h in PKT_JIBAKU_DELAY..=last_hit_k - PKT_START_FRAMES {
            if self.tally.done() {
                return;
            }
            let k = PKT_START_FRAMES + h;
            let nx = self.hold.x[k];
            let ny = self.hold.y[k];

            let (target_y, target_x) = target(self.tally.ledge);
            let safe_target_x = safe_x(target_x);

            if ny + PKT2_MAX_TRAVEL + *PKT2_MAX_POST_RISE < target_y {
                break;
            }

            let cx = nx - spawn_x;
            let cy = ny + PKT_CENTER_OFFSET_Y - spawn_y;
            let min_dy = PKT1_BOUNDS.min_dy[h];
            if cy + PKT_COLLIDE_Y < min_dy {
                continue;
            }

            let min_dist_sq = PKT1_BOUNDS.min_dist_sq.get(h).copied();
            if let Some(min_sq) = min_dist_sq {
                let max_dx = cx.abs() + PKT_COLLIDE_X;
                let max_dy = cy.abs() + PKT_COLLIDE_Y;
                if max_dx * max_dx + max_dy * max_dy < min_sq {
                    continue;
                }
            }

            let far_right = nx > open_air_margin_x;
            let far_left = nx < -open_air_margin_x;
            if far_right || far_left {
                let max_reach = max_pkt2_open_air_horiz_reach(ny, target_y);
                if far_right && nx - max_reach > safe_target_x {
                    continue;
                }
                if far_left && nx + max_reach < -safe_target_x {
                    continue;
                }
            }

            let aim = Aim {
                nx,
                ny,
                cx,
                cy,
                min_dy,
                min_dist_sq,
                target_lr,
            };
            for cell in UB_CELLS.iter() {
                if self.tally.done() {
                    return;
                }
                let (cell_target_y, cell_target_x) = target(self.tally.ledge);
                let fall_frames = || {
                    let y_at_tvel = ny + cell.jibaku_end_max_y + cell.dy_to_tvel_max;
                    if y_at_tvel >= cell_target_y {
                        cell.t_to_tvel_max
                            + f64::ceil((y_at_tvel - cell_target_y) / TVEL_BASE)
                            + 1.0
                    } else {
                        cell.t_to_tvel_max + 1.0
                    }
                };
                // Skip a whole cell that cannot get back: in open air by its flight's extent,
                // otherwise by its height alone.
                if far_right && nx + cell.jibaku_end_min_dx > open_air_margin_x {
                    if ny + cell.peak_dy_through_fall < cell_target_y {
                        continue;
                    }
                    if nx + cell.jibaku_end_min_x - fall_frames() * FALL_SPECIAL_CAP
                        > cell_target_x + 5.0
                    {
                        continue;
                    }
                } else if far_left && nx + cell.jibaku_end_max_dx < -open_air_margin_x {
                    if ny + cell.peak_dy_through_fall < cell_target_y {
                        continue;
                    }
                    if nx + cell.jibaku_end_max_x + fall_frames() * FALL_SPECIAL_CAP
                        < -(cell_target_x + 5.0)
                    {
                        continue;
                    }
                } else if ny + f64::max(0.0, PKT2_MAX_TRAVEL * cell.max_sin) + *PKT2_MAX_POST_RISE
                    < cell_target_y
                {
                    continue;
                }

                self.angle_cell(&aim, cell.from, cell.to, cell.corner, 0);
            }

            // Once Ness has stopped drifting far outside the stage and every angle passes the
            // height gate, later frames are the same launch from lower down.
            if h >= 60
                && self.hold.vx[k] == 0.0
                && nx.abs() > LEDGE_R_X + 1200.0
                && cy - PKT_COLLIDE_Y >= min_dy
            {
                break;
            }
        }
    }
}

/// If every angle in the range bounces off the same wall edge on frame `k`, what the bounce and
/// the fall after it may reach.
fn wall_bound(
    from: &Ray,
    to: &Ray,
    k: usize,
    before: &Area,
    after: &Area,
    need_ledge: bool,
) -> Option<Reach> {
    let swept = before.sweep(after);
    for e in &HULL_NESS.edges {
        if e.kind != SurfaceKind::Wall {
            continue;
        }
        if e.side == 1.0 && swept.x_min <= 0.0 {
            continue;
        }
        if e.side == -1.0 && swept.x_max >= 0.0 {
            continue;
        }
        if swept.y_min <= e.b.y + 1.0 || swept.y_max >= e.a.y - 1.0 {
            continue;
        }
        let pick = |normal: f64, when_positive: f64, otherwise: f64| {
            if normal >= 0.0 {
                when_positive
            } else {
                otherwise
            }
        };
        let prev_d0 = pick(e.gnx, before.x_min, before.x_max) * e.gnx
            + pick(e.gny, before.y_min, before.y_max) * e.gny
            - (e.a.x * e.gnx + e.a.y * e.gny);
        let curr_d1 = pick(e.gnx, after.x_max, after.x_min) * e.gnx
            + pick(e.gny, after.y_max, after.y_min) * e.gny
            - (e.a.x * e.gnx + e.a.y * e.gny);
        if prev_d0 <= 0.0 || curr_d1 >= 0.0 {
            continue;
        }
        let dot0 = from.cos * e.nx + from.sin * e.ny;
        let dot1 = to.cos * e.nx + to.sin * e.ny;
        if dot0 < *PKT2_HALT_COS && dot1 < *PKT2_HALT_COS {
            let speed = PKT2_STEPS.speed[k];
            let rebound = |ray: &Ray| {
                let vx = speed * ray.cos;
                let vy = speed * ray.sin;
                let vn = vx * e.nx + vy * e.ny;
                (
                    clamp_magnitude(
                        (vx - 2.0 * vn * e.nx) * PKT2_REBOUND_VEL_MAG,
                        AIR_SPEED_MAX_X,
                    ),
                    (vy - 2.0 * vn * e.ny) * PKT2_REBOUND_VEL_MAG,
                )
            };
            let (rvx0, rvy0) = rebound(from);
            let (rvx1, rvy1) = rebound(to);
            let wall_x = |y: f64| {
                e.side * (dream_land_ecb_half_width_at_y(y, &HULL_NESS) + HULL_SURFACE_EPS)
            };
            let wx0 = wall_x(after.y_min);
            let wx1 = wall_x(after.y_max);
            return Some(propagate_post_jibaku(
                Area {
                    x_min: wx0.min(wx1) - 1.0,
                    x_max: wx0.max(wx1) + 1.0,
                    y_min: after.y_min,
                    y_max: after.y_max,
                },
                rvx0.min(rvx1) - 0.5,
                rvx0.max(rvx1) + 0.5,
                rvy0.min(rvy1) - 0.5,
                rvy0.max(rvy1) + 0.5,
                PKT2_BOUND_FRAMES,
                GRAVITY,
                need_ledge,
            ));
        }
    }
    None
}
