//! Platforms, ledges and boundaries of the stages with Dream Land's layout, and every stage's
//! blast zone.
//!
//! Smash Remix stages laid out exactly like Dream Land ([`has_dream_land_layout`]) share these
//! values, and its omega stages ([`has_dream_land_ground`]) all of them but the three platforms.
//! The other stages are drawn from their collision data instead.

use std::borrow::Cow;

use rmgr::StageId;

use crate::stage_data::stage_data;

/// Whether a surface can be dropped through (a platform) or not (ground).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum SurfaceKind {
    Ground,
    Platform,
}

/// A flat surface.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct PlatformSpec {
    pub left_x: f64,
    pub right_x: f64,
    pub y: f64,
    pub kind: SurfaceKind,
}

pub const DREAM_LAND_STAGE_ID: u8 = StageId::DREAM_LAND;

/// Smash Remix stages whose fixed collision and blast zone equal Dream Land's.
const fn is_dream_land_layout_copy(stage_id: u8) -> bool {
    matches!(
        stage_id,
        0x37 // Fray's Stage
        | 0x3f // Mute City DL
        | 0x41 // Mushroom Kingdom DL
        | 0x50 // Battlefield DL
        | 0x67 // Hyrule Castle DL
        | 0x69 // Congo Jungle DL
        | 0x6b // Peach's Castle DL
        | 0x6e // Fray's Stage - Night
        | 0x73 // Yoshi's Island DL
        | 0x74 // Planet Zebes DL
        | 0x8f // Final Destination DL
        | 0x92 // Duel Zone DL
        | 0x93 // Cool Cool Mountain DL
        | 0x94 // Meta Crystal DL
        | 0xa9 // Winter Dream Land
        | 0xb5 // Deku Tree DL
        | 0xb6 // Crateria DL
        | 0xc8 // Dream Land Beta DL
    )
}

/// Smash Remix omega stages with Dream Land's ground, hull, ledges, blast zone and camera bounds,
/// and no platforms. Sector Z Omega (0x75) is higher up.
const fn is_dream_land_omega(stage_id: u8) -> bool {
    matches!(
        stage_id,
        0x42 // Mushroom Kingdom Omega
        | 0x68 // Hyrule Castle Omega
        | 0x6a // Congo Jungle Omega
        | 0x6c // Peach's Castle Omega
        | 0x76 // Saffron City Omega
        | 0x77 // Yoshi's Island Omega
        | 0x78 // Dream Land Omega
        | 0x79 // Planet Zebes Omega
    )
}

/// True for Dream Land and the stages laid out exactly like it, platforms included.
#[must_use]
pub fn has_dream_land_layout(stage_id: Option<u8>) -> bool {
    stage_id.is_some_and(|id| id == DREAM_LAND_STAGE_ID || is_dream_land_layout_copy(id))
}

/// True where Dream Land's ground, ledges and blast zone apply: the stages of
/// [`has_dream_land_layout`], and the omega stages, which have no platforms.
#[must_use]
pub fn has_dream_land_ground(stage_id: Option<u8>) -> bool {
    has_dream_land_layout(stage_id) || stage_id.is_some_and(is_dream_land_omega)
}

const fn surface(left_x: f64, right_x: f64, y: f64, kind: SurfaceKind) -> PlatformSpec {
    PlatformSpec {
        left_x,
        right_x,
        y,
        kind,
    }
}

const GROUND: PlatformSpec = surface(-2318.0, 2318.0, 0.0, SurfaceKind::Ground);
const LEFT_PLATFORM: PlatformSpec = surface(-1841.0, -951.0, 904.0, SurfaceKind::Platform);
const RIGHT_PLATFORM: PlatformSpec = surface(951.0, 1892.0, 907.0, SurfaceKind::Platform);
const TOP_PLATFORM: PlatformSpec = surface(-570.0, 570.0, 1542.0, SurfaceKind::Platform);

static DREAM_LAND_PLATFORMS: [PlatformSpec; 4] =
    [GROUND, LEFT_PLATFORM, RIGHT_PLATFORM, TOP_PLATFORM];
static DREAM_LAND_OMEGA_SURFACES: [PlatformSpec; 1] = [GROUND];

/// Ground-to-side-platform vertical gap, the average of the two sides. Calibrates player marker
/// sizes to character height.
pub const DREAM_LAND_SIDE_PLATFORM_GAP: f64 = (LEFT_PLATFORM.y + RIGHT_PLATFORM.y) / 2.0 - GROUND.y;

/// The ground and platforms of a stage with Dream Land's ground.
#[must_use]
pub fn stage_geometry(stage_id: Option<u8>) -> Option<&'static [PlatformSpec]> {
    if has_dream_land_layout(stage_id) {
        return Some(&DREAM_LAND_PLATFORMS);
    }
    has_dream_land_ground(stage_id).then_some(&DREAM_LAND_OMEGA_SURFACES[..])
}

/// Which end of the stage a ledge is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum LedgeSide {
    Left,
    Right,
}

/// A grabbable ledge.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LedgePoint {
    pub x: f64,
    pub y: f64,
    pub side: LedgeSide,
}

/// The two ledges of the main stage, left then right. Platforms have none.
#[must_use]
pub fn stage_ledges(stage_id: Option<u8>) -> Option<[LedgePoint; 2]> {
    let ground = stage_geometry(stage_id)?
        .iter()
        .find(|p| p.kind == SurfaceKind::Ground)?;
    let ledge = |x, side| LedgePoint {
        x,
        y: ground.y,
        side,
    };
    Some([
        ledge(ground.left_x, LedgeSide::Left),
        ledge(ground.right_x, LedgeSide::Right),
    ])
}

/// The death boundaries, in world units.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct BlastZoneSpec {
    pub left_x: f64,
    pub right_x: f64,
    pub bottom_y: f64,
    pub top_y: f64,
}

/// Taken from the coordinates of recorded deaths.
pub const DREAM_LAND_BLAST_ZONE: BlastZoneSpec = BlastZoneSpec {
    left_x: -9000.0,
    right_x: 9000.0,
    bottom_y: -3500.0,
    top_y: 8300.0,
};

/// `None` for no stage, or a stage without data.
#[must_use]
pub fn stage_blast_zone(stage_id: Option<u8>) -> Option<BlastZoneSpec> {
    if has_dream_land_ground(stage_id) {
        return Some(DREAM_LAND_BLAST_ZONE);
    }
    let [top_y, bottom_y, right_x, left_x] = stage_data(stage_id)?.blast_zone;
    Some(BlastZoneSpec {
        left_x,
        right_x,
        bottom_y,
        top_y,
    })
}

/// Whether the neutral analysis (openings, edge guards, ledge traps, recoveries) applies to a
/// stage. Each one needs its rules rethought per layout, so only stages with Dream Land's ground
/// have it.
#[must_use]
pub fn supports_neutral_analysis(stage_id: Option<u8>) -> bool {
    has_dream_land_ground(stage_id)
}

/// The area a heatmap of a stage covers.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct StageHeatmapBounds {
    pub left_x: f64,
    pub right_x: f64,
    pub bottom_y: f64,
    pub top_y: f64,
}

/// Framed around the stage with a buffer, at the 5:3 aspect ratio of a 600x360 canvas.
pub const DREAM_LAND_HEATMAP_BOUNDS: StageHeatmapBounds = StageHeatmapBounds {
    left_x: -3200.0,
    right_x: 3200.0,
    bottom_y: -1440.0,
    top_y: 2400.0,
};

#[must_use]
pub fn stage_heatmap_bounds(stage_id: Option<u8>) -> Option<StageHeatmapBounds> {
    has_dream_land_ground(stage_id).then_some(DREAM_LAND_HEATMAP_BOUNDS)
}

/// A point of a stage's outline.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StageVertex {
    pub x: f64,
    pub y: f64,
}

/// The outline of the stage below the ground.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct StageSlopes {
    pub left_slope: Cow<'static, [StageVertex]>,
    pub right_slope: Cow<'static, [StageVertex]>,
    /// Closed silhouette of the landmass: main floor, both slopes and the bottom.
    pub body_polygon: Cow<'static, [StageVertex]>,
}

const fn vertex(x: f64, y: f64) -> StageVertex {
    StageVertex { x, y }
}

/// The cliff below the left ledge, from the top down.
pub static DREAM_LAND_LEFT_SLOPE: [StageVertex; 5] = [
    vertex(-2318.0, 0.0),
    vertex(-2307.0, -124.0),
    vertex(-2290.0, -331.0),
    vertex(-2075.0, -834.0),
    vertex(-1972.0, -1072.0),
];

/// The mirror of [`DREAM_LAND_LEFT_SLOPE`].
pub static DREAM_LAND_RIGHT_SLOPE: [StageVertex; 5] = [
    vertex(2318.0, 0.0),
    vertex(2307.0, -124.0),
    vertex(2290.0, -331.0),
    vertex(2075.0, -834.0),
    vertex(1972.0, -1072.0),
];

pub static DREAM_LAND_BODY_POLYGON: [StageVertex; 10] = [
    vertex(-2318.0, 0.0),
    vertex(2318.0, 0.0),
    vertex(2307.0, -124.0),
    vertex(2290.0, -331.0),
    vertex(2075.0, -834.0),
    vertex(1972.0, -1072.0),
    vertex(-1972.0, -1072.0),
    vertex(-2075.0, -834.0),
    vertex(-2290.0, -331.0),
    vertex(-2307.0, -124.0),
];

static DREAM_LAND_SLOPES: StageSlopes = StageSlopes {
    left_slope: Cow::Borrowed(&DREAM_LAND_LEFT_SLOPE),
    right_slope: Cow::Borrowed(&DREAM_LAND_RIGHT_SLOPE),
    body_polygon: Cow::Borrowed(&DREAM_LAND_BODY_POLYGON),
};

#[must_use]
pub fn stage_slopes(stage_id: Option<u8>) -> Option<&'static StageSlopes> {
    has_dream_land_ground(stage_id).then_some(&DREAM_LAND_SLOPES)
}
