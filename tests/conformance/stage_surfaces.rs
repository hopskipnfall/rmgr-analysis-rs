use rmgr_analysis::{
    distance_to_blast_zone, distance_to_ledge, get_ledges, get_surfaces, surface_below,
};

use crate::support::{check_calls, json};

#[test]
fn stage_surfaces_calls() {
    check_calls("stageSurfaces", &[], |call| {
        let stage_id = call.opt_int(0).and_then(|id| u8::try_from(id).ok());
        Some(match call.name.as_str() {
            "distanceToBlastZone" => {
                json(distance_to_blast_zone(stage_id, call.num(1), call.num(2)))
            }
            "distanceToLedge" => json(distance_to_ledge(stage_id, call.num(1), call.num(2))),
            "getLedges" => json(get_ledges(stage_id)),
            "getSurfaces" => json(get_surfaces(stage_id)),
            "surfaceBelow" => json(surface_below(stage_id, call.num(1), call.num(2))),
            _ => return None,
        })
    });
}
