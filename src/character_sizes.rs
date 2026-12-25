//! Player marker dimensions in world units: the standing size of each fighter's model, except
//! Pikachu and Mad Piano, which keep calibrated sizes.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use rmgr::GoodName;

use crate::stage_geometry::DREAM_LAND_SIDE_PLATFORM_GAP;

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CharacterSize {
    pub width: f64,
    pub height: f64,
}

const fn size(height: f64, width: f64) -> CharacterSize {
    CharacterSize { width, height }
}

const PIKACHU_HEIGHT: f64 = DREAM_LAND_SIDE_PLATFORM_GAP * 0.4;
const DEFAULT_SIZE: CharacterSize = size(PIKACHU_HEIGHT, PIKACHU_HEIGHT);
const LEGACY_FALCON_HEIGHT: f64 = (DREAM_LAND_SIDE_PLATFORM_GAP * 2.0) / 3.0;
const LEGACY_MARIO_HEIGHT: f64 = LEGACY_FALCON_HEIGHT * 0.7;
const LEGACY_MARIO_WIDTH: f64 = LEGACY_MARIO_HEIGHT * 0.96;

/// The standing size of a fighter's own model.
const fn own_size(character_id: u8) -> Option<CharacterSize> {
    Some(match character_id {
        0x00 => size(447.0, 274.0),   // Mario
        0x01 => size(516.0, 408.0),   // Fox
        0x02 => size(747.0, 567.0),   // Donkey Kong
        0x03 => size(569.0, 356.0),   // Samus
        0x04 => size(514.0, 272.0),   // Luigi
        0x05 => size(559.0, 369.0),   // Link
        0x06 => size(557.0, 597.0),   // Yoshi
        0x07 => size(593.0, 408.0),   // Captain Falcon
        0x08 => size(292.0, 266.0),   // Kirby
        0x09 => DEFAULT_SIZE,         // Pikachu
        0x0a => size(335.0, 325.0),   // Jigglypuff
        0x0b => size(434.0, 194.0),   // Ness
        0x1d => size(586.0, 392.0),   // Falco
        0x1e => size(690.0, 461.0),   // Ganondorf
        0x1f => size(447.0, 335.0),   // Young Link
        0x20 => size(436.0, 271.0),   // Dr. Mario
        0x21 => size(515.0, 296.0),   // Wario
        0x22 => size(573.0, 374.0),   // Dark Samus
        0x26 => size(449.0, 193.0),   // Lucas
        0x2a => size(424.0, 258.0),   // Mario (JP)
        0x2b => size(487.0, 257.0),   // Luigi (JP)
        0x30 => size(302.0, 275.0),   // Kirby (JP)
        0x34 => size(642.0, 916.0),   // Bowser
        0x35 => size(1316.0, 1598.0), // Giga Bowser
        0x36 => size(LEGACY_MARIO_HEIGHT * 0.95, LEGACY_MARIO_WIDTH * 1.25), // Mad Piano
        0x37 => size(538.0, 511.0),   // Wolf
        0x38 => size(442.0, 495.0),   // Conker
        0x39 => size(649.0, 680.0),   // Mewtwo
        0x3a => size(601.0, 443.0),   // Marth
        0x3b => size(469.0, 386.0),   // Sonic
        0x3c => size(745.0, 402.0),   // Sandbag
        0x3d => size(515.0, 383.0),   // Super Sonic
        0x3e => size(576.0, 308.0),   // Sheik
        0x3f => size(539.0, 700.0),   // Marina
        0x40 => size(828.0, 704.0),   // King Dedede
        0x41 => size(560.0, 298.0),   // Goemon
        0x42 => size(576.0, 345.0),   // Peppy
        0x43 => size(437.0, 344.0),   // Slippy
        0x44 => size(520.0, 391.0),   // Banjo
        0x45 => size(487.0, 257.0),   // Metal Luigi
        0x46 => size(438.0, 260.0),   // Ebisumaru
        0x47 => size(644.0, 365.0),   // Dragon King
        0x48 => size(500.0, 357.0),   // Crash
        0x49 => size(586.0, 278.0),   // Peach
        0x4a => size(590.0, 428.0),   // Roy
        0x4b => size(510.0, 271.0),   // Dr. Luigi
        0x4c => size(594.0, 514.0),   // Lanky Kong
        _ => return None,
    })
}

/// The Japanese game's sizes of the three originals that differ: Mario and Luigi have smaller
/// bodies, Kirby is larger.
const fn jp_size(character_id: u8) -> Option<CharacterSize> {
    Some(match character_id {
        0x00 => size(424.0, 258.0), // Mario (JP)
        0x04 => size(487.0, 257.0), // Luigi (JP)
        0x08 => size(302.0, 275.0), // Kirby (JP)
        _ => return None,
    })
}

/// Variants (Polygon, JP, EU, Metal, clones) and the base characters they are built on.
#[rustfmt::skip]
const VARIANTS: &[(u8, u8)] = &[
    // Polygon Team
    (0x0e, 0x00), // Polygon Mario
    (0x0f, 0x01), // Polygon Fox
    (0x10, 0x02), // Polygon DK
    (0x11, 0x03), // Polygon Samus
    (0x12, 0x04), // Polygon Luigi
    (0x13, 0x05), // Polygon Link
    (0x14, 0x06), // Polygon Yoshi
    (0x15, 0x07), // Polygon Falcon
    (0x16, 0x08), // Polygon Kirby
    (0x17, 0x09), // Polygon Pikachu
    (0x18, 0x0a), // Polygon Jigglypuff
    (0x19, 0x0b), // Polygon Ness
    // Special Variants
    (0x0d, 0x00), // Metal Mario
    (0x1a, 0x02), // Giant DK
    (0x26, 0x0b), // Lucas
    (0x35, 0x34), // Giga Bowser
    (0x45, 0x04), // Metal Luigi
    (0x4f, 0x34), // Polygon Bowser
    // Remix Clones & Semi-Clones
    (0x1d, 0x01), // Falco -> Fox
    (0x1e, 0x07), // Ganondorf -> Falcon
    (0x1f, 0x05), // Young Link -> Link
    (0x20, 0x00), // Dr. Mario -> Mario
    (0x21, 0x00), // Wario -> Mario
    (0x22, 0x03), // Dark Samus -> Samus
    (0x37, 0x01), // Wolf -> Fox
    (0x4a, 0x05), // Roy -> Link
    (0x4b, 0x04), // Dr. Luigi -> Luigi
    // Remix Polygons
    (0x4d, 0x00), // Polygon Wario -> Mario
    (0x4e, 0x0b), // Polygon Lucas -> Ness
    (0x50, 0x01), // Polygon Wolf -> Fox
    (0x51, 0x00), // Polygon Dr. Mario -> Mario
    (0x55, 0x01), // Polygon Falco -> Fox
    (0x56, 0x07), // Polygon Ganondorf -> Falcon
    (0x57, 0x03), // Polygon Dark Samus -> Samus
    (0x5b, 0x05), // Polygon Young Link -> Link
    // JP Region Variants
    (0x24, 0x03), // Samus (JP)
    (0x25, 0x0b), // Ness (JP)
    (0x27, 0x05), // Link (JP)
    (0x28, 0x07), // Falcon (JP)
    (0x29, 0x01), // Fox (JP)
    (0x2a, 0x00), // Mario (JP)
    (0x2b, 0x04), // Luigi (JP)
    (0x2c, 0x02), // DK (JP)
    (0x2e, 0x0a), // Jigglypuff (JP)
    (0x30, 0x08), // Kirby (JP)
    (0x31, 0x06), // Yoshi (JP)
    (0x32, 0x09), // Pikachu (JP)
    // EU Region Variants
    (0x23, 0x05), // Link (EU)
    (0x2d, 0x09), // Pikachu (EU)
    (0x2f, 0x0a), // Jigglypuff (EU)
    (0x33, 0x03), // Samus (EU)
];

/// Base character ids of the variants.
pub static VARIANT_TO_BASE_ID: LazyLock<BTreeMap<u8, u8>> =
    LazyLock::new(|| VARIANTS.iter().copied().collect());

/// The base character of a variant, or the id itself.
pub(crate) fn base_character_id(character_id: u8) -> u8 {
    VARIANT_TO_BASE_ID
        .get(&character_id)
        .copied()
        .unwrap_or(character_id)
}

/// The size to draw a character at. `good_name` picks the Japanese sizes.
#[must_use]
pub fn character_size(character_id: u8, good_name: Option<&str>) -> CharacterSize {
    // The character's own entry comes first: only the drawn size is split by region for Smash
    // Remix's JP Mario, Luigi and Kirby, which are variants for every other purpose.
    let id = if own_size(character_id).is_some() {
        character_id
    } else {
        base_character_id(character_id)
    };
    jp_size(id)
        .filter(|_| good_name == Some(GoodName::SUPER_SMASH_BROS_J))
        .or_else(|| own_size(id))
        .unwrap_or(DEFAULT_SIZE)
}
