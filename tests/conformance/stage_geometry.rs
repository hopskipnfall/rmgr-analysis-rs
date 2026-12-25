use rmgr_analysis::drawing::{
    has_dream_land_ground, stage_blast_zone, stage_geometry, stage_heatmap_bounds, stage_ledges,
    stage_slopes,
};
use serde_json::Value;

use crate::support::{check_calls, json};

#[test]
fn stage_geometry_calls() {
    check_calls("stageGeometry", &[], |call| {
        let stage_id = call.opt_int(0).and_then(|id| u8::try_from(id).ok());
        Some(match call.name.as_str() {
            // Some calls carry the arguments of the loop that made them.
            "hasDreamLandGround" => Value::Bool(has_dream_land_ground(stage_id)),
            "stageBlastZone" => json(stage_blast_zone(stage_id)),
            "stageGeometry" => json(stage_geometry(stage_id)),
            "stageHeatmapBounds" => json(stage_heatmap_bounds(stage_id)),
            "stageLedges" => json(stage_ledges(stage_id)),
            "stageSlopes" => json(stage_slopes(stage_id)),
            _ => return None,
        })
    });
}
