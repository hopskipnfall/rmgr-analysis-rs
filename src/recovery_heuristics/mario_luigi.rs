//! Mario's and Luigi's Super Jump Punch and Tornado.
//!
//! The one rising Tornado of an airtime is assumed to be still available, as frames do not record
//! it.

use std::f64::consts::PI;
use std::sync::LazyLock;

use super::common::*;
use crate::js::{cos, round, sign, sin};

struct Attr {
    /// Scales the Super Jump Punch's animation.
    size: f64,
    gravity: f64,
    tvel_base: f64,
    tvel_fast: f64,
    air_accel: f64,
    air_speed_max_x: f64,
    air_friction: f64,
    cliffcatch_x: f64,
    cliffcatch_y: f64,
    jump_height_mul: f64,
    jump_height_base: f64,
    jumpaerial_height: f64,
    jumpaerial_vel_x: f64,
    hull: &'static DreamLandEcbHull,
    /// Frames of the Super Jump Punch before it launches.
    sjp_windup_frames: u32,
}

impl Attr {
    fn jump_vy(&self) -> f64 {
        (80.0 * self.jump_height_mul + self.jump_height_base) * self.jumpaerial_height
    }

    /// Drift in ordinary falling, easing back a speed above the cap.
    fn drift_vx(&self, mut vx: f64, stick_x: f64) -> f64 {
        if vx.abs() > self.air_speed_max_x {
            vx += if vx >= 0.0 { -1.0 } else { 1.0 };
            if vx.abs() < self.air_speed_max_x {
                vx = sign(vx) * self.air_speed_max_x;
            }
            return vx;
        }
        clamp_air_vel_x_stick_range(
            vx,
            stick_x,
            self.air_accel,
            self.air_speed_max_x,
            self.air_friction,
        )
    }

    fn step(&self, m: &mut Motion, dy: f64) -> Option<Outcome> {
        step_frame(m, dy, self.hull, |px, py, x, y| {
            outcome_this_frame(px, py, x, y, self.cliffcatch_x, self.cliffcatch_y)
        })
    }

    /// One frame of plain falling, holding the stick toward `lr`, or neutral at 0.
    fn fall(&self, m: &mut Motion, lr: f64) -> Option<Outcome> {
        m.vy = apply_gravity(m.vy, self.gravity, self.tvel_base);
        m.vx = self.drift_vx(m.vx, lr * STICK_TOWARD);
        let dy = m.vy;
        self.step(m, dy)
    }
}

fn mario_attr(jp: bool) -> Attr {
    Attr {
        size: if jp { 1.0 } else { 1.12 },
        gravity: 2.4,
        tvel_base: 44.0,
        tvel_fast: 70.0,
        air_accel: 0.025,
        air_speed_max_x: 30.0,
        air_friction: 0.2,
        cliffcatch_x: 400.0,
        cliffcatch_y: 360.0,
        jump_height_mul: 0.7,
        jump_height_base: 26.0,
        jumpaerial_height: 0.9,
        jumpaerial_vel_x: 0.35,
        hull: &HULL_MARIO,
        sjp_windup_frames: 5,
    }
}

fn luigi_attr(jp: bool) -> Attr {
    Attr {
        size: if jp { 1.0 } else { 1.12 },
        gravity: 2.1,
        tvel_base: 42.0,
        tvel_fast: 67.5,
        air_accel: 0.025,
        air_speed_max_x: if jp { 26.0 } else { 22.5 },
        air_friction: 0.15,
        cliffcatch_x: 400.0,
        cliffcatch_y: 360.0,
        jump_height_mul: 0.7,
        jump_height_base: 30.0,
        jumpaerial_height: 0.9,
        jumpaerial_vel_x: 0.35,
        hull: &HULL_LUIGI,
        sjp_windup_frames: 6,
    }
}

// From `ftmario.h`, `ftmariospecialhi.c`, `ftmariospeciallw.c` and the Tornado's animation.
const SJP_AIR_DRIFT: f64 = 0.6;
const SJP_WINDUP_GRAVITY: f64 = 0.5;
const TORNADO_VEL_X_AIR: f64 = 0.03;
const TORNADO_VEL_X_CLAMP: f64 = 17.0;
const TORNADO_VEL_Y_BASE: f64 = 15.0;
const TORNADO_VEL_Y_TAP: f64 = 22.0;
const TORNADO_VEL_Y_CLAMP: f64 = 40.0;
const TORNADO_MASH_END_FRAME: u32 = 42;
const TORNADO_TOTAL_FRAMES: u32 = 82;

const MAX_DELAY_FRAMES: u32 = super::frames::MAX_FALL_FRAMES;
const FAST_DELAY_STEP: i64 = 10;
const MAX_PRE_TORNADO_DELAY: i64 = 120;

/// The `dy` of each frame of the aerial Super Jump Punch at size 1: the TransN track of
/// `637_FTMarioAnimSuperJumpPunchAir.c`, times the move's 0.95.
const SJP_DY_BASE: [f64; 33] = [
    183.1564, 168.8893, 155.088, 141.7526, 128.883, 116.4793, 104.5415, 93.0695, 82.0634, 71.5232,
    61.4488, 51.8403, 42.6976, 34.0208, 25.8099, 18.0649, 10.7857, 3.9723, -2.3751, -8.2568,
    -13.6725, -18.6224, -23.1064, -27.1245, -30.6768, -33.7632, -36.3838, -38.5385, -40.2273,
    -41.4503, -42.2074, -42.4987, -42.324,
];

/// The forward movement of the same frames.
const SJP_DZ_BASE: [f64; 33] = [
    59.0293, 55.3252, 51.8225, 48.5212, 45.4212, 42.5226, 39.8254, 37.3295, 35.035, 32.9419,
    31.0501, 29.3597, 27.8707, 26.583, 25.0907, 23.3165, 21.6273, 20.0234, 18.5046, 17.0709,
    15.7224, 14.459, 13.2808, 12.1877, 11.1798, 10.257, 9.4194, 8.667, 7.9996, 7.4175, 6.9205,
    6.5086, 6.1819,
];

/// Bounds on one steered Super Jump Punch at size 1, for pruning.
#[derive(Clone, Copy)]
struct SjpBounds {
    peak_dy: f64,
    max_abs_dx: f64,
    exit_fall_speed: f64,
}

struct SjpAngle {
    cos: f64,
    sin: f64,
    pos_lr: SjpBounds,
    neg_lr: SjpBounds,
}

fn make_sjp_angle(deg: f64) -> SjpAngle {
    let rad = (deg * PI) / 180.0;
    let (cos, sin) = (cos(rad), sin(rad));
    let bounds = |lr: f64| {
        let (mut x, mut y) = (0.0_f64, 0.0_f64);
        let (mut peak_dy, mut max_abs_dx, mut last_vy) = (0.0_f64, 0.0_f64, 0.0);
        for (dy, dz) in SJP_DY_BASE.into_iter().zip(SJP_DZ_BASE) {
            let dz = lr * dz;
            let vy = dz * sin + dy * cos;
            x += dz * cos - dy * sin;
            y += vy;
            last_vy = vy;
            peak_dy = peak_dy.max(y);
            max_abs_dx = max_abs_dx.max(x.abs());
        }
        SjpBounds {
            peak_dy: peak_dy + 1.0,
            max_abs_dx: max_abs_dx + 1.0,
            exit_fall_speed: -last_vy,
        }
    };
    SjpAngle {
        cos,
        sin,
        pos_lr: bounds(1.0),
        neg_lr: bounds(-1.0),
    }
}

// The stick steers the punch between -18 and 18 degrees, in steps of 0.6.
static SJP_ANGLES_FAST: LazyLock<Vec<SjpAngle>> = LazyLock::new(|| {
    [-18.0, -9.0, 0.0, 9.0, 18.0]
        .into_iter()
        .map(make_sjp_angle)
        .collect()
});
static SJP_ANGLES_EXACT: LazyLock<Vec<SjpAngle>> = LazyLock::new(|| {
    (0..61)
        .map(|i| make_sjp_angle(f64::from(i - 30) * 0.6))
        .collect()
});

/// The loosest bounds over every angle and both facings.
static SJP_LIMITS: LazyLock<SjpBounds> = LazyLock::new(|| {
    SJP_ANGLES_EXACT
        .iter()
        .flat_map(|a| [a.pos_lr, a.neg_lr])
        .fold(
            SjpBounds {
                peak_dy: f64::NEG_INFINITY,
                max_abs_dx: f64::NEG_INFINITY,
                exit_fall_speed: f64::INFINITY,
            },
            |acc, b| SjpBounds {
                peak_dy: acc.peak_dy.max(b.peak_dy),
                max_abs_dx: acc.max_abs_dx.max(b.max_abs_dx),
                exit_fall_speed: acc.exit_fall_speed.min(b.exit_fall_speed),
            },
        )
});

fn tornado_taps_b(k: u32) -> bool {
    (k <= 38 && k % 2 == 0) || k == TORNADO_MASH_END_FRAME - 1
}

/// The most a Tornado in open air can rise.
fn tornado_max_rise(attr: &Attr) -> f64 {
    let (mut y, mut peak) = (0.0_f64, 0.0_f64);
    let mut vy = TORNADO_VEL_Y_BASE - TORNADO_VEL_Y_TAP;
    for k in 0..TORNADO_TOTAL_FRAMES {
        if tornado_taps_b(k) {
            vy = TORNADO_VEL_Y_CLAMP.min(vy + TORNADO_VEL_Y_TAP);
        }
        vy = apply_gravity(vy, attr.gravity, attr.tvel_base);
        y += vy;
        peak = peak.max(y);
    }
    peak + 1.0
}

/// The most a double jump can rise.
fn jump_max_rise(attr: &Attr) -> f64 {
    let mut y = 0.0;
    let mut vy = attr.jump_vy();
    while vy > 0.0 {
        vy = apply_gravity(vy, attr.gravity, attr.tvel_base);
        if vy > 0.0 {
            y += vy;
        }
    }
    y + 1.0
}

enum Tornado {
    /// Touched down on the stage during the move, which cannot catch the ledge.
    Landed,
    Died,
    /// The motion as the move ends.
    Ended(Motion),
}

/// One Tornado with B tapped as fast as possible. A `drift_lr` of 0 holds neutral.
fn simulate_tornado(x: f64, y: f64, vx: f64, drift_lr: f64, attr: &Attr) -> Tornado {
    let mut m = Motion {
        x,
        y,
        vx: clamp_magnitude(vx, TORNADO_VEL_X_CLAMP),
        vy: TORNADO_VEL_Y_BASE - TORNADO_VEL_Y_TAP,
    };
    let mut friction = 0.0;
    let stick_x = drift_lr * STICK_TOWARD;

    for k in 0..TORNADO_TOTAL_FRAMES {
        if tornado_taps_b(k) {
            m.vy = TORNADO_VEL_Y_CLAMP.min(m.vy + TORNADO_VEL_Y_TAP);
        }
        m.vy = apply_gravity(m.vy, attr.gravity, attr.tvel_base);
        if k >= TORNADO_MASH_END_FRAME {
            friction -= 2.0;
        }
        let clamp = (TORNADO_VEL_X_CLAMP + friction).max(0.0);
        m.vx = clamp_magnitude(m.vx + stick_x * TORNADO_VEL_X_AIR, clamp);
        let dy = m.vy;
        let landed = step_frame(&mut m, dy, attr.hull, |px, py, x, y| {
            check_lands_on_main_floor(px, py, x, y).then_some(())
        });
        if landed.is_some() {
            return Tornado::Landed;
        }
        if m.y < DEATH_Y {
            return Tornado::Died;
        }
    }
    Tornado::Ended(m)
}

struct Search<'a> {
    attr: &'a Attr,
    start: Motion,
    jumps: u8,
    outcomes: RecoveryOutcomes,
}

/// How finely one pass searches.
struct Pass {
    angles: &'static [SjpAngle],
    pre_jump_step: i64,
    pre_tornado_step: i64,
    post_jump_tornado_step: i64,
    exact: bool,
}

impl Search<'_> {
    fn done(&self) -> bool {
        self.outcomes.can_reach_ledge && self.outcomes.can_reach_stage
    }

    /// The lowest height still worth reaching.
    fn target_y(&self) -> f64 {
        if self.outcomes.can_reach_ledge {
            0.0
        } else {
            -self.attr.cliffcatch_y
        }
    }

    fn target_x(&self) -> f64 {
        if self.outcomes.can_reach_ledge {
            LEDGE_R_X
        } else {
            LEDGE_R_X + self.attr.cliffcatch_x
        }
    }

    /// Every steering angle of a Super Jump Punch from here.
    fn sjp(&mut self, x0: f64, y0: f64, vx0: f64, target_lr: f64, angles: &[SjpAngle]) {
        let attr = self.attr;
        let limits = *SJP_LIMITS;
        let max_climb = limits.peak_dy * attr.size;
        // The windup only falls, so this bounds every angle.
        if y0 + max_climb < self.target_y() {
            return;
        }

        let mut windup = Motion {
            x: x0,
            y: y0,
            vx: vx0 / 1.5,
            vy: 0.0,
        };
        for _ in 0..attr.sjp_windup_frames {
            let (prev_x, prev_y) = (windup.x, windup.y);
            windup.vy = apply_gravity(windup.vy, SJP_WINDUP_GRAVITY, attr.tvel_base);
            windup.vx = attr.drift_vx(windup.vx, 0.0);
            windup.x += windup.vx;
            windup.y += windup.vy;
            let coll = resolve_dream_land_underside_collision(
                prev_x, prev_y, windup.x, windup.y, attr.hull,
            );
            if coll.collided {
                windup.x = coll.x;
                windup.y = coll.y;
            }
            if windup.y < DEATH_Y {
                return;
            }
        }
        let (wx, wy) = (windup.x, windup.y);

        let initial_target_y = self.target_y();
        if wy + max_climb < initial_target_y {
            return;
        }

        // Too far out for even the longest reach of any angle.
        let fall_special_cap = attr.air_speed_max_x * SJP_AIR_DRIFT;
        let min_exit_fall_speed = limits.exit_fall_speed * attr.size;
        let max_fall_special_frames =
            ((wy + max_climb - initial_target_y) / min_exit_fall_speed).ceil();
        let max_sjp_dx =
            limits.max_abs_dx * attr.size + max_fall_special_frames * fall_special_cap + 50.0;
        if wx.abs() - max_sjp_dx > self.target_x() {
            return;
        }

        let size = attr.size;
        let lr_size = target_lr * size;
        let abs_wx = wx.abs();

        for spec in angles {
            if self.done() {
                return;
            }
            let target_y = self.target_y();
            let target_x = self.target_x();
            let bounds = if target_lr == 1.0 {
                spec.pos_lr
            } else {
                spec.neg_lr
            };
            let max_y = wy + bounds.peak_dy * size;
            if max_y < target_y {
                continue;
            }
            let exit_fall = bounds.exit_fall_speed * size;
            let angle_fall_frames = ((max_y - target_y) / exit_fall).ceil();
            if abs_wx - (bounds.max_abs_dx * size + angle_fall_frames * fall_special_cap + 50.0)
                > target_x
            {
                continue;
            }
            let mut m = Motion {
                x: wx,
                y: wy,
                vx: 0.0,
                vy: 0.0,
            };
            let mut resolved = false;

            for (dy, dz) in SJP_DY_BASE.into_iter().zip(SJP_DZ_BASE) {
                let raw_dy = dy * size;
                let raw_dz = dz * lr_size;
                m.vx = raw_dz * spec.cos - raw_dy * spec.sin;
                m.vy = raw_dz * spec.sin + raw_dy * spec.cos;
                let dy = m.vy;
                let outcome = attr.step(&mut m, dy);
                if outcome.is_some() {
                    self.outcomes.record(outcome);
                    resolved = true;
                    break;
                }
                if m.y < DEATH_Y {
                    resolved = true;
                    break;
                }
            }
            if resolved || self.done() {
                continue;
            }

            // FallSpecial: the fast terminal velocity, and less drift.
            let end_target_y = self.target_y();
            let end_target_x = self.target_x();
            if m.vy <= 0.0 {
                if m.y < end_target_y {
                    continue;
                }
                let rem_fall_frames = ((m.y - end_target_y) / (-m.vy).max(1.0)).ceil();
                if m.x.abs() - rem_fall_frames * fall_special_cap > end_target_x {
                    continue;
                }
            }
            m.vx = clamp_magnitude(m.vx, fall_special_cap);
            for _ in 0..MAX_HELPLESS_FRAMES {
                if m.vy <= 0.0 && m.y < end_target_y {
                    break;
                }
                m.vy = apply_gravity(m.vy, attr.gravity, attr.tvel_fast);
                m.vx = clamp_air_vel_x_stick_range(
                    m.vx,
                    target_lr * STICK_TOWARD,
                    attr.air_accel,
                    fall_special_cap,
                    attr.air_friction,
                );
                let dy = m.vy;
                let outcome = attr.step(&mut m, dy);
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

    fn simulate_freefall(&self, mut m: Motion, target_lr: f64) -> Option<Outcome> {
        for _ in 0..MAX_HELPLESS_FRAMES {
            if m.vy <= 0.0 && m.y < -self.attr.cliffcatch_y {
                return None;
            }
            let outcome = self.attr.fall(&mut m, target_lr);
            if outcome.is_some() {
                return outcome;
            }
            if m.y < DEATH_Y {
                return None;
            }
        }
        None
    }

    /// A Super Jump Punch after every delay, drifting toward `drift_lr` until then.
    fn delay_then_sjp(
        &mut self,
        mut m: Motion,
        target_lr: f64,
        angles: &[SjpAngle],
        drift_lr: f64,
    ) {
        if self.done() {
            return;
        }
        if drift_lr == target_lr {
            let outcome = self.simulate_freefall(m, target_lr);
            self.outcomes.record(outcome);
            if self.done() {
                return;
            }
        }

        let attr = self.attr;
        let limits = *SJP_LIMITS;
        let max_sjp_climb = limits.peak_dy * attr.size;
        let fall_special_cap = attr.air_speed_max_x * SJP_AIR_DRIFT;
        let min_exit_fall_speed = limits.exit_fall_speed * attr.size;
        let max_sjp_reach_at_zero_y = limits.max_abs_dx * attr.size
            + ((max_sjp_climb + attr.cliffcatch_y) / min_exit_fall_speed).ceil() * fall_special_cap
            + 50.0;
        for _ in 0..=MAX_DELAY_FRAMES {
            if self.done() {
                return;
            }
            if m.vy <= 0.0 && m.y + max_sjp_climb < self.target_y() {
                return;
            }
            self.sjp(m.x, m.y, m.vx, target_lr, angles);
            if self.done() {
                return;
            }

            let fall_outcome = attr.fall(&mut m, drift_lr);
            if fall_outcome.is_some() {
                self.outcomes.record(fall_outcome);
                return;
            }
            if m.y < DEATH_Y {
                return;
            }
            // Outside the stage, falling, still moving outward and already too far to come back.
            if drift_lr == target_lr
                && m.vx * drift_lr >= 0.0
                && m.y <= 0.0
                && m.vy <= 0.0
                && m.x * drift_lr > LEDGE_R_X + attr.cliffcatch_x + max_sjp_reach_at_zero_y
            {
                return;
            }
        }
    }

    fn run(&mut self, pass: &Pass, target_lrs: &[f64]) {
        let Search {
            attr, start, jumps, ..
        } = *self;
        let &Pass {
            angles,
            exact,
            pre_jump_step,
            pre_tornado_step,
            post_jump_tornado_step,
        } = pass;
        let jump_vy = attr.jump_vy();
        let tornado_max_rise = tornado_max_rise(attr);
        let jump_max_rise = jump_max_rise(attr);
        let sjp_max_climb = SJP_LIMITS.peak_dy * attr.size;
        let apex_frame = if start.vy > 0.0 {
            round(start.vy / attr.gravity) as i64
        } else {
            -1
        };
        let post_jump_max_delay: i64 = if exact { 120 } else { 60 };

        for &target_lr in target_lrs {
            if self.done() {
                break;
            }
            let clear_lr = -target_lr;
            let jumped = |x: f64, y: f64, lr: f64| Motion {
                x,
                y,
                vx: lr * STICK_TOWARD * attr.jumpaerial_vel_x,
                vy: jump_vy,
            };

            // No jump, tried with one left too, so that having it is never worse.
            self.delay_then_sjp(start, target_lr, angles, target_lr);
            if exact && start.y <= 0.0 {
                self.delay_then_sjp(start, target_lr, angles, 0.0);
            }
            if start.y <= attr.hull.ceil_y || (exact && start.y <= 0.0) {
                self.delay_then_sjp(start, target_lr, angles, clear_lr);
            }

            // Jump, then Super Jump Punch, after a fall that keeps a rise or inward speed.
            if jumps == 1 {
                let mut m = start;
                for pre in 0..=MAX_PRE_TORNADO_DELAY {
                    if self.done() {
                        break;
                    }
                    if pre % pre_jump_step == 0 || pre == apex_frame {
                        let jump = jumped(m.x, m.y, target_lr);
                        self.delay_then_sjp(jump, target_lr, angles, target_lr);
                        if exact && m.y <= 0.0 {
                            let jump = Motion { vx: 0.0, ..jump };
                            self.delay_then_sjp(jump, target_lr, angles, 0.0);
                        }
                        if m.y <= attr.hull.ceil_y || (exact && m.y <= 0.0) {
                            let jump = jumped(m.x, m.y, clear_lr);
                            self.delay_then_sjp(jump, target_lr, angles, clear_lr);
                        }
                        if self.done() {
                            break;
                        }
                    }
                    let fall_outcome = attr.fall(&mut m, target_lr);
                    if fall_outcome.is_some() {
                        self.outcomes.record(fall_outcome);
                        break;
                    }
                    if m.y < DEATH_Y {
                        break;
                    }
                    // From here, jumping earlier and delaying afterward does at least as well.
                    let height = if exact { 0.0 } else { attr.hull.ceil_y };
                    if m.vy <= 0.0
                        && m.vx * target_lr <= STICK_TOWARD * attr.jumpaerial_vel_x
                        && m.y > height
                    {
                        break;
                    }
                }
            }

            // Tornado, then the jump if there is one, then Super Jump Punch.
            let max_remaining_rise =
                tornado_max_rise + if jumps == 1 { jump_max_rise } else { 0.0 } + sjp_max_climb;
            let mut m = start;
            for pre in 0..=MAX_PRE_TORNADO_DELAY {
                if self.done() {
                    break;
                }
                if m.vy <= 0.0 && m.y + max_remaining_rise < self.target_y() {
                    break;
                }
                if pre % pre_tornado_step == 0 || pre == apex_frame {
                    let drift_dirs: &[f64] = if exact {
                        if m.y <= 0.0 {
                            &[target_lr, 0.0, clear_lr]
                        } else {
                            &[target_lr, 0.0]
                        }
                    } else if m.y <= attr.hull.ceil_y {
                        &[target_lr, clear_lr]
                    } else {
                        &[target_lr]
                    };
                    for &drift_lr in drift_dirs {
                        if self.done() {
                            break;
                        }
                        let torn = match simulate_tornado(m.x, m.y, m.vx, drift_lr, attr) {
                            Tornado::Landed => {
                                self.outcomes.record(Some(Outcome::Both));
                                break;
                            }
                            Tornado::Died => continue,
                            Tornado::Ended(torn) => torn,
                        };
                        if jumps == 1 {
                            let jump = jumped(torn.x, torn.y, target_lr);
                            self.delay_then_sjp(jump, target_lr, angles, target_lr);
                            if exact && torn.y <= 0.0 {
                                let jump = Motion { vx: 0.0, ..jump };
                                self.delay_then_sjp(jump, target_lr, angles, 0.0);
                            }
                            if torn.y <= attr.hull.ceil_y || (exact && torn.y <= 0.0) {
                                let jump = jumped(torn.x, torn.y, clear_lr);
                                self.delay_then_sjp(jump, target_lr, angles, clear_lr);
                            }
                            if self.done() {
                                break;
                            }
                        }
                        self.delay_then_sjp(torn, target_lr, angles, target_lr);
                        if exact && torn.y <= 0.0 && torn.x.abs() <= LEDGE_R_X + 800.0 {
                            self.delay_then_sjp(torn, target_lr, angles, 0.0);
                            self.delay_then_sjp(torn, target_lr, angles, clear_lr);
                        }
                    }
                    if self.done() {
                        break;
                    }
                }
                let fall_outcome = attr.fall(&mut m, target_lr);
                if fall_outcome.is_some() {
                    self.outcomes.record(fall_outcome);
                    break;
                }
                if m.y < DEATH_Y {
                    break;
                }
            }

            // Jump first, then Tornado: for starts too low for the Tornado's end, or under the
            // stage.
            if jumps == 1 {
                let jump_apex = round(jump_vy / attr.gravity) as i64;
                let max_rise_after_jump = tornado_max_rise + sjp_max_climb;
                let start_lrs: &[f64] = if exact {
                    if start.y <= 0.0 {
                        &[target_lr, 0.0, clear_lr]
                    } else {
                        &[target_lr]
                    }
                } else if start.y <= attr.hull.ceil_y {
                    &[target_lr, clear_lr]
                } else {
                    &[target_lr]
                };
                for &jump_lr in start_lrs {
                    if self.done() {
                        break;
                    }
                    let mut m = jumped(start.x, start.y, jump_lr);
                    for d in 0..=post_jump_max_delay {
                        if self.done() {
                            break;
                        }
                        if m.vy <= 0.0 && m.y + max_rise_after_jump < self.target_y() {
                            break;
                        }
                        if d % post_jump_tornado_step == 0 || d == jump_apex {
                            let tornado_dirs: &[f64] = if !exact {
                                &[target_lr]
                            } else if m.y <= 0.0 {
                                &[target_lr, 0.0, clear_lr]
                            } else {
                                &[target_lr, 0.0]
                            };
                            for &tornado_lr in tornado_dirs {
                                if self.done() {
                                    break;
                                }
                                match simulate_tornado(m.x, m.y, m.vx, tornado_lr, attr) {
                                    Tornado::Landed => {
                                        self.outcomes.record(Some(Outcome::Both));
                                        break;
                                    }
                                    Tornado::Died => {}
                                    Tornado::Ended(torn) => {
                                        self.delay_then_sjp(torn, target_lr, angles, target_lr);
                                    }
                                }
                            }
                            if self.done() {
                                break;
                            }
                        }
                        let fall_outcome = attr.fall(&mut m, jump_lr);
                        if fall_outcome.is_some() {
                            self.outcomes.record(fall_outcome);
                            break;
                        }
                        if m.y < DEATH_Y {
                            break;
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn recovery_outcomes(
    start: Motion,
    jumps: u8,
    luigi: bool,
    jp: bool,
) -> RecoveryOutcomes {
    let attr = if luigi {
        luigi_attr(jp)
    } else {
        mario_attr(jp)
    };
    let mut search = Search {
        attr: &attr,
        start,
        jumps,
        outcomes: RecoveryOutcomes::default(),
    };

    let primary_lr = if start.x <= 0.0 { 1.0 } else { -1.0 };
    let both_lrs = [primary_lr, -primary_lr];
    let can_cross_under_stage = start.y < 0.0 && start.vx.abs() > 60.0 && start.x * start.vx < 0.0;
    let target_lrs = if start.x.abs() > LEDGE_R_X + 600.0 && !can_cross_under_stage {
        &both_lrs[..1]
    } else {
        &both_lrs[..]
    };

    // A coarse pass settles clear cases quickly.
    search.run(
        &Pass {
            angles: &SJP_ANGLES_FAST,
            pre_jump_step: FAST_DELAY_STEP,
            pre_tornado_step: FAST_DELAY_STEP,
            post_jump_tornado_step: FAST_DELAY_STEP,
            exact: false,
        },
        target_lrs,
    );
    // Anything short of reaching the stage is searched again with every angle and frame.
    if !search.outcomes.can_reach_stage {
        search.run(
            &Pass {
                angles: &SJP_ANGLES_EXACT,
                pre_jump_step: 1,
                pre_tornado_step: 1,
                post_jump_tornado_step: 1,
                exact: true,
            },
            target_lrs,
        );
    }
    search.outcomes
}
