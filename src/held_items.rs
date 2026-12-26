//! Where the items that fighters carry are.

use rmgr::{
    is_crouch_state, is_item_held, Frame, ITKind, ItemLinkId, ItemUpdate, PortIndex, Replay,
};

use crate::character_sizes::character_size;
use crate::character_specials::LinkSpecialType;
use crate::item_holders::has_held_item;

/// The holder's hand in world coordinates (Y up).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct HeldItemPlacement {
    pub x: f64,
    pub y: f64,
    /// The holder's facing, so that directional shapes can mirror.
    pub facing_right: bool,
    pub holder_port: PortIndex,
    /// The game does not draw the holder's item right now.
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ItemPosition {
    pub x: f64,
    pub y: f64,
}

/// Crates and barrels are carried overhead rather than in the hand. Remix heavy items cannot be
/// told from the recorded kind, so they are placed in the hand.
#[must_use]
pub const fn is_heavy_item(item: &ItemUpdate) -> bool {
    item.link_id == ItemLinkId::ITEM && matches!(item.kind, ITKind::CRATE | ITKind::BARREL)
}

/// Heavy items sit centred above the head, as a fraction of body height.
const HEAVY_HEIGHT_FRACTION: f64 = 1.1;

/// Whether the game hides the holder's item in this state: the fighter is invisible or off screen.
#[must_use]
pub const fn is_item_hidden_action(action_state_id: u16) -> bool {
    matches!(
        action_state_id,
        61 // barrel cannon
        | 63 // pipe
        | 174 // inside Kirby
        | 175 | 176 // thrown as a star
        | 177 // being swallowed by Yoshi
        | 178 // inside Yoshi's egg
    )
}

/// How far in front of the holder's centerline the hand sits, in half-widths.
const HAND_FORWARD_HALF_WIDTHS: f64 = 1.3;
/// Hand height above the holder's feet, as a fraction of body height.
const HAND_HEIGHT_FRACTION: f64 = 0.72;

/// Where a held item is, from its holder's position in `frame`. `None` if it is not held, or the
/// holder has no state on that frame.
#[must_use]
pub fn get_held_item_placement(
    item: &ItemUpdate,
    frame: &Frame,
    good_name: Option<&str>,
) -> Option<HeldItemPlacement> {
    // A held item's own position is a model offset, never world coordinates.
    let holder_port = item.holder_port.filter(|_| is_item_held(item))?;
    let state = frame.port(holder_port)?.state.as_ref()?;
    let size = character_size(state.character_id, good_name);
    let height = size.height
        * if is_crouch_state(state.action_state_id) {
            0.5
        } else {
            1.0
        };
    let dir = if state.facing_direction >= 0 {
        1.0
    } else {
        -1.0
    };
    let x = f64::from(state.position_x);
    let (x, height_fraction) = if is_heavy_item(item) {
        (x, HEAVY_HEIGHT_FRACTION)
    } else {
        (
            x + dir * (size.width / 2.0) * HAND_FORWARD_HALF_WIDTHS,
            HAND_HEIGHT_FRACTION,
        )
    };
    Some(HeldItemPlacement {
        x,
        y: f64::from(state.position_y) + height * height_fraction,
        facing_right: dir > 0.0,
        holder_port,
        hidden: is_item_hidden_action(state.action_state_id),
    })
}

/// An item's recorded position when free, the holder's hand when held, and `None` when held by a
/// fighter missing from the frame.
#[must_use]
pub fn get_item_world_position(
    item: &ItemUpdate,
    frame: &Frame,
    good_name: Option<&str>,
) -> Option<ItemPosition> {
    if !is_item_held(item) {
        return Some(ItemPosition {
            x: f64::from(item.position_x),
            y: f64::from(item.position_y),
        });
    }
    get_held_item_placement(item, frame, good_name).map(|p| ItemPosition { x: p.x, y: p.y })
}

/// Whether to draw an approximation of a held item (Link's pulled bomb). It would be a second bomb
/// if the replay has the real one, recorded or recovered by
/// [`assign_item_holders`](crate::assign_item_holders). Pass that function's result, which is
/// quicker to check.
#[must_use]
pub fn should_draw_synthetic_held_item(replay: Option<&Replay>) -> bool {
    !replay.is_some_and(|r| r.has_item_holder_data || has_held_item(r))
}

/// Whether to draw the approximation of Link's special for this replay.
#[must_use]
pub fn should_draw_link_special(
    special_type: Option<LinkSpecialType>,
    replay: Option<&Replay>,
) -> bool {
    match special_type {
        None => false,
        Some(LinkSpecialType::Bomb) => should_draw_synthetic_held_item(replay),
        Some(LinkSpecialType::SpinAttack) => true,
    }
}
