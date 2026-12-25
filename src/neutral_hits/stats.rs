use std::collections::BTreeMap;

use rmgr::{get_seated_ports, PortIndex, PORT_COUNT};

use crate::game::Game;
use crate::match_end::last_stock_loss_unrecorded;
use crate::stage_geometry::supports_neutral_analysis;

use super::events::compute_neutral_hit_events;
use super::types::NeutralHitsStats;

/// For each port, on every frame, how many openings it has taken on its current stock. The count
/// restarts on the frame after a stock is lost. Empty unless the match is one-on-one.
#[must_use]
pub fn compute_neutral_hits_per_stock(game: &Game<'_>) -> BTreeMap<PortIndex, Vec<u32>> {
    let replay = game.replay();
    let seated = get_seated_ports(replay);
    if seated.len() != 2 {
        return BTreeMap::new();
    }
    let events = compute_neutral_hit_events(game);

    (0..PORT_COUNT as PortIndex)
        .map(|port| {
            if !seated.contains(&port) {
                return (port, vec![0; replay.frames.len()]);
            }
            let mut taken = events.iter().filter(|e| e.victim_port == port).peekable();
            let mut openings = 0;
            let mut last_stocks = None;
            let values = (0..replay.frames.len())
                .map(|i| {
                    let Some(state) = game.state(i, port) else {
                        return openings;
                    };
                    while taken.next_if(|e| e.frame_index == i).is_some() {
                        openings += 1;
                    }
                    let value = openings;
                    if last_stocks.is_some_and(|last| state.stocks_remaining < last) {
                        openings = 0;
                    }
                    last_stocks = Some(state.stocks_remaining);
                    value
                })
                .collect();
            (port, values)
        })
        .collect()
}

/// The openings `attacker_port` needed per stock it took. Grabs count, and follow-ups do not add
/// to the opening they came from.
#[must_use]
pub fn compute_neutral_hits_stats(game: &Game<'_>, attacker_port: PortIndex) -> NeutralHitsStats {
    let replay = game.replay();
    let opponents: Vec<_> = get_seated_ports(replay)
        .into_iter()
        .filter(|&port| port != attacker_port)
        .collect();
    let stage_id = replay.match_settings.as_ref().map(|s| s.stage_id);
    if opponents.is_empty() || !supports_neutral_analysis(stage_id) {
        return NeutralHitsStats {
            stocks_taken: 0,
            total_hits_landed: 0,
            average_hits_per_stock: None,
        };
    }

    let total_hits_landed = compute_neutral_hit_events(game)
        .iter()
        .filter(|e| e.attacker_port == attacker_port)
        .count() as u32;

    let mut stocks_taken = 0;
    for opponent in opponents {
        let mut last_stocks = None;
        for i in 0..replay.frames.len() {
            let Some(state) = game.state(i, opponent) else {
                continue;
            };
            if last_stocks.is_some_and(|last| state.stocks_remaining < last) {
                stocks_taken += 1;
            }
            last_stocks = Some(state.stocks_remaining);
        }
        if last_stock_loss_unrecorded(replay, opponent) {
            stocks_taken += 1;
        }
    }

    NeutralHitsStats {
        stocks_taken,
        total_hits_landed,
        average_hits_per_stock: (stocks_taken > 0)
            .then(|| f64::from(total_hits_landed) / f64::from(stocks_taken)),
    }
}
