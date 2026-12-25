//! Ness's constants, animation curves, steering templates and the tables derived from them.

use std::f64::consts::PI;
use std::sync::LazyLock;

use crate::js::{atan2, cos, hypot, sign, sin};

use super::super::common::{apply_friction, apply_gravity};

// From `239_NessMain.c`, `ftness.h`, `ftnessspecialhi.c`, `ftcommonjumpaerial.c`,
// `wpnesspkthunder.c` and `wpvars.h`. Only the delay after a missed PK Thunder differs by region.
pub(super) const GRAVITY: f64 = 2.7;
pub(super) const TVEL_BASE: f64 = 55.0;
pub(super) const AIR_ACCEL: f64 = 0.04;
pub(super) const AIR_SPEED_MAX_X: f64 = 28.0;
pub(super) const AIR_FRICTION: f64 = 0.4;
pub(super) const CLIFFCATCH_X: f64 = 280.0;
pub(super) const CLIFFCATCH_Y: f64 = 420.0;
pub(super) const JUMPAERIAL_VEL_X: f64 = 0.35;
pub(super) const PKT_START_FRAMES: usize = 23;
pub(super) const PKT_GRAVITY_DELAY: u32 = 25;
pub(super) const PKT_GRAVITY: f64 = 0.5;
pub(super) const PKT_JIBAKU_DELAY: usize = 30;
pub(super) const PKT_END_DELAY_US: usize = 30;
pub(super) const PKT_END_DELAY_JP: usize = 20;
pub(super) const PKT_COLLIDE_X: f64 = 250.0;
pub(super) const PKT_COLLIDE_Y: f64 = 370.0;
pub(super) const PKT_CENTER_OFFSET_Y: f64 = 150.0;
/// Joint 12 (the head): (150 + 75) * size 1.05.
pub(super) const PKT_SPAWN_OFFSET_Y: f64 = 236.25;
pub(super) const PKT1_VEL: f64 = 60.0;
/// `WPPKTHUNDER_LIFETIME`.
pub(super) const PKT1_LIFETIME: usize = 160;
pub(super) const PKT1_ANGLE_STEP: f64 = (6.0 * PI) / 180.0;
pub(super) const PKT1_ANGLE_SMALL: f64 = (45.0 * PI) / 180.0;
pub(super) const PKT1_ANGLE_DIV: f64 = 7.5;
pub(super) const PKT2_VEL: f64 = 200.0;
pub(super) const PKT2_DECEL: f64 = 43.0 / 7.0;
pub(super) const PKT2_FRAMES: usize = 28;
pub(super) const PKT2_HALT_ANGLE: f64 = (155.0 * PI) / 180.0;
pub(super) const PKT2_REBOUND_VEL_MAG: f64 = 0.5;
pub(super) const PKT2_END_FRAMES: usize = 30;
pub(super) const PKT2_BOUND_FRAMES: usize = 28;
pub(super) const PKT2_FALLSPECIAL_DRIFT: f64 = 0.6;
pub(super) const FALL_SPECIAL_CAP: f64 = AIR_SPEED_MAX_X * PKT2_FALLSPECIAL_DRIFT;
/// Just over the sum of the Jibaku's 28 step speeds.
pub(super) const PKT2_MAX_TRAVEL: f64 = 3110.0;

pub(super) const MAX_DELAY_FRAMES: usize = super::super::frames::MAX_FALL_FRAMES as usize;
pub(super) const FAST_DELAY_STEP: usize = 4;
pub(super) const MAX_PRE_JUMP_DELAY: usize = 120;
pub(super) const FAST_PRE_JUMP_STEP: usize = 10;

pub(super) struct Platform {
    pub left_x: f64,
    pub right_x: f64,
    pub y: f64,
}

const fn platform(left_x: f64, right_x: f64, y: f64) -> Platform {
    Platform { left_x, right_x, y }
}

// Dream Land's pass-through platforms, which stop a descending PK Thunder.
pub(super) const PKT1_PLATFORMS: [Platform; 3] = [
    platform(-1841.0, -951.0, 904.0),
    platform(951.0, 1892.0, 907.0),
    platform(-570.0, 570.0, 1542.0),
];

/// Bounds on where PK Thunder's head can be after steering at up to 6 degrees a frame from
/// straight up.
pub(super) struct Pkt1Bounds {
    /// The squared least distance from the spawn after `h` frames, up to 60: the constant-rate
    /// arc has the shortest chord, even past a half turn. 1 unit is taken off for rounding.
    pub min_dist_sq: [f64; 61],
    /// The least rise above the spawn after `h` frames.
    pub min_dy: [f64; PKT1_LIFETIME + 1],
    /// The least rise and the most drift of the first 15 frames, for the flat underside.
    pub ceil_min_dy: [f64; 16],
    pub ceil_max_dx: [f64; 16],
}

pub(super) static PKT1_BOUNDS: LazyLock<Pkt1Bounds> = LazyLock::new(|| {
    let mut bounds = Pkt1Bounds {
        min_dist_sq: [0.0; 61],
        min_dy: [0.0; PKT1_LIFETIME + 1],
        ceil_min_dy: [0.0; 16],
        ceil_max_dx: [0.0; 16],
    };
    let mut px = 0.0;
    let mut py = 0.0;
    let mut phi = PI / 2.0;
    for h in 1..=60 {
        phi += PKT1_ANGLE_STEP;
        px += cos(phi) * PKT1_VEL;
        py += sin(phi) * PKT1_VEL;
        let d = f64::max(0.0, hypot(px, py) - 1.0);
        bounds.min_dist_sq[h] = d * d;
        if h <= 30 {
            bounds.min_dy[h] = py - 1.0;
        }
        if h <= 15 {
            bounds.ceil_min_dy[h] = py - 1.0;
            bounds.ceil_max_dx[h] = px.abs() + 1.0;
        }
    }
    for h in 31..=PKT1_LIFETIME {
        bounds.min_dy[h] = bounds.min_dy[30] - (h - 30) as f64 * PKT1_VEL;
    }
    bounds
});

/// The Jibaku's speed and distance after each frame when nothing is in the way.
pub(super) struct Pkt2Steps {
    pub speed: [f64; PKT2_FRAMES + 1],
    pub dist: [f64; PKT2_FRAMES + 1],
    pub remaining: [f64; PKT2_FRAMES + 1],
}

pub(super) static PKT2_STEPS: LazyLock<Pkt2Steps> = LazyLock::new(|| {
    let mut steps = Pkt2Steps {
        speed: [0.0; PKT2_FRAMES + 1],
        dist: [0.0; PKT2_FRAMES + 1],
        remaining: [0.0; PKT2_FRAMES + 1],
    };
    steps.speed[0] = PKT2_VEL;
    let mut speed = PKT2_VEL;
    let mut dist = 0.0;
    for k in 1..=PKT2_FRAMES {
        speed -= PKT2_DECEL;
        dist += speed;
        steps.speed[k] = speed;
        steps.dist[k] = dist;
    }
    for k in 0..=PKT2_FRAMES {
        steps.remaining[k] = dist - steps.dist[k];
    }
    steps
});

/// The most a Jibaku launched straight up still rises once it has ended, with a margin.
pub(super) static PKT2_MAX_POST_RISE: LazyLock<f64> = LazyLock::new(|| {
    let mut vy = PKT2_STEPS.speed[PKT2_FRAMES];
    let mut dy = 0.0;
    let mut peak = 0.0;
    for _ in 0..PKT2_END_FRAMES {
        vy = apply_gravity(vy, PKT_GRAVITY, TVEL_BASE);
        dy += vy;
        if dy > peak {
            peak = dy;
        }
    }
    while vy > 0.0 {
        vy = apply_gravity(vy, GRAVITY, TVEL_BASE);
        dy += vy;
        if dy > peak {
            peak = dy;
        }
    }
    f64::ceil(peak) + 5.0
});

pub(super) static PKT2_HALT_COS: LazyLock<f64> = LazyLock::new(|| cos(PKT2_HALT_ANGLE));

/// Past this a PK Thunder self-hit sends Ness off at the launch angle `theta`: the reach of his
/// hit box in that direction.
pub(super) fn self_hit_r_max(cos: f64, sin: f64) -> f64 {
    let rx = if cos.abs() > 1e-6 {
        PKT_COLLIDE_X / cos.abs()
    } else {
        f64::INFINITY
    };
    let ry = if sin.abs() > 1e-6 {
        PKT_COLLIDE_Y / sin.abs()
    } else {
        f64::INFINITY
    };
    rx.min(ry)
}

/// A corner of the self-hit box: its angle, and its offset from the box's centre reversed.
#[derive(Debug, Clone, Copy)]
pub(super) struct Corner {
    pub rad: f64,
    pub dx: f64,
    pub dy: f64,
}

/// One end of a range of launch angles.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ray {
    pub rad: f64,
    pub cos: f64,
    pub sin: f64,
    pub r_max: f64,
}

/// The Jibaku, its end and the fall after it from one launch angle, clear of the stage.
struct Flight {
    ray: Ray,
    end_dx: f64,
    end_dy: f64,
    min_dx: f64,
    max_dx: f64,
    end_vy: f64,
    peak_dy_through_fall: f64,
}

fn flight(degrees: i32) -> Flight {
    let rad = (f64::from(degrees) * PI) / 180.0;
    let cos_a = cos(rad);
    let sin_a = sin(rad);
    let lr = if cos_a >= 0.0 { 1.0 } else { -1.0 };
    let jibaku_angle = atan2(sin_a, lr * cos_a);
    let mut vx = cos(jibaku_angle) * PKT2_VEL * lr;
    let mut vy = sin(jibaku_angle) * PKT2_VEL;
    let mut dx = 0.0;
    let mut dy = 0.0;
    let mut min_dx = 0.0;
    let mut max_dx = 0.0;
    let mut peak_dy = 0.0;
    let mut advance = |vx: f64, vy: f64, dx: &mut f64, dy: &mut f64| {
        *dx += vx;
        *dy += vy;
        if *dx < min_dx {
            min_dx = *dx;
        }
        if *dx > max_dx {
            max_dx = *dx;
        }
        if *dy > peak_dy {
            peak_dy = *dy;
        }
    };
    for _ in 0..PKT2_FRAMES {
        let prev_vx: f64 = vx;
        let prev_vy: f64 = vy;
        vx -= PKT2_DECEL * cos(jibaku_angle) * lr;
        vy -= PKT2_DECEL * sin(jibaku_angle);
        if vx.abs() > prev_vx.abs() {
            vx = prev_vx;
        }
        if vy.abs() > prev_vy.abs() {
            vy = prev_vy;
        }
        advance(vx, vy, &mut dx, &mut dy);
    }
    for _ in 0..PKT2_END_FRAMES {
        vy = apply_gravity(vy, PKT_GRAVITY, TVEL_BASE);
        if vx.abs() > AIR_SPEED_MAX_X {
            vx += if vx >= 0.0 { -1.0 } else { 1.0 };
            if vx.abs() < AIR_SPEED_MAX_X {
                vx = sign(vx) * AIR_SPEED_MAX_X;
            }
        } else {
            vx = apply_friction(vx, AIR_FRICTION);
        }
        advance(vx, vy, &mut dx, &mut dy);
    }
    let mut dy_to_tvel = 0.0;
    let mut fall_vy = vy;
    while fall_vy > -TVEL_BASE {
        fall_vy = apply_gravity(fall_vy, GRAVITY, TVEL_BASE);
        dy_to_tvel += fall_vy;
        if dy + dy_to_tvel > peak_dy {
            peak_dy = dy + dy_to_tvel;
        }
    }
    Flight {
        ray: Ray {
            rad,
            cos: cos_a,
            sin: sin_a,
            r_max: self_hit_r_max(cos_a, sin_a),
        },
        end_dx: dx,
        end_dy: dy,
        min_dx,
        max_dx,
        end_vy: vy,
        peak_dy_through_fall: peak_dy,
    }
}

/// A 1-degree range of launch angles. The quadrant boundaries are range ends, so `cos` and `sin`
/// are monotone on it and the two ends bound every flight in it.
pub(super) struct UbCell {
    pub from: Ray,
    pub to: Ray,
    pub corner: Option<Corner>,
    pub jibaku_end_min_dx: f64,
    pub jibaku_end_max_dx: f64,
    pub jibaku_end_min_x: f64,
    pub jibaku_end_max_x: f64,
    pub jibaku_end_max_y: f64,
    pub peak_dy_through_fall: f64,
    pub max_sin: f64,
    pub t_to_tvel_max: f64,
    pub dy_to_tvel_max: f64,
}

pub(super) static UB_CELLS: LazyLock<Vec<UbCell>> = LazyLock::new(|| {
    let corner = |signed_x: f64, signed_y: f64| Corner {
        rad: atan2(signed_y, signed_x),
        dx: -signed_x,
        dy: -signed_y,
    };
    let corners = [
        corner(PKT_COLLIDE_X, PKT_COLLIDE_Y),
        corner(-PKT_COLLIDE_X, PKT_COLLIDE_Y),
        corner(-PKT_COLLIDE_X, -PKT_COLLIDE_Y),
        corner(PKT_COLLIDE_X, -PKT_COLLIDE_Y),
    ];
    let flights: Vec<Flight> = (-180..=180).map(flight).collect();
    flights
        .windows(2)
        .map(|pair| {
            let (a, b) = (&pair[0], &pair[1]);
            let mut t_to_tvel_max = 0.0;
            let mut dy_to_tvel_max = 0.0;
            let mut vy = a.end_vy.max(b.end_vy);
            while vy > -TVEL_BASE {
                vy = apply_gravity(vy, GRAVITY, TVEL_BASE);
                dy_to_tvel_max += vy;
                t_to_tvel_max += 1.0;
            }
            UbCell {
                from: a.ray,
                to: b.ray,
                corner: corners
                    .iter()
                    .find(|c| c.rad >= a.ray.rad && c.rad <= b.ray.rad)
                    .copied(),
                jibaku_end_min_dx: a.min_dx.min(b.min_dx),
                jibaku_end_max_dx: a.max_dx.max(b.max_dx),
                jibaku_end_min_x: a.end_dx.min(b.end_dx),
                jibaku_end_max_x: a.end_dx.max(b.end_dx),
                jibaku_end_max_y: a.end_dy.max(b.end_dy),
                peak_dy_through_fall: a.peak_dy_through_fall.max(b.peak_dy_through_fall),
                max_sin: a.ray.sin.max(b.ray.sin),
                t_to_tvel_max,
                dy_to_tvel_max,
            }
        })
        .collect()
});

const REACH_DY_MIN: f64 = -6000.0;
const REACH_DY_MAX: f64 = 4000.0;
const REACH_DY_STEP: f64 = 25.0;
const REACH_DY_LEN: usize = ((REACH_DY_MAX - REACH_DY_MIN) / REACH_DY_STEP) as usize + 1;

/// The farthest any launch angle reaches sideways in open air while climbing the required height.
static OPEN_AIR_REACH_BY_DY: LazyLock<[f64; REACH_DY_LEN]> = LazyLock::new(|| {
    std::array::from_fn(|idx| {
        let dy_req = REACH_DY_MIN + idx as f64 * REACH_DY_STEP;
        let mut best = 0.0;
        for cell in UB_CELLS.iter() {
            if cell.peak_dy_through_fall < dy_req {
                continue;
            }
            let y_at_tvel = cell.jibaku_end_max_y + cell.dy_to_tvel_max;
            let frames = if y_at_tvel >= dy_req {
                cell.t_to_tvel_max + f64::ceil((y_at_tvel - dy_req) / TVEL_BASE) + 1.0
            } else {
                cell.t_to_tvel_max + 1.0
            };
            let reach = f64::max(-cell.jibaku_end_min_x, cell.jibaku_end_max_x)
                + frames * FALL_SPECIAL_CAP
                + 5.0;
            if reach > best {
                best = reach;
            }
        }
        best
    })
});

/// An upper bound on the sideways reach of a PK Thunder launched at `y_launch` that must get to
/// `target_y`.
pub(super) fn max_pkt2_open_air_horiz_reach(y_launch: f64, target_y: f64) -> f64 {
    let dy_req = target_y - y_launch;
    if dy_req >= REACH_DY_MAX {
        return 0.0;
    }
    if dy_req <= REACH_DY_MIN {
        let extra_frames = f64::ceil((REACH_DY_MIN - dy_req) / TVEL_BASE);
        return OPEN_AIR_REACH_BY_DY[0] + extra_frames * FALL_SPECIAL_CAP;
    }
    // Rounding the height down only lengthens the reach.
    let idx = f64::floor((dy_req - REACH_DY_MIN) / REACH_DY_STEP);
    OPEN_AIR_REACH_BY_DY[idx as usize]
}

// The double jumps' `TransN` tracks per frame at size 1.05, `dy` and forward `dz`:
// `1676_FTNessAnimJumpAerialF.c` and `1677_FTNessAnimJumpAerialB.c`.

pub(super) const DJ_F_DY: [f64; 74] = [
    10.6425, 11.7281, 12.6364, 13.3672, 13.9207, 14.2969, 14.4957, 15.1414, 16.4008, 17.7332,
    19.1383, 20.6163, 22.1672, 23.7909, 25.4875, 27.2569, 29.0992, 31.0144, 33.0024, 35.0632,
    37.1969, 39.4034, 41.6828, 44.0351, 46.4602, 48.9582, 51.529, 54.1726, 54.2166, 51.6498,
    49.1392, 46.6846, 44.2862, 41.944, 39.6579, 37.4279, 35.2541, 33.1364, 31.0748, 29.0694,
    27.1202, 25.227, 23.3901, 21.6092, 19.8845, 18.2159, 16.6035, 15.0472, 13.5471, 12.1031,
    10.7152, 9.3835, 8.1079, 6.8884, 5.7251, 4.618, 3.5669, 2.5721, 1.6333, 0.7507, 0.0518,
    -0.9008, -2.4532, -4.6055, -7.3577, -10.7097, -14.6615, -19.2133, -21.6932, -21.9188, -22.4703,
    -23.348, -24.5516, -26.0812,
];

pub(super) const DJ_F_DZ: [f64; 74] = [
    2.1189, 5.7187, 8.4599, 10.3423, 11.3661, 11.5313, 10.8377, 10.1406, 10.1498, 10.3652, 10.7866,
    11.4141, 12.2478, 13.2875, 14.5334, 14.379, 12.7475, 11.2068, 9.7568, 8.3976, 7.1292, 5.9515,
    4.8645, 3.8684, 2.963, 2.1483, 1.4244, 0.7913, 0.2489, -0.2027, -0.5636, -0.8337, -1.013,
    -1.1016, -1.2217, -1.4362, -1.6542, -1.8757, -2.1006, -2.3291, -2.5609, -2.7963, -3.0351,
    -3.2774, -3.5232, -3.7724, -4.0252, -4.2813, -4.541, -4.8041, -5.0708, -5.3408, -5.6144,
    -5.8914, -6.1719, -6.4559, -6.7433, -7.0342, -7.3286, -7.6265, -8.3642, -9.382, -10.1639,
    -10.7097, -11.0195, -11.0933, -10.9311, -10.5328, -9.8986, -9.0283, -7.922, -6.5797, -5.0014,
    -3.187,
];

pub(super) const DJ_B_DY: [f64; 74] = [
    -0.472, 1.1734, 2.7652, 4.3035, 5.7883, 7.2196, 8.5973, 9.9215, 11.1922, 12.4094, 13.5731,
    14.6832, 15.7398, 16.7429, 18.9345, 22.2288, 25.3408, 28.2706, 31.0181, 33.5833, 35.9663,
    38.167, 40.1854, 42.0215, 43.6754, 45.147, 46.4364, 46.7075, 46.1608, 45.7322, 45.4219,
    45.2297, 45.1557, 45.1998, 45.3622, 45.6428, 46.0415, 46.5584, 45.1357, 41.7776, 38.5438,
    35.4343, 32.4491, 29.5883, 26.8517, 24.2395, 21.7516, 19.3881, 17.1488, 15.0339, 13.0433,
    11.1771, 9.4351, 7.8175, 6.3242, 4.9552, 3.7106, 2.5902, 1.5942, 0.7225, -1.0926, -3.6612,
    -5.8206, -7.571, -8.9122, -9.8443, -10.3672, -10.481, -13.2356, -18.0094, -21.4418, -23.5328,
    -24.2824, -23.6906,
];

pub(super) const DJ_B_DZ: [f64; 74] = [
    5.0025, 4.3866, 3.4907, 2.3148, 0.859, -0.8768, -2.8926, -5.1882, -7.7639, -10.6195, -15.9947,
    -22.4816, -27.1367, -29.9602, -30.9519, -30.1119, -27.4402, -22.9367, -16.6016, -8.4346,
    -1.5725, 2.4013, 5.8316, 8.7184, 11.0615, 12.8612, 14.1172, 14.8297, 14.9987, 14.624, 13.7059,
    12.2441, 10.2388, 7.69, 5.9182, 5.3115, 4.7432, 4.2134, 3.7221, 3.2693, 2.8549, 2.4789, 2.1415,
    1.8425, 1.582, 1.3599, 1.1763, 1.0312, 0.9245, 0.8563, 0.8266, 0.8353, 0.8825, 0.9682, 1.0923,
    1.2549, 1.4559, 1.6954, 1.9734, 2.2899, 2.7156, 3.1624, 3.5152, 3.7741, 3.9389, 4.0098, 3.9867,
    3.8696, 3.6586, 3.3535, 2.9545, 2.4615, 1.8746, 1.1937,
];

/// PK Thunder steering as frames `[straight, turning, straight]`, to find a way onto the stage
/// quickly.
pub(super) const PKT1_FAST_TEMPLATES: [[usize; 3]; 12] = [
    [0, 32, 0],
    [0, 36, 0],
    [0, 38, 2],
    [0, 38, 4],
    [0, 38, 6],
    [0, 38, 8],
    [0, 38, 11],
    [0, 36, 13],
    [0, 36, 15],
    [0, 34, 17],
    [0, 30, 14],
    [4, 34, 8],
];

pub(super) const PKT1_FAST_SECONDARY: [[usize; 3]; 5] =
    [[0, 36, 0], [0, 38, 6], [0, 38, 11], [0, 36, 15], [4, 34, 8]];

/// A denser grid of the same, for the last pass.
pub(super) static PKT1_DENSE_TEMPLATES: LazyLock<Vec<[usize; 3]>> = LazyLock::new(|| {
    let mut out = Vec::new();
    for s0 in [0, 6] {
        for t1 in (26..=42).step_by(4) {
            for s2 in (0..=24).step_by(6) {
                out.push([s0, t1, s2]);
            }
        }
    }
    out
});
