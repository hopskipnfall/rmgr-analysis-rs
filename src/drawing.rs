//! Shapes, sizes and boundaries for apps that draw a replay. They are not for judging play.

pub use crate::attacks::{
    can_angle_attack, get_attack_info, AttackDirection, AttackInfo, AttackType, LedgeAttackSpeed,
};
pub use crate::bomb_events::{
    extract_bomb_explosions, extract_samus_bomb_explosions, is_bomb_object, is_samus_bomb_object,
    BombExplosionEvent, CHARGE_SHOT_FULL_CHARGE_SCALE, CHARGE_SHOT_LEVEL_SCALES,
};
pub use crate::character_sizes::{character_size, CharacterSize, VARIANT_TO_BASE_ID};
pub use crate::character_specials::{
    get_dk_special_type, get_falcon_special_type, get_fox_flight_angle, get_fox_special_type,
    get_jigglypuff_special_type, get_kirby_special_type, get_link_special_type,
    get_mario_special_type, get_ness_special_type, get_pikachu_special_type,
    get_samus_special_type, get_yoshi_special_type, is_bowser_character, is_donkey_kong_like,
    is_falcon_character, is_fox_like, is_link_like, is_lucas_character, is_luigi_like,
    is_mario_like, is_ness_like, is_samus_like, DkSpecialType, FalconSpecialType, FoxSpecialType,
    JigglypuffSpecialType, KirbySpecialType, LinkSpecialType, MarioSpecialType, NessSpecialType,
    PikachuSpecialType, SamusSpecialType, YoshiSpecialType,
};
pub use crate::edge_guard::{recovery_zone_boundary, RecoveryZoneBoundary};
pub use crate::egg_events::{extract_egg_explosions, is_egg_throw_object, EggExplosionEvent};
pub use crate::held_items::{
    get_held_item_placement, get_item_world_position, is_heavy_item, is_item_hidden_action,
    should_draw_link_special, should_draw_synthetic_held_item, HeldItemPlacement, ItemPosition,
};
pub use crate::ledge_grab::{
    compute_ledge_grab_candidates, LedgeGrabCandidate, LEDGE_GRAB_FADE_FRAMES,
};
pub use crate::ledge_grab_range::{
    ledge_grab_offset, LedgeGrabOffset, LEDGE_GRAB_PROXIMITY, LEDGE_GRAB_ZONE_WIDTH,
};
pub use crate::quick_attack::{extract_all_quick_attack_paths, QuickAttackPath, QuickAttackPoint};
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
