//! Who had the advantage on every frame of a match, and when stocks were lost.

use rmgr::{get_seated_ports, PortIndex, Replay};

use crate::game::Game;
use crate::ledge_trap::{build_ledge_map, build_recovery_map};
use crate::neutral_hits::compute_neutral_hit_events;
use crate::stage_geometry::supports_neutral_analysis;

/// One frame from one player's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum FrameClassification {
    /// Neither player is ahead. Includes a respawn outside any exchange.
    Neutral,
    /// Winning an exchange, edge-guarding or ledge-trapping.
    Advantage,
    /// The other side of one of those.
    Disadvantage,
    /// One of the two players has no data.
    Other,
    /// The stage has no neutral analysis.
    Unanalyzed,
}

/// A stretch of the match in which who had the advantage did not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct AdvantageSpan {
    /// Indices into the replay's frames, both inclusive.
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    /// `None` in neutral.
    pub advantage_port: Option<PortIndex>,
}

/// Which of the two players lost a stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum StockLossSide {
    Perspective,
    Opponent,
}

/// A frame on which a stock was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct StockLossMarker {
    pub frame_index: usize,
    pub side: StockLossSide,
}

/// Classifies every frame from the point of view of `perspective_port`. Where they overlap, an
/// exchange decides, then an edge guard, then a ledge trap. Empty unless the match is one-on-one.
#[must_use]
pub fn classify_match_frames(
    game: &Game<'_>,
    perspective_port: PortIndex,
    opponent_port: PortIndex,
) -> Vec<FrameClassification> {
    use FrameClassification as Class;

    let replay = game.replay();
    if get_seated_ports(replay).len() != 2 {
        return Vec::new();
    }
    let frame_count = replay.frames.len();
    if !supports_neutral_analysis(replay.match_settings.as_ref().map(|s| s.stage_id)) {
        return vec![Class::Unanalyzed; frame_count];
    }

    let mut exchange_attacker = vec![None; frame_count];
    for event in compute_neutral_hit_events(game) {
        let frames = event.frame_index..=event.end_frame_index;
        for slot in &mut exchange_attacker[frames] {
            *slot = Some(event.attacker_port);
        }
    }

    let recovery = build_recovery_map(game);
    let ledge = build_ledge_map(game);
    let advantage_if = |ahead| {
        if ahead {
            Class::Advantage
        } else {
            Class::Disadvantage
        }
    };

    (0..frame_count)
        .map(|i| {
            if let Some(attacker) = exchange_attacker[i] {
                advantage_if(attacker == perspective_port)
            } else if let Some(victim) = recovery[i].or(ledge[i]) {
                advantage_if(victim != perspective_port)
            } else if game.state(i, perspective_port).is_some()
                && game.state(i, opponent_port).is_some()
            {
                Class::Neutral
            } else {
                Class::Other
            }
        })
        .collect()
}

/// The whole match as back-to-back stretches of neutral and of one player's advantage. Frames
/// without data for both players are left out. Empty unless the match is one-on-one on a stage
/// with neutral analysis.
#[must_use]
pub fn compute_advantage_timeline(game: &Game<'_>) -> Vec<AdvantageSpan> {
    let seated = get_seated_ports(game.replay());
    let &[first, second, ..] = seated.as_slice() else {
        return Vec::new();
    };

    let mut spans: Vec<AdvantageSpan> = Vec::new();
    let classes = classify_match_frames(game, first, second);
    for (i, class) in classes.into_iter().enumerate() {
        let advantage_port = match class {
            FrameClassification::Advantage => Some(first),
            FrameClassification::Disadvantage => Some(second),
            FrameClassification::Neutral => None,
            FrameClassification::Other | FrameClassification::Unanalyzed => continue,
        };
        match spans.last_mut() {
            Some(span)
                if span.advantage_port == advantage_port && span.end_frame_index + 1 == i =>
            {
                span.end_frame_index = i;
            }
            _ => spans.push(AdvantageSpan {
                start_frame_index: i,
                end_frame_index: i,
                advantage_port,
            }),
        }
    }
    spans
}

/// Every frame on which either player has fewer stocks than the last time they had data. Empty
/// unless the match is one-on-one.
#[must_use]
pub fn find_stock_loss_frames(
    replay: &Replay,
    perspective_port: PortIndex,
    opponent_port: PortIndex,
) -> Vec<StockLossMarker> {
    let mut markers = Vec::new();
    if get_seated_ports(replay).len() != 2 {
        return markers;
    }

    let players = [
        (perspective_port, StockLossSide::Perspective),
        (opponent_port, StockLossSide::Opponent),
    ];
    let mut last_stocks = [None, None];
    for (frame_index, frame) in replay.frames.iter().enumerate() {
        for ((port, side), last) in players.into_iter().zip(&mut last_stocks) {
            let Some(state) = frame.port(port).and_then(|data| data.state.as_ref()) else {
                continue;
            };
            if last.is_some_and(|last| state.stocks_remaining < last) {
                markers.push(StockLossMarker { frame_index, side });
            }
            *last = Some(state.stocks_remaining);
        }
    }
    markers
}
