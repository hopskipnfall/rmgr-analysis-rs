use rmgr::{
    get_character_group, get_seated_ports, CharacterGroup, GoodName, RemixGameplaySettings, Replay,
};

use crate::stage_geometry::DREAM_LAND_STAGE_ID;

/// The region of a ROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RomRegion {
    J,
    U,
}

/// Which version's rules a match was played by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Rules {
    J,
    U,
    Other,
    Unknown,
}

/// The rules and the roster together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MatchFormat {
    J,
    U,
    /// Someone played a Smash Remix fighter.
    Remix,
    Other,
    Unknown,
}

/// The region of the game, for games that have one (not Remix).
#[must_use]
pub fn rom_region(replay: &Replay) -> Option<RomRegion> {
    match replay.header.good_name.as_str() {
        GoodName::SUPER_SMASH_BROS_J | GoodName::TE_19XXJ_1_1 => Some(RomRegion::J),
        GoodName::SUPER_SMASH_BROS_U | GoodName::TE_19XX_1_6 => Some(RomRegion::U),
        _ => None,
    }
}

// Vanilla and 19XX have no Remix toggles. Zeroes in those fields do not establish U rules, and
// original roster slots are shared by both ROMs.
#[must_use]
pub fn recorded_rules(replay: &Replay) -> Rules {
    match rom_region(replay) {
        Some(RomRegion::J) => return Rules::J,
        Some(RomRegion::U) => return Rules::U,
        None => {}
    }
    let Some(settings) = &replay.match_settings else {
        return Rules::Unknown;
    };
    let Some(RemixGameplaySettings {
        hitlag,
        di,
        japanese_stun_sleep,
        momentum_slide,
        shield_stun,
        ..
    }) = settings.gameplay_settings
    else {
        return Rules::Unknown;
    };
    let mut flags = vec![hitlag, di, japanese_stun_sleep, momentum_slide, shield_stun];
    if settings.stage_id == DREAM_LAND_STAGE_ID {
        let Some(stage) = &settings.stage_settings else {
            return Rules::Unknown;
        };
        flags.push(stage.whispy_mode);
    }
    if flags.iter().all(|&v| v == 1) {
        Rules::J
    } else if flags.iter().all(|&v| v == 0) {
        Rules::U
    } else {
        Rules::Other
    }
}

/// The format of a match between these characters. `native` is the ROM's region, if it has one.
#[must_use]
pub fn format_for(character_ids: &[u8], rules: Rules, native: Option<RomRegion>) -> MatchFormat {
    let has = |group| {
        character_ids
            .iter()
            .any(|&id| get_character_group(id) == group)
    };
    let (na, jp) = (has(CharacterGroup::Na), has(CharacterGroup::Jp));
    if has(CharacterGroup::Remix) {
        return MatchFormat::Remix;
    }
    let one_group = na != jp;
    match native {
        Some(RomRegion::J) if one_group && na => return MatchFormat::J,
        Some(RomRegion::U) if one_group && na => return MatchFormat::U,
        _ => {}
    }
    match rules {
        _ if !one_group => MatchFormat::Other,
        Rules::Unknown => MatchFormat::Unknown,
        Rules::J if jp => MatchFormat::J,
        Rules::U if na => MatchFormat::U,
        _ => MatchFormat::Other,
    }
}

/// [`format_for`] the players of a replay.
#[must_use]
pub fn replay_format(replay: &Replay) -> MatchFormat {
    // Without match settings the fighters are unknown, so only the game itself can say.
    let Some(settings) = &replay.match_settings else {
        return match rom_region(replay) {
            Some(RomRegion::J) => MatchFormat::J,
            Some(RomRegion::U) => MatchFormat::U,
            None if replay.header.good_name.to_lowercase().contains("remix") => MatchFormat::Remix,
            None => MatchFormat::Unknown,
        };
    };
    let ids: Vec<u8> = get_seated_ports(replay)
        .into_iter()
        .map(|port| {
            // An unknown character counts as a Remix one.
            settings
                .character_id
                .get(usize::from(port))
                .copied()
                .unwrap_or(u8::MAX)
        })
        .collect();
    format_for(&ids, recorded_rules(replay), rom_region(replay))
}
