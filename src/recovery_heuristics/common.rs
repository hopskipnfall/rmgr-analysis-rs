//! Dream Land's geometry, the physics every fighter shares, and closed forms of it.

use std::sync::LazyLock;

use super::RecoveryVerdict;
use crate::js::{hypot, sign};

const DREAM_LAND_RIGHT_SLOPE: [Point; 5] = [
    Point::new(2318.0, 0.0),
    Point::new(2307.0, -124.0),
    Point::new(2290.0, -331.0),
    Point::new(2075.0, -834.0),
    Point::new(1972.0, -1072.0),
];
/// A simulated fighter below this height has died: Dream Land's bottom blast zone.
pub(super) const DEATH_Y: f64 = -3500.0;

pub(crate) const LEDGE_L_X: f64 = -2318.0;
pub(crate) const LEDGE_R_X: f64 = 2318.0;
pub(super) const CORNER_WINDOW: f64 = 800.0;

pub(super) const DREAM_LAND_HULL_TOP_HALF_X: f64 = DREAM_LAND_RIGHT_SLOPE[0].x;
const DREAM_LAND_HULL_BOTTOM_VERTEX: Point = DREAM_LAND_RIGHT_SLOPE[4];
const DREAM_LAND_HULL_BOTTOM_Y: f64 = DREAM_LAND_HULL_BOTTOM_VERTEX.y;
pub(super) const DREAM_LAND_HULL_BOTTOM_HALF_X: f64 = DREAM_LAND_HULL_BOTTOM_VERTEX.x;
pub(super) const HULL_SURFACE_EPS: f64 = 1e-3;

pub(super) const STICK_TOWARD: f64 = 80.0;
pub(super) const MAX_HELPLESS_FRAMES: u32 = 400;
/// Sticks tried for a whole helpless fall by the moves whose search has no drift direction.
pub(super) const HELPLESS_STICKS: [f64; 3] = [STICK_TOWARD, -STICK_TOWARD, 0.0];

#[derive(Debug, Clone, Copy)]
pub(super) struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// A fighter's position and velocity.
#[derive(Debug, Clone, Copy)]
pub(super) struct Motion {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
}

// The underside's collision geometry (`104_StagePupupuFile2.c`, `src/mp/mpprocess.c`).
//
// Every fighter's environmental collision box (ECB, `MPObjectColl`) is a diamond with vertices at
// (0, 0), (0, top) and (±width, center). `mpProcessRunLWallCollisionAdjNew` and its right-hand
// twin push `x` outside the Minkowski sum of the cliff wall with this diamond and leave `y` alone;
// `mpProcessRunCeilCollisionAdjNew` pushes `y` below `-1072 - top` and leaves `x` alone.

#[derive(Debug, Clone, Copy)]
pub(super) struct FighterEcb {
    pub top: f64,
    pub center: f64,
    pub width: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SurfaceKind {
    Ceil,
    Wall,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct UndersideEdge {
    pub a: Point,
    pub b: Point,
    /// Outward normal of the Minkowski boundary edge, for the incoming crossing test.
    pub gnx: f64,
    pub gny: f64,
    /// The game's own wall or ceiling normal, for the moves' angle rules.
    pub nx: f64,
    pub ny: f64,
    pub kind: SurfaceKind,
    /// 1 right, -1 left, 0 the ceiling.
    pub side: f64,
}

#[derive(Debug, Clone)]
pub(super) struct DreamLandEcbHull {
    pub ceil_y: f64,
    pub max_half_x: f64,
    pub right_vertices: [Point; 7],
    pub edges: Vec<UndersideEdge>,
}

pub(super) fn build_dream_land_ecb_hull(ecb: FighterEcb) -> DreamLandEcbHull {
    let pts = DREAM_LAND_RIGHT_SLOPE;
    let ceil_y = DREAM_LAND_HULL_BOTTOM_Y - ecb.top;
    let max_half_x = DREAM_LAND_HULL_TOP_HALF_X + ecb.width;

    let unit_normal = |a: Point, b: Point| {
        let edx = b.x - a.x;
        let edy = b.y - a.y;
        let len = hypot(edx, edy);
        (-edy / len, edx / len)
    };
    let slope_normals: [(f64, f64); 4] = std::array::from_fn(|i| unit_normal(pts[i], pts[i + 1]));

    // The right-hand boundary of the stage grown by the diamond. Every fighter is wide enough for
    // it to be this polyline from (2318, 0) down to (1972, -1072 - top).
    let grown = |p: Point| Point::new(p.x + ecb.width, p.y - ecb.center);
    let right_vertices = [
        pts[0],
        grown(pts[0]),
        grown(pts[1]),
        grown(pts[2]),
        grown(pts[3]),
        grown(pts[4]),
        Point::new(DREAM_LAND_HULL_BOTTOM_HALF_X, ceil_y),
    ];

    let mut edges = vec![UndersideEdge {
        a: Point::new(-DREAM_LAND_HULL_BOTTOM_HALF_X, ceil_y),
        b: Point::new(DREAM_LAND_HULL_BOTTOM_HALF_X, ceil_y),
        gnx: 0.0,
        gny: -1.0,
        nx: 0.0,
        ny: -1.0,
        kind: SurfaceKind::Ceil,
        side: 0.0,
    }];
    for (i, pair) in right_vertices.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let (gnx, gny) = unit_normal(a, b);
        // The upper corner flank uses the top cliff normal, the lower one the bottom one.
        let (nx, ny) = slope_normals[i.saturating_sub(1).min(slope_normals.len() - 1)];
        edges.push(UndersideEdge {
            a,
            b,
            gnx,
            gny,
            nx,
            ny,
            kind: SurfaceKind::Wall,
            side: 1.0,
        });
        edges.push(UndersideEdge {
            a: Point::new(-a.x, a.y),
            b: Point::new(-b.x, b.y),
            gnx: -gnx,
            gny,
            nx: -nx,
            ny,
            kind: SurfaceKind::Wall,
            side: -1.0,
        });
    }

    DreamLandEcbHull {
        ceil_y,
        max_half_x,
        right_vertices,
        edges,
    }
}

const fn hull(top: f64, center: f64, width: f64) -> FighterEcb {
    FighterEcb { top, center, width }
}

macro_rules! hulls {
    ($($(#[$attr:meta])* $name:ident = ($top:expr, $center:expr, $width:expr);)*) => {$(
        $(#[$attr])*
        pub(super) static $name: LazyLock<DreamLandEcbHull> =
            LazyLock::new(|| build_dream_land_ecb_hull(hull($top, $center, $width)));
    )*};
}

// The fighters' `map_coll`, from the decomp's `*Main.c` (the same in both regions).
hulls! {
    /// Fox, Link, Falcon.
    HULL_MEDIUM = (400.0, 250.0, 150.0);
    /// Donkey Kong, Samus.
    HULL_HEAVY = (500.0, 250.0, 150.0);
    HULL_YOSHI = (400.0, 250.0, 210.0);
    HULL_PIKACHU = (300.0, 150.0, 140.0);
    /// Kirby, Jigglypuff.
    HULL_PUFFBALL = (230.0, 160.0, 130.0);
    HULL_MARIO = (320.0, 190.0, 150.0);
    HULL_LUIGI = (370.0, 250.0, 150.0);
    HULL_NESS = (250.0, 140.0, 115.0);
    /// The head of PK Thunder.
    HULL_NESS_PKT1 = (100.0, 0.0, 100.0);
}

pub(super) fn dream_land_ecb_half_width_at_y(y: f64, hull: &DreamLandEcbHull) -> f64 {
    let pts = &hull.right_vertices;
    if y >= pts[0].y {
        return pts[0].x;
    }
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if y <= a.y && y >= b.y {
            let t = (a.y - y) / (a.y - b.y);
            return a.x + t * (b.x - a.x);
        }
    }
    DREAM_LAND_HULL_BOTTOM_HALF_X
}

pub(super) fn is_inside_dream_land_ecb_hull(x: f64, y: f64, hull: &DreamLandEcbHull) -> bool {
    y < 0.0 && y > hull.ceil_y && x.abs() < dream_land_ecb_half_width_at_y(y, hull)
}

#[derive(Debug, Clone, Copy)]
pub(super) struct UndersideCollision {
    pub collided: bool,
    pub x: f64,
    pub y: f64,
    pub nx: f64,
    pub ny: f64,
    pub kind: Option<SurfaceKind>,
}

/// Resolves one frame's step against the stage's underside, grown by the fighter's ECB: the
/// resolved position, and the surface's normal for the moves' angle rules.
pub(super) fn resolve_dream_land_underside_collision(
    prev_x: f64,
    prev_y: f64,
    x: f64,
    y: f64,
    hull: &DreamLandEcbHull,
) -> UndersideCollision {
    let mut out = UndersideCollision {
        collided: false,
        x,
        y,
        nx: 0.0,
        ny: 0.0,
        kind: None,
    };

    if prev_y >= 0.0 && y >= 0.0 {
        return out;
    }
    if prev_y <= hull.ceil_y && y <= hull.ceil_y {
        return out;
    }
    if (prev_x <= -hull.max_half_x && x <= -hull.max_half_x)
        || (prev_x >= hull.max_half_x && x >= hull.max_half_x)
    {
        return out;
    }

    let dx = x - prev_x;
    let dy = y - prev_y;
    let mut best_t = 2.0;
    let mut hit_edge = None;
    for e in &hull.edges {
        // Only edges being moved into.
        if dx * e.gnx + dy * e.gny >= 0.0 {
            continue;
        }
        let edx = e.b.x - e.a.x;
        let edy = e.b.y - e.a.y;
        let denom = dx * edy - dy * edx;
        if denom.abs() < 1e-9 {
            continue;
        }
        let rx = e.a.x - prev_x;
        let ry = e.a.y - prev_y;
        let t = (rx * edy - ry * edx) / denom;
        let u = (rx * dy - ry * dx) / denom;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) && t < best_t {
            best_t = t;
            hit_edge = Some(e);
        }
    }

    if let Some(edge) = hit_edge {
        out.collided = true;
        out.nx = edge.nx;
        out.ny = edge.ny;
        out.kind = Some(edge.kind);
        if edge.kind == SurfaceKind::Ceil {
            out.y = hull.ceil_y - HULL_SURFACE_EPS;
        } else {
            let s = edge.side;
            if y >= 0.0 {
                out.x = s * (DREAM_LAND_HULL_TOP_HALF_X + HULL_SURFACE_EPS);
            } else if y > hull.ceil_y {
                out.x = s * (dream_land_ecb_half_width_at_y(y, hull) + HULL_SURFACE_EPS);
            } else if x * s < DREAM_LAND_HULL_BOTTOM_HALF_X {
                out.x = s * (DREAM_LAND_HULL_BOTTOM_HALF_X + HULL_SURFACE_EPS);
            }
        }
        return out;
    }

    // The step started or landed inside without crossing an edge, as from a frame right on the
    // boundary: push out to the nearest surface.
    if is_inside_dream_land_ecb_hull(x, y, hull) {
        let half_w = dream_land_ecb_half_width_at_y(y, hull);
        let side_sign = if x < 0.0 { -1.0 } else { 1.0 };
        let dist_wall = half_w - x.abs();
        let dist_ceil = y - hull.ceil_y;
        out.collided = true;
        if dist_ceil <= dist_wall && x.abs() <= DREAM_LAND_HULL_BOTTOM_HALF_X {
            out.y = hull.ceil_y - HULL_SURFACE_EPS;
            out.ny = -1.0;
            out.kind = Some(SurfaceKind::Ceil);
        } else {
            out.x = side_sign * (half_w + HULL_SURFACE_EPS);
            out.nx = side_sign;
            out.kind = Some(SurfaceKind::Wall);
        }
    } else if prev_y < 0.0
        && y >= 0.0
        && is_inside_dream_land_ecb_hull(prev_x, prev_y, hull)
        && x.abs() < DREAM_LAND_HULL_TOP_HALF_X
    {
        let side_sign = if prev_x < 0.0 { -1.0 } else { 1.0 };
        out.collided = true;
        out.x = side_sign * (DREAM_LAND_HULL_TOP_HALF_X + HULL_SURFACE_EPS);
        out.nx = side_sign;
        out.kind = Some(SurfaceKind::Wall);
    }
    out
}

/// What a trajectory reached. `Both` satisfies the ledge and the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Ledge,
    Stage,
    Both,
}

impl Outcome {
    pub fn reaches_ledge(self) -> bool {
        matches!(self, Self::Ledge | Self::Both)
    }

    pub fn reaches_stage(self) -> bool {
        matches!(self, Self::Stage | Self::Both)
    }
}

pub(super) fn apply_gravity(mut vy: f64, gravity: f64, tvel: f64) -> f64 {
    vy -= gravity;
    if vy < -tvel {
        vy = -tvel;
    }
    vy
}

pub(super) fn clamp_air_vel_x(vx: f64, stick_x: f64, accel: f64, speed_max: f64) -> f64 {
    let target = (stick_x / 80.0) * speed_max;
    if vx < target {
        (vx + accel * stick_x.abs()).min(target)
    } else if vx > target {
        (vx - accel * stick_x.abs()).max(target)
    } else {
        vx
    }
}

pub(super) fn clamp_magnitude(vx: f64, max_speed: f64) -> f64 {
    if vx > max_speed {
        max_speed
    } else if vx < -max_speed {
        -max_speed
    } else {
        vx
    }
}

pub(super) fn apply_friction(vx: f64, friction: f64) -> f64 {
    if vx > 0.0 {
        (vx - friction).max(0.0)
    } else if vx < 0.0 {
        (vx + friction).min(0.0)
    } else {
        vx
    }
}

/// `ftPhysicsClampAirVelXStickRange` followed by friction, the drift of the helpless fall and of
/// the moves that call it directly (Falcon Dive, Final Cutter): adds to the speed and clamps,
/// rather than approaching a target.
pub(super) fn clamp_air_vel_x_stick_range(
    mut vx: f64,
    stick_x: f64,
    accel: f64,
    cap: f64,
    friction: f64,
) -> f64 {
    if stick_x.abs() >= 8.0 {
        vx = clamp_magnitude(vx + stick_x * accel, cap);
    }
    apply_friction(vx, friction)
}

/// Where a step crosses y = 0 descending, which is what the game's ledge catch requires.
pub(super) fn descending_crossing_x(prev_x: f64, prev_y: f64, x: f64, y: f64) -> Option<f64> {
    if !(y < prev_y && prev_y >= 0.0 && 0.0 >= y) {
        return None;
    }
    let t = prev_y / (prev_y - y);
    Some(prev_x + t * (x - prev_x))
}

fn is_over_stage(x: f64) -> bool {
    (LEDGE_L_X..=LEDGE_R_X).contains(&x)
}

/// Whether the step lands on the floor, or passes over it while still above it: a player there
/// could stop drifting and fall straight down onto it.
pub(super) fn check_lands_on_main_floor(prev_x: f64, prev_y: f64, x: f64, y: f64) -> bool {
    if descending_crossing_x(prev_x, prev_y, x, y).is_some_and(is_over_stage) {
        return true;
    }
    prev_y > 0.0
        && y > 0.0
        && !prev_x.is_nan()
        && !x.is_nan()
        && prev_x.max(x) >= LEDGE_L_X
        && prev_x.min(x) <= LEDGE_R_X
}

/// Whether a probe crossing y = 0 at `cross_x` catches the corner it faces (`lr` 1 is the left).
fn catches_corner(cross_x: f64, lr: f64) -> bool {
    let from_corner = if lr == 1.0 {
        cross_x - LEDGE_L_X
    } else {
        LEDGE_R_X - cross_x
    };
    is_over_stage(cross_x) && from_corner < CORNER_WINDOW
}

/// The game's ledge catch: a probe offset from the fighter by (±cliffcatch x, cliffcatch y),
/// swept between frames, crosses y = 0 descending near the corner.
pub(super) fn check_ledge_grab_probe_only(
    prev_x: f64,
    prev_y: f64,
    x: f64,
    y: f64,
    cliffcatch_x: f64,
    cliffcatch_y: f64,
) -> bool {
    [1.0, -1.0].into_iter().any(|lr| {
        descending_crossing_x(
            prev_x + lr * cliffcatch_x,
            prev_y + cliffcatch_y,
            x + lr * cliffcatch_x,
            y + cliffcatch_y,
        )
        .is_some_and(|cross_x| catches_corner(cross_x, lr))
    })
}

/// What one frame's step reaches. Whoever can land on the stage could grab the ledge instead, so
/// this never gives a bare [`Outcome::Stage`].
pub(super) fn outcome_this_frame(
    prev_x: f64,
    prev_y: f64,
    x: f64,
    y: f64,
    cliffcatch_x: f64,
    cliffcatch_y: f64,
) -> Option<Outcome> {
    if check_lands_on_main_floor(prev_x, prev_y, x, y) {
        Some(Outcome::Both)
    } else if check_ledge_grab_probe_only(prev_x, prev_y, x, y, cliffcatch_x, cliffcatch_y) {
        Some(Outcome::Ledge)
    } else {
        None
    }
}

/// Moves `m` by one frame's `dy` and its `vx` against the underside, returning what `check`
/// finds in the step from the previous position. A step from above the stage is checked before it
/// is resolved.
pub(super) fn step_frame<T>(
    m: &mut Motion,
    dy: f64,
    hull: &DreamLandEcbHull,
    check: impl FnOnce(f64, f64, f64, f64) -> Option<T>,
) -> Option<T> {
    let (prev_x, prev_y) = (m.x, m.y);
    m.x += m.vx;
    m.y += dy;
    let collide = |m: &mut Motion| {
        let coll = resolve_dream_land_underside_collision(prev_x, prev_y, m.x, m.y, hull);
        if coll.collided {
            m.x = coll.x;
            m.y = coll.y;
        }
    };
    if prev_y < 0.0 {
        collide(m);
    }
    let found = check(prev_x, prev_y, m.x, m.y);
    if found.is_none() && prev_y >= 0.0 {
        collide(m);
    }
    found
}

// Closed forms of the frame-by-frame physics. Within a phase of constant gravity and drift, both
// velocities ramp linearly to a cap and stay there, so positions are O(1) for any frame and the
// frame crossing a height is a binary search.

/// The first frame whose speed is exactly `-tvel`, or 0 if it starts that way.
pub(super) fn gravity_hit_frame(vy0: f64, gravity: f64, tvel: f64) -> i64 {
    if vy0 <= -tvel {
        return 0;
    }
    (((vy0 + tvel) / gravity - 1e-9).ceil() as i64).max(1)
}

/// `vy` after `k` frames of [`apply_gravity`]. `n_hit` saves recomputing [`gravity_hit_frame`].
pub(super) fn vy_at_frame(vy0: f64, gravity: f64, tvel: f64, k: i64, n_hit: Option<i64>) -> f64 {
    if k <= 0 {
        return vy0;
    }
    let n = n_hit.unwrap_or_else(|| gravity_hit_frame(vy0, gravity, tvel));
    if n != 0 && k < n {
        vy0 - gravity * k as f64
    } else {
        -tvel
    }
}

/// `y` after `k` frames, the speed being updated before it is added.
pub(super) fn y_at_frame(
    y0: f64,
    vy0: f64,
    gravity: f64,
    tvel: f64,
    k: i64,
    n_hit: Option<i64>,
) -> f64 {
    if k <= 0 {
        return y0;
    }
    let n = n_hit.unwrap_or_else(|| gravity_hit_frame(vy0, gravity, tvel));
    let kf = k as f64;
    if n == 0 {
        return y0 + kf * -tvel;
    }
    if k < n {
        return y0 + kf * vy0 - (gravity * kf * (kf + 1.0)) / 2.0;
    }
    let nf = n as f64;
    let y_at_prehit = y0 + (nf - 1.0) * vy0 - (gravity * (nf - 1.0) * nf) / 2.0;
    y_at_prehit + (kf - nf + 1.0) * -tvel
}

/// The first frame whose `vx` is exactly `target`.
pub(super) fn drift_reach_frame(vx0: f64, target: f64, step: f64) -> i64 {
    let delta = target - vx0;
    ((delta.abs() / step - 1e-9).ceil() as i64).max(1)
}

/// `vx` after `k` frames of [`clamp_air_vel_x`] toward `target` by `step` a frame, or of
/// [`apply_friction`] with `target` 0.
pub(super) fn vx_at_frame(vx0: f64, target: f64, step: f64, k: i64) -> f64 {
    if k <= 0 {
        return vx0;
    }
    let delta = target - vx0;
    // Without acceleration the speed never moves toward the target.
    if step <= 0.0 || delta == 0.0 {
        return vx0;
    }
    if k < drift_reach_frame(vx0, target, step) {
        let direction = if delta > 0.0 { 1.0 } else { -1.0 };
        vx0 + direction * step * k as f64
    } else {
        target
    }
}

/// `x` after `k` frames, in the order of [`y_at_frame`].
pub(super) fn x_at_frame(x0: f64, vx0: f64, target: f64, step: f64, k: i64) -> f64 {
    if k <= 0 {
        return x0;
    }
    let delta = target - vx0;
    let kf = k as f64;
    if step <= 0.0 || delta == 0.0 {
        return x0 + kf * vx0;
    }
    let n = drift_reach_frame(vx0, target, step);
    let direction = if delta > 0.0 { 1.0 } else { -1.0 };
    if k < n {
        return x0 + kf * vx0 + (direction * step * kf * (kf + 1.0)) / 2.0;
    }
    let nf = n as f64;
    let x_at_prereach = x0 + (nf - 1.0) * vx0 + (direction * step * (nf - 1.0) * nf) / 2.0;
    x_at_prereach + (kf - nf + 1.0) * target
}

/// The last frame of the rise: the frame of the peak within `[0, n_max]`.
fn peak_frame(vy0: f64, gravity: f64, n_max: i64, y: impl Fn(i64) -> f64) -> i64 {
    let lo = ((vy0 / gravity).floor() as i64).min(n_max).max(0);
    let hi = (lo + 1).min(n_max).max(0);
    if y(hi) > y(lo) {
        hi
    } else {
        lo
    }
}

/// The first frame in `[0, n_max]` at or above y = 0, for a phase that starts below the stage and
/// rises past it.
pub(super) fn first_ascending_crossing_frame(
    y0: f64,
    vy0: f64,
    gravity: f64,
    tvel: f64,
    n_max: i64,
    n_hit: Option<i64>,
) -> Option<i64> {
    if y0 >= 0.0 {
        return Some(0);
    }
    if vy0 <= 0.0 {
        return None;
    }

    let n = n_hit.unwrap_or_else(|| gravity_hit_frame(vy0, gravity, tvel));
    let y = |k: i64| y_at_frame(y0, vy0, gravity, tvel, k, Some(n));
    let peak = peak_frame(vy0, gravity, n_max, y);
    if y(peak) < 0.0 {
        return None;
    }

    let (mut lo, mut hi) = (0, peak);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if y(mid) >= 0.0 {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Some(lo)
}

/// Whether `x` is ever over the stage in frames `[k_start, k_end]`.
pub(super) fn x_range_overlaps_stage_within_frames(
    x0: f64,
    vx0: f64,
    drift_target: f64,
    drift_step: f64,
    k_start: i64,
    k_end: i64,
) -> bool {
    if k_end < k_start {
        return false;
    }
    let x_at = |k| x_at_frame(x0, vx0, drift_target, drift_step, k);
    let x_start = x_at(k_start);
    let x_end = x_at(k_end);
    let mut lo = x_start.min(x_end);
    let mut hi = x_start.max(x_end);
    let delta = drift_target - vx0;
    // A drift against the initial speed turns around once, between the ends.
    if drift_step > 0.0 && delta != 0.0 && vx0 != 0.0 && sign(vx0) != sign(drift_target) {
        let direction = if delta > 0.0 { 1.0 } else { -1.0 };
        let n = drift_reach_frame(vx0, drift_target, drift_step);
        let k_zero = -vx0 / (direction * drift_step);
        if k_zero > k_start as f64 && k_zero < n.min(k_end) as f64 {
            // Only whole frames: the closed form is off between them.
            for candidate in [k_zero.floor(), k_zero.ceil()] {
                let x_turn = x_at((candidate as i64).min(k_end).max(k_start));
                lo = lo.min(x_turn);
                hi = hi.max(x_turn);
            }
        }
    }
    hi >= LEDGE_L_X && lo <= LEDGE_R_X
}

/// The first `k` in `[1, n_max]` where `y` descends to `target`. A `target` of
/// `-cliffcatch_y` gives the ledge probe's crossing.
pub(super) fn first_crossing_frame(
    y0: f64,
    vy0: f64,
    gravity: f64,
    tvel: f64,
    target: f64,
    n_max: i64,
    n_hit: Option<i64>,
) -> Option<i64> {
    let n = n_hit.unwrap_or_else(|| gravity_hit_frame(vy0, gravity, tvel));
    let nf = n as f64;
    let y_at_prehit = y0 + (nf - 1.0) * vy0 - gravity * (nf - 1.0) * nf * 0.5;
    // Height above the target.
    let y = |k: i64| {
        let kf = k as f64;
        if n == 0 {
            y0 + kf * -tvel - target
        } else if k < n {
            y0 + kf * vy0 - gravity * kf * (kf + 1.0) * 0.5 - target
        } else {
            y_at_prehit + (kf - nf + 1.0) * -tvel - target
        }
    };

    let peak = if vy0 <= 0.0 {
        0
    } else {
        peak_frame(vy0, gravity, n_max, y)
    };
    let search_start = peak.max(1);
    if search_start > n_max || y(n_max) > 0.0 {
        return None;
    }

    // Landing exactly on the target counts, as in `descending_crossing_x`.
    let (mut lo, mut hi) = (search_start, n_max);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if y(mid) <= 0.0 {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let found = lo;
    if found > search_start {
        return Some(found);
    }
    // At the start of the range the frame before must be at or above the target, and the step a
    // real descent: a peak where the speed is exactly zero is flat.
    if y(found - 1) < 0.0 {
        return None;
    }
    if y(found) < y(found - 1) {
        return Some(found);
    }
    (found < n_max).then_some(found + 1)
}

/// A phase of constant gravity and drift.
#[derive(Debug, Clone, Copy)]
pub(super) struct Phase {
    pub gravity: f64,
    pub tvel: f64,
    pub drift_target: f64,
    pub drift_step: f64,
    pub cliffcatch_x: f64,
    pub cliffcatch_y: f64,
    pub n_max: i64,
    /// Usually [`DEATH_Y`].
    pub death_y: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PhaseResult {
    pub outcome: Option<Outcome>,
    /// The motion at frame `n_max`, to chain the next phase. Only without an outcome.
    pub end_state: Option<Motion>,
    /// Without an outcome, the trajectory drops below `death_y`: stop chaining.
    pub died: bool,
}

/// [`outcome_this_frame`] over every frame of a phase, without stepping through them.
pub(super) fn evaluate_phase(start: Motion, phase: &Phase) -> PhaseResult {
    let Motion {
        x: x0,
        y: y0,
        vx: vx0,
        vy: vy0,
    } = start;
    let Phase {
        gravity,
        tvel,
        drift_target,
        drift_step,
        cliffcatch_x,
        cliffcatch_y,
        n_max,
        death_y,
    } = *phase;
    let ended = |outcome, died| PhaseResult {
        outcome,
        end_state: None,
        died,
    };
    if y0 < death_y {
        return ended(None, true);
    }

    let n_hit = gravity_hit_frame(vy0, gravity, tvel);
    let x_at = |k| x_at_frame(x0, vx0, drift_target, drift_step, k);
    let y_at = |k| y_at_frame(y0, vy0, gravity, tvel, k, Some(n_hit));
    let crossing =
        |from, target| first_crossing_frame(from, vy0, gravity, tvel, target, n_max, Some(n_hit));

    let stage_k = crossing(y0, 0.0);
    if let Some(k) = stage_k {
        let cross_x = descending_crossing_x(x_at(k - 1), y_at(k - 1), x_at(k), y_at(k));
        if cross_x.is_some_and(is_over_stage) {
            return ended(Some(Outcome::Both), false);
        }
    }
    // Passing over the stage while above it counts too. Only steps with both ends above the stage
    // do, so the frame where the rise crosses it needs another one after it.
    if let Some(ascend_k) =
        first_ascending_crossing_frame(y0, vy0, gravity, tvel, n_max, Some(n_hit))
    {
        let k_end = stage_k.map_or(n_max, |k| k - 1);
        if ascend_k < k_end
            && x_range_overlaps_stage_within_frames(
                x0,
                vx0,
                drift_target,
                drift_step,
                ascend_k,
                k_end,
            )
        {
            return ended(Some(Outcome::Both), false);
        }
    }

    if let Some(k) = crossing(y0 + cliffcatch_y, 0.0) {
        let prev_y = y_at(k - 1) + cliffcatch_y;
        let y = y_at(k) + cliffcatch_y;
        for lr in [1.0, -1.0] {
            let prev_x = x_at(k - 1) + lr * cliffcatch_x;
            let x = x_at(k) + lr * cliffcatch_x;
            if descending_crossing_x(prev_x, prev_y, x, y)
                .is_some_and(|cross_x| catches_corner(cross_x, lr))
            {
                return ended(Some(Outcome::Ledge), false);
            }
        }
    }

    PhaseResult {
        outcome: None,
        end_state: Some(Motion {
            x: x_at(n_max),
            y: y_at(n_max),
            vx: vx_at_frame(vx0, drift_target, drift_step, n_max),
            vy: vy_at_frame(vy0, gravity, tvel, n_max, Some(n_hit)),
        }),
        died: crossing(y0, death_y).is_some(),
    }
}

/// What the whole search found.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct RecoveryOutcomes {
    pub can_reach_ledge: bool,
    pub can_reach_stage: bool,
}

impl RecoveryOutcomes {
    pub fn record(&mut self, outcome: Option<Outcome>) {
        if let Some(outcome) = outcome {
            self.can_reach_ledge |= outcome.reaches_ledge();
            self.can_reach_stage |= outcome.reaches_stage();
        }
    }
}

/// Characters cannot grab the ledge facing away from the stage.
pub(super) fn facing_toward_stage(x: f64, facing_direction: i32) -> bool {
    if x <= 0.0 {
        facing_direction == 1
    } else {
        facing_direction == -1
    }
}

pub(super) fn to_recovery_verdict(outcomes: RecoveryOutcomes) -> RecoveryVerdict {
    if outcomes.can_reach_stage {
        RecoveryVerdict::ReachesStage
    } else if outcomes.can_reach_ledge {
        RecoveryVerdict::DeadIfLedgeOccupied
    } else {
        RecoveryVerdict::Dead
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};

    use serde_json::{json, Value};

    use super::*;

    fn outcome_json(outcome: Option<Outcome>) -> Value {
        match outcome {
            Some(Outcome::Ledge) => json!("ledge"),
            Some(Outcome::Stage) => json!("stage"),
            Some(Outcome::Both) => json!("both"),
            None => Value::Null,
        }
    }

    fn close(expected: &Value, actual: &Value) -> bool {
        match (expected, actual) {
            (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
                (Some(a), Some(b)) => (a - b).abs() <= 1e-11 * a.abs().max(1.0),
                _ => false,
            },
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| close(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| close(a, b)))
            }
            _ => expected == actual,
        }
    }

    fn run(name: &str, a: &[f64]) -> Option<Value> {
        let k = |i: usize| a[i] as i64;
        Some(match name {
            "applyGravity" => json!(apply_gravity(a[0], a[1], a[2])),
            "applyFriction" => json!(apply_friction(a[0], a[1])),
            "clampAirVelX" => json!(clamp_air_vel_x(a[0], a[1], a[2], a[3])),
            "vyAtFrame" => json!(vy_at_frame(a[0], a[1], a[2], k(3), None)),
            "yAtFrame" => json!(y_at_frame(a[0], a[1], a[2], a[3], k(4), None)),
            "vxAtFrame" => json!(vx_at_frame(a[0], a[1], a[2], k(3))),
            "xAtFrame" => json!(x_at_frame(a[0], a[1], a[2], a[3], k(4))),
            "firstCrossingFrame" => {
                json!(first_crossing_frame(
                    a[0],
                    a[1],
                    a[2],
                    a[3],
                    a[4],
                    k(5),
                    None
                ))
            }
            "outcomeThisFrame" => {
                outcome_json(outcome_this_frame(a[0], a[1], a[2], a[3], a[4], a[5]))
            }
            "evaluatePhase" => {
                let start = Motion {
                    x: a[0],
                    y: a[1],
                    vx: a[2],
                    vy: a[3],
                };
                let phase = Phase {
                    gravity: a[4],
                    tvel: a[5],
                    drift_target: a[6],
                    drift_step: a[7],
                    cliffcatch_x: a[8],
                    cliffcatch_y: a[9],
                    n_max: k(10),
                    death_y: DEATH_Y,
                };
                let result = evaluate_phase(start, &phase);
                json!({
                    "outcome": outcome_json(result.outcome),
                    "endState": result.end_state.map(|m| [m.x, m.y, m.vx, m.vy]),
                    "died": result.died,
                })
            }
            _ => return None,
        })
    }

    #[test]
    fn matches_the_recorded_primitives() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/cases/recoveryHeuristics.jsonl.gz"
        );
        let file = std::fs::File::open(path).expect("case file");
        let mut checked = std::collections::BTreeMap::<String, usize>::new();
        for line in BufReader::new(flate2::read::GzDecoder::new(file)).lines() {
            let line: Value = serde_json::from_str(&line.expect("line")).expect("JSON");
            let (Some(name), Some(args)) = (line["fn"].as_str(), line["args"].as_array()) else {
                continue;
            };
            let numbers: Vec<f64> = args.iter().filter_map(Value::as_f64).collect();
            if numbers.len() != args.len() {
                continue;
            }
            if let Some(actual) = run(name, &numbers) {
                assert!(
                    close(&line["result"], &actual),
                    "{name}({numbers:?}): expected {}, got {actual}",
                    line["result"]
                );
                *checked.entry(name.to_owned()).or_default() += 1;
            }
        }
        println!("{checked:?}");
        assert_eq!(checked.len(), 10);
    }
}
