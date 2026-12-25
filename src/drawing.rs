//! Shapes, sizes and boundaries for apps that draw a replay. They are not for judging play.

pub use crate::edge_guard::{recovery_zone_boundary, RecoveryZoneBoundary};
pub use crate::stage_data::{
    stage_data, stage_data_name, StageData, StageLine, StageLineKind, STAGE_IDS,
};
pub use crate::stage_geometry::{
    has_dream_land_ground, has_dream_land_layout, stage_blast_zone, stage_geometry,
    stage_heatmap_bounds, stage_ledges, stage_slopes, supports_neutral_analysis, BlastZoneSpec,
    LedgePoint, LedgeSide, PlatformSpec, StageHeatmapBounds, StageSlopes, StageVertex, SurfaceKind,
    DREAM_LAND_BLAST_ZONE, DREAM_LAND_BODY_POLYGON, DREAM_LAND_HEATMAP_BOUNDS,
    DREAM_LAND_LEFT_SLOPE, DREAM_LAND_RIGHT_SLOPE, DREAM_LAND_SIDE_PLATFORM_GAP,
    DREAM_LAND_STAGE_ID,
};
