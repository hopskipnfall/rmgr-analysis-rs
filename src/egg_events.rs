//! Where and when Yoshi's thrown eggs exploded, told from their objects disappearing.

use rmgr::{ItemLinkId, Replay, WPKind};

use crate::bomb_events::is_near_stage;
use crate::stage_geometry::{stage_blast_zone, DREAM_LAND_BLAST_ZONE};

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct EggExplosionEvent {
    pub start_frame: usize,
    pub x: f64,
    pub y: f64,
    pub radius: u32,
    pub object_address: u32,
}

#[must_use]
pub const fn is_egg_throw_object(link_id: u8, kind: i32) -> bool {
    link_id == ItemLinkId::WEAPON && kind == WPKind::EGG_THROW
}

/// Every thrown egg that disappeared within the stage, at its last known position.
#[must_use]
pub fn extract_egg_explosions(replay: &Replay) -> Vec<EggExplosionEvent> {
    let mut explosions = Vec::new();
    // Address and last position, in the order first seen.
    let mut active: Vec<(u32, f64, f64)> = Vec::new();
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    let zone = stage_blast_zone(stage_id).unwrap_or(DREAM_LAND_BLAST_ZONE);

    for (f, frame) in replay.frames.iter().enumerate() {
        let mut present = Vec::new();
        for item in &frame.items {
            if !is_egg_throw_object(item.link_id, item.kind) {
                continue;
            }
            let egg = (
                item.object_address,
                f64::from(item.position_x),
                f64::from(item.position_y),
            );
            present.push(egg.0);
            match active.iter_mut().find(|e| e.0 == egg.0) {
                Some(slot) => *slot = egg,
                None => active.push(egg),
            }
        }

        active.retain(|&(address, x, y)| {
            if present.contains(&address) {
                return true;
            }
            if is_near_stage(x, y, &zone) {
                explosions.push(EggExplosionEvent {
                    start_frame: f,
                    x,
                    y,
                    radius: 32,
                    object_address: address,
                });
            }
            false
        });
    }
    explosions
}
