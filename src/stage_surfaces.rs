//! Floors, ledges and distances for any stage with collision data. That is fixed collision only:
//! moving platforms are not in the data, so they are never a surface or a ledge here.
//!
//! Every function returns `None` for a stage without data. That includes, for all but the blast
//! zone, a stage whose floors all move.

use std::borrow::Cow;
use std::sync::OnceLock;

use crate::js::hypot;
use crate::stage_data::{stage_data, StageLine, StageLineKind};
use crate::stage_geometry::{stage_blast_zone, LedgePoint, LedgeSide, StageVertex, SurfaceKind};

// Vertex flags and material (mp/mpdef.h). A segment takes its first vertex's.
const PASS_FLAG: u16 = 0x4000;
const CLIFF_FLAG: u16 = 0x8000;
const MATERIAL_MASK: u16 = 0x00ff;
/// This material can't be grabbed at a floor's left end.
const NO_LEFT_GRAB_MATERIAL: u16 = 4;
/// Float32 rounding in recorded positions: a fighter at an edge reads just past it.
const X_ROUNDING: f64 = 0.001;
/// How far in from a floor's end the game still catches its ledge.
const CLIFF_CATCH_DEPTH: f64 = 800.0;

/// Something fighters can stand on.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StageSurface {
    pub kind: SurfaceKind,
    /// Left to right.
    pub points: Vec<StageVertex>,
}

/// A surface under a point.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SurfacePoint {
    pub surface: Cow<'static, StageSurface>,
    /// The surface's height at the queried x.
    pub y: f64,
}

/// A ledge and how far away it is.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LedgeDistance {
    pub ledge: LedgePoint,
    pub distance: f64,
}

/// One side of the blast zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum BlastZoneSide {
    Left,
    Right,
    Top,
    Bottom,
}

/// How far inside each boundary a point is; negative once past it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BlastZoneDistance {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub nearest: BlastZoneSide,
    /// The distance to `nearest`.
    pub distance: f64,
}

struct Floors {
    surfaces: Vec<StageSurface>,
    ledges: Vec<LedgePoint>,
}

/// A floor line split wherever it changes between solid and pass-through.
fn floor_surfaces(line: &StageLine) -> Vec<StageSurface> {
    let mut surfaces: Vec<StageSurface> = Vec::new();
    for segment in line.points.windows(2) {
        let [(x, y, flags), (next_x, next_y, _)] = [segment[0], segment[1]];
        let kind = if flags & PASS_FLAG != 0 {
            SurfaceKind::Platform
        } else {
            SurfaceKind::Ground
        };
        let next = StageVertex {
            x: next_x,
            y: next_y,
        };
        match surfaces.last_mut() {
            Some(surface) if surface.kind == kind => surface.points.push(next),
            _ => surfaces.push(StageSurface {
                kind,
                points: vec![StageVertex { x, y }, next],
            }),
        }
    }
    for surface in &mut surfaces {
        let points = &mut surface.points;
        if points[0].x > points[points.len() - 1].x {
            points.reverse();
        }
    }
    surfaces
}

/// The ledges at the two ends of a floor line, as the game's cliff catch finds them
/// (`mpProcessCheckTest{L,R}CliffCollision`): a fighter facing right catches the left end and one
/// facing left the right end, where the floor segment they cross near that end is flagged as a
/// cliff.
fn line_ledges(line: &StageLine) -> Vec<LedgePoint> {
    let (Some(&first), Some(&last)) = (line.points.first(), line.points.last()) else {
        return Vec::new();
    };
    let (left, right) = if first.0 < last.0 {
        (first, last)
    } else {
        (last, first)
    };
    let grabbable = |side| {
        line.points.windows(2).any(|segment| {
            let (x, _, flags) = segment[0];
            let next_x = segment[1].0;
            flags & CLIFF_FLAG != 0
                && match side {
                    LedgeSide::Left => {
                        flags & MATERIAL_MASK != NO_LEFT_GRAB_MATERIAL
                            && x.min(next_x) - left.0 < CLIFF_CATCH_DEPTH
                    }
                    LedgeSide::Right => right.0 - x.max(next_x) < CLIFF_CATCH_DEPTH,
                }
        })
    };
    [(LedgeSide::Left, left), (LedgeSide::Right, right)]
        .into_iter()
        .filter(|&(side, _)| grabbable(side))
        .map(|(side, (x, y, _))| LedgePoint { x, y, side })
        .collect()
}

fn build_floors(stage_id: u8) -> Option<Floors> {
    let data = stage_data(Some(stage_id))?;
    let lines: Vec<&StageLine> = data
        .lines
        .iter()
        .filter(|line| line.kind == StageLineKind::Floor)
        .collect();
    if lines.is_empty() {
        return None;
    }
    let [top, bottom, right, left] = data.blast_zone;
    Some(Floors {
        surfaces: lines.iter().flat_map(|l| floor_surfaces(l)).collect(),
        // Some floors run on past the blast zone, where nobody lives to grab them.
        ledges: lines
            .iter()
            .flat_map(|l| line_ledges(l))
            .filter(|l| l.x > left && l.x < right && l.y > bottom && l.y < top)
            .collect(),
    })
}

fn floors(stage_id: Option<u8>) -> Option<&'static Floors> {
    static CACHE: [OnceLock<Option<Floors>>; 256] = [const { OnceLock::new() }; 256];
    let id = stage_id?;
    CACHE[usize::from(id)]
        .get_or_init(|| build_floors(id))
        .as_ref()
}

/// Everything fighters can stand on.
#[must_use]
pub fn get_surfaces(stage_id: Option<u8>) -> Option<&'static [StageSurface]> {
    Some(&floors(stage_id)?.surfaces)
}

/// The ledges that can be grabbed.
#[must_use]
pub fn get_ledges(stage_id: Option<u8>) -> Option<&'static [LedgePoint]> {
    Some(&floors(stage_id)?.ledges)
}

fn height_at(surface: &StageSurface, x: f64, max_y: f64) -> Option<f64> {
    let mut height: Option<f64> = None;
    for segment in surface.points.windows(2) {
        let (a, b) = (segment[0], segment[1]);
        let left = a.x.min(b.x) - X_ROUNDING;
        let right = a.x.max(b.x) + X_ROUNDING;
        if x < left || x > right {
            continue;
        }
        let y = if a.x == b.x {
            a.y.max(b.y)
        } else {
            a.y + ((b.y - a.y) * (x - a.x)) / (b.x - a.x)
        };
        if y <= max_y && height.is_none_or(|h| y > h) {
            height = Some(y);
        }
    }
    height
}

/// The highest surface at or under a point: `Some(None)` if there is none, `None` for a stage
/// without data.
#[must_use]
pub fn surface_below(stage_id: Option<u8>, x: f64, y: f64) -> Option<Option<SurfacePoint>> {
    let mut below: Option<(&'static StageSurface, f64)> = None;
    for surface in get_surfaces(stage_id)? {
        if let Some(height) = height_at(surface, x, y) {
            if below.is_none_or(|(_, best)| height > best) {
                below = Some((surface, height));
            }
        }
    }
    Some(below.map(|(surface, y)| SurfacePoint {
        surface: Cow::Borrowed(surface),
        y,
    }))
}

/// The nearest ledge in a straight line: `Some(None)` on a stage with no ledges, `None` for a
/// stage without data.
#[must_use]
pub fn distance_to_ledge(stage_id: Option<u8>, x: f64, y: f64) -> Option<Option<LedgeDistance>> {
    let mut nearest: Option<LedgeDistance> = None;
    for &ledge in get_ledges(stage_id)? {
        let distance = hypot(x - ledge.x, y - ledge.y);
        if nearest.is_none_or(|n| distance < n.distance) {
            nearest = Some(LedgeDistance { ledge, distance });
        }
    }
    Some(nearest)
}

#[must_use]
pub fn distance_to_blast_zone(stage_id: Option<u8>, x: f64, y: f64) -> Option<BlastZoneDistance> {
    let zone = stage_blast_zone(stage_id)?;
    let left = x - zone.left_x;
    let right = zone.right_x - x;
    let top = zone.top_y - y;
    let bottom = y - zone.bottom_y;
    let mut nearest = (BlastZoneSide::Left, left);
    for side in [
        (BlastZoneSide::Right, right),
        (BlastZoneSide::Top, top),
        (BlastZoneSide::Bottom, bottom),
    ] {
        if side.1 < nearest.1 {
            nearest = side;
        }
    }
    Some(BlastZoneDistance {
        left,
        right,
        top,
        bottom,
        nearest: nearest.0,
        distance: nearest.1,
    })
}
