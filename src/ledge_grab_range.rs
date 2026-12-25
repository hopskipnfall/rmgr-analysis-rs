use crate::character_sizes::base_character_id;

/// Where a fighter's ledge-grab check point sits, relative to its position.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct LedgeGrabOffset {
    /// In front of the character, along its facing direction.
    pub reach_x: f64,
    /// Above the character's feet.
    pub height_y: f64,
}

/// Region variants reach like their base fighters.
#[must_use]
pub fn ledge_grab_offset(character_id: u8) -> Option<LedgeGrabOffset> {
    let (reach_x, height_y) = match base_character_id(character_id) {
        0x00 | 0x04 => (400.0, 360.0), // Mario, Luigi
        0x01 => (400.0, 400.0),        // Fox
        0x02 => (500.0, 600.0),        // Donkey Kong
        0x03 | 0x07 => (440.0, 550.0), // Samus, Captain Falcon
        0x06 => (420.0, 400.0),        // Yoshi
        0x09 => (400.0, 280.0),        // Pikachu
        0x05 => (280.0, 400.0),        // Link
        0x0b => (280.0, 420.0),        // Ness
        0x08 | 0x0a => (250.0, 400.0), // Kirby, Jigglypuff
        _ => return None,
    };
    Some(LedgeGrabOffset { reach_x, height_y })
}

/// Half-width of the grabbable strip extending inward from the stage edge.
pub const LEDGE_GRAB_ZONE_WIDTH: f64 = 800.0;

/// How close in both x and y a character must be to a ledge for a ledge-grab drawing to count it
/// as near.
pub const LEDGE_GRAB_PROXIMITY: f64 = 2400.0;
