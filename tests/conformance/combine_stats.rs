use std::collections::BTreeMap;

use rmgr_analysis::{
    analyze_match, combine_stats, compute_rates, compute_reason_differentials, merge_stats,
    AnalyzeOptions, CombinedStats, Game, GameToCombine, MatchDetails, PortStats,
};
use serde::Deserialize;

use crate::support::{check_calls, fixture, fixture_names, from_json, json};

#[derive(Deserialize)]
struct Recorded {
    #[serde(rename = "match")]
    match_details: MatchDetails,
    stats: Option<BTreeMap<u8, PortStats>>,
    port: u8,
}

#[test]
fn combine_stats_calls() {
    check_calls("combineStats", &[], |call| {
        let stats = |arg: usize| -> CombinedStats { from_json(&call.args[arg]) };
        Some(match call.name.as_str() {
            "combineStats" => {
                let games: Vec<Recorded> = from_json(&call.args[0]);
                json(combine_stats(games.iter().map(|game| GameToCombine {
                    match_details: &game.match_details,
                    stats: game.stats.as_ref(),
                    port: game.port,
                })))
            }
            "mergeStats" => json(merge_stats(&stats(0), &stats(1))),
            "computeRates" => json(compute_rates(&stats(0))),
            "computeReasonDifferentials" => json(compute_reason_differentials(&stats(0))),
            _ => return None,
        })
    });
}

#[test]
fn analyses_combine() {
    let analyses: Vec<_> = fixture_names()
        .iter()
        .map(|name| analyze_match(&Game::new(&fixture(name)), &AnalyzeOptions::default()))
        .collect();
    let games = |range: &[_]| combine_stats(range.iter().map(|a| GameToCombine::new(a, 0)));
    let all = games(&analyses);
    let (first, rest) = analyses.split_at(analyses.len() / 2);
    assert_eq!(merge_stats(&games(first), &games(rest)), all);
    assert_eq!(all.total_games as usize, analyses.len());
    assert!(compute_rates(&all).opening_share.is_some());
    assert!(!compute_reason_differentials(&all).is_empty());
}
