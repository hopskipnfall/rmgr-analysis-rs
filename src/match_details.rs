use rmgr::{get_seated_ports, PortIndex, Replay};

use crate::game::Game;
use crate::match_format::{
    recorded_rules, replay_format, rom_region, MatchFormat, RomRegion, Rules,
};

/// A seated player and how the match went for them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct MatchPlayer {
    pub port: PortIndex,
    /// Empty if the replay has no name for the port.
    pub name: String,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub character_id: Option<u8>,
    pub start_stocks: i32,
    /// Stocks left when the recording stopped, counting the one in play: 0 is eliminated.
    pub final_stocks: i32,
    /// Absent when `winner_port` is `None`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub won: Option<bool>,
}

/// What one match was and how it ended, as plain data.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct MatchDetails {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub stage_id: Option<u8>,
    pub recorded_at_epoch_millis: u64,
    pub frame_count: usize,
    /// The ROM's region, for games that have one (not Remix).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub region: Option<RomRegion>,
    pub rules: Rules,
    pub format: MatchFormat,
    /// Every seated player, in port order.
    pub players: Vec<MatchPlayer>,
    /// `None` when nobody can be said to have won.
    pub winner_port: Option<PortIndex>,
    /// Not everyone started with the same number of stocks.
    pub uneven_stock_start: bool,
}

/// `MatchSettings::game_type` of a match played for points against the clock, not for stocks.
const TIME_MODE: u8 = 1;

/// How many frames to search for the starting stock count.
const START_SEARCH_FRAMES: usize = 30;

fn start_stocks_of(replay: &Replay, port: PortIndex) -> i32 {
    replay
        .frames
        .iter()
        .take(START_SEARCH_FRAMES)
        .filter_map(|frame| frame.port(port)?.state.as_ref())
        .find(|state| state.stocks_remaining >= 0)
        .map_or_else(
            || {
                let setting = replay.match_settings.as_ref();
                setting.map_or(3, |s| i32::from(s.stock_count_setting)) + 1
            },
            |state| i32::from(state.stocks_remaining) + 1,
        )
}

fn final_stocks_of(replay: &Replay, port: PortIndex) -> i32 {
    // The recording stops before the frames show the last stock lost; the result has it.
    let remaining = match &replay.match_result {
        Some(result) => result.placements.get(usize::from(port)).copied(),
        None => replay
            .frames
            .last()
            .and_then(|frame| frame.port(port)?.state.as_ref())
            .map(|state| state.stocks_remaining),
    };
    remaining
        .filter(|&r| r >= 0)
        .map_or(0, |r| i32::from(r) + 1)
}

/// Whoever has the most stocks left, however the match ended. With uneven starts that only says
/// something once everyone else is eliminated, and stocks cannot name one winner of a team game.
fn winner_of(players: &[MatchPlayer], uneven: bool, teams: bool) -> Option<PortIndex> {
    if players.len() < 2 || (teams && players.len() > 2) {
        return None;
    }
    let most = players.iter().map(|p| p.final_stocks).max()?;
    let mut leaders = players.iter().filter(|p| p.final_stocks == most);
    let (Some(leader), None) = (leaders.next(), leaders.next()) else {
        return None;
    };
    let others_alive = players
        .iter()
        .any(|p| p.port != leader.port && p.final_stocks > 0);
    (!(uneven && others_alive)).then_some(leader.port)
}

/// Who played, on what, and who won.
#[must_use]
pub fn describe_match(game: &Game) -> MatchDetails {
    let replay = game.replay();
    let settings = replay.match_settings.as_ref();
    let mut players: Vec<MatchPlayer> = get_seated_ports(replay)
        .into_iter()
        .map(|port| {
            let index = usize::from(port);
            MatchPlayer {
                port,
                name: replay
                    .match_start
                    .player_names
                    .get(index)
                    .cloned()
                    .unwrap_or_default(),
                character_id: settings.and_then(|s| s.character_id.get(index).copied()),
                start_stocks: start_stocks_of(replay, port),
                final_stocks: final_stocks_of(replay, port),
                won: None,
            }
        })
        .collect();
    let uneven_stock_start = players
        .windows(2)
        .any(|pair| pair[0].start_stocks != pair[1].start_stocks);
    let winner_port = if settings.is_some_and(|s| s.game_type == TIME_MODE) {
        None
    } else {
        winner_of(
            &players,
            uneven_stock_start,
            settings.is_some_and(|s| s.teams_enabled),
        )
    };
    if let Some(winner) = winner_port {
        for player in &mut players {
            player.won = Some(player.port == winner);
        }
    }
    MatchDetails {
        stage_id: settings.map(|s| s.stage_id),
        recorded_at_epoch_millis: replay.header.recorded_at_epoch_millis,
        frame_count: replay.frames.len(),
        region: rom_region(replay),
        rules: recorded_rules(replay),
        format: replay_format(replay),
        players,
        winner_port,
        uneven_stock_start,
    }
}
