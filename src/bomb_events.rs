//! Where and when bombs exploded, told from their objects disappearing.

use rmgr::{is_item_held, ITKind, ItemLinkId, Replay, WPKind};

use crate::held_items::get_item_world_position;
use crate::item_holders::assign_item_holders;
use crate::stage_geometry::{stage_blast_zone, BlastZoneSpec, DREAM_LAND_BLAST_ZONE};

/// Samus's Charge Shot render scale at full charge: `gfx_size` 700 / 30.
pub const CHARGE_SHOT_FULL_CHARGE_SCALE: f64 = 700.0 / 30.0;

/// Charge Shot render scales for charge levels 0-7.
pub const CHARGE_SHOT_LEVEL_SCALES: [f64; 8] = [5.0, 7.67, 9.33, 11.33, 13.67, 16.33, 20.0, 23.33];

const BOWSER_CASTLE_BOMB: i32 = 0x2d;

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct BombExplosionEvent {
    pub start_frame: usize,
    pub x: f64,
    pub y: f64,
    pub kind: i32,
    pub radius: u32,
    pub is_bob_omb: bool,
    pub is_samus_bomb: bool,
    pub object_address: u32,
}

#[must_use]
pub const fn is_samus_bomb_object(link_id: u8, kind: i32) -> bool {
    link_id == ItemLinkId::WEAPON && kind == WPKind::SAMUS_BOMB
}

#[must_use]
pub const fn is_bomb_object(link_id: u8, kind: i32) -> bool {
    match link_id {
        ItemLinkId::ITEM => matches!(
            kind,
            ITKind::BOMB
                | ITKind::BOB_OMB
                | ITKind::RTTF_BOMB
                | ITKind::MOTION_SENSOR_BOMB
                | BOWSER_CASTLE_BOMB
        ),
        ItemLinkId::WEAPON => kind == WPKind::SAMUS_BOMB,
        _ => false,
    }
}

/// Whether an object last seen here was still on the stage.
pub(crate) fn is_near_stage(x: f64, y: f64, zone: &BlastZoneSpec) -> bool {
    !(y < zone.bottom_y - 150.0
        || x < zone.left_x - 150.0
        || x > zone.right_x + 150.0
        || y > zone.top_y + 150.0)
}

struct ActiveBomb {
    address: u32,
    x: f64,
    y: f64,
    kind: i32,
    is_samus_bomb: bool,
    held: bool,
}

/// Every bomb that disappeared within the stage, at its last known position.
#[must_use]
pub fn extract_bomb_explosions(replay: &Replay) -> Vec<BombExplosionEvent> {
    let replay = assign_item_holders(replay);
    let mut explosions = Vec::new();
    // In the order first seen, which is the order of same-frame explosions.
    let mut active: Vec<ActiveBomb> = Vec::new();
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    let zone = stage_blast_zone(stage_id).unwrap_or(DREAM_LAND_BLAST_ZONE);

    for (f, frame) in replay.frames.iter().enumerate() {
        let mut present = Vec::new();
        for item in &frame.items {
            if !is_bomb_object(item.link_id, item.kind) {
                continue;
            }
            let address = item.object_address;
            present.push(address);
            // A held bomb is tracked at its holder's hand.
            let pos = get_item_world_position(item, frame, None);
            let prior = active.iter().position(|b| b.address == address);
            let Some((x, y)) = pos
                .map(|p| (p.x, p.y))
                .or_else(|| prior.map(|i| (active[i].x, active[i].y)))
            else {
                continue;
            };
            let bomb = ActiveBomb {
                address,
                x,
                y,
                kind: item.kind,
                is_samus_bomb: is_samus_bomb_object(item.link_id, item.kind),
                held: is_item_held(item),
            };
            match prior {
                Some(i) => active[i] = bomb,
                None => active.push(bomb),
            }
        }

        active.retain(|bomb| {
            if present.contains(&bomb.address) {
                return true;
            }
            // A bomb last seen held went with its holder (KO, pipe): one that times out is
            // released first.
            if is_near_stage(bomb.x, bomb.y, &zone) && !bomb.held {
                let is_bob_omb = bomb.kind == ITKind::BOB_OMB;
                explosions.push(BombExplosionEvent {
                    start_frame: f,
                    x: bomb.x,
                    y: bomb.y,
                    kind: bomb.kind,
                    radius: if is_bob_omb {
                        44
                    } else if bomb.is_samus_bomb {
                        28
                    } else {
                        36
                    },
                    is_bob_omb,
                    is_samus_bomb: bomb.is_samus_bomb,
                    object_address: bomb.address,
                });
            }
            false
        });
    }
    explosions
}

/// Only Samus's Morph Ball Bombs.
#[must_use]
pub fn extract_samus_bomb_explosions(replay: &Replay) -> Vec<BombExplosionEvent> {
    let mut explosions = extract_bomb_explosions(replay);
    explosions.retain(|e| e.is_samus_bomb);
    explosions
}
