//! One player's counts over many matches, and the rates derived from them.

use std::collections::BTreeMap;

use rmgr::PortIndex;

use crate::attack_log::{AttackCounts, AttackDistribution};
use crate::game_stats::{OpeningMoveCounts, OpeningReasonCounts};
use crate::match_details::MatchDetails;
use crate::micro_stats::MicroStatCounts;
use crate::neutral_hits::NeutralOpeningReason;
use crate::play_by_play::{MatchAnalysis, PortStats};
use crate::stage_geometry::supports_neutral_analysis;

/// One match and the player in it to follow.
#[derive(Debug, Clone, Copy)]
pub struct GameToCombine<'a> {
    pub match_details: &'a MatchDetails,
    pub stats: Option<&'a BTreeMap<PortIndex, PortStats>>,
    pub port: PortIndex,
}

impl<'a> GameToCombine<'a> {
    #[must_use]
    pub fn new(analysis: &'a MatchAnalysis, port: PortIndex) -> Self {
        Self {
            match_details: &analysis.match_details,
            stats: analysis.stats.as_ref(),
            port,
        }
    }
}

/// Attacks by what they were used for, from analysed matches only: elsewhere an attack's role is
/// only partly known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CombinedAttacks {
    pub neutral: AttackCounts,
    pub combo: AttackCounts,
    pub finisher: AttackCounts,
    pub other: AttackCounts,
}

/// One player's counts summed over many matches. "Analysed" matches are those with stats on a
/// stage with neutral analysis; counts that need the stage come from those only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct CombinedStats {
    /// 1v1 matches the followed port played in.
    pub total_games: u32,
    /// Entries left out: not 1v1, or the port did not play.
    pub skipped_games: u32,
    pub analysed_games: u32,
    /// Matches with uneven stock starts count as neither a win nor a loss.
    pub wins: u32,
    pub losses: u32,
    /// Frames across the analysed matches.
    pub total_frames: u64,

    pub recovery_successes: u32,
    pub recovery_total: u32,
    pub edge_guard_effectiveness_sum: i64,
    pub edge_guard_effectiveness_count: u32,
    /// The opponent's recoveries, and how many of them failed.
    pub edge_guard_conversion_kills: u32,
    pub edge_guard_conversion_total: u32,
    pub ledge_getup_successes: u32,
    pub ledge_getup_total: u32,
    pub ledge_trap_successes: u32,
    pub ledge_trap_total: u32,
    pub angel_avoid_successes: u32,
    pub angel_avoid_total: u32,
    pub neutral_hits_landed: u32,
    pub stocks_taken: u32,

    pub openings_won: u32,
    pub openings_lost: u32,
    pub openings_won_by_reason: OpeningReasonCounts,
    pub openings_lost_by_reason: OpeningReasonCounts,
    pub openings_won_by_move: OpeningMoveCounts,
    pub openings_lost_by_move: OpeningMoveCounts,
    pub openings_won_by_reversal: u32,
    pub openings_lost_by_reversal: u32,
    pub damage_dealt_on_openings: u64,
    pub damage_leak_on_openings: u64,
    pub openings_converted_to_kill: u32,

    /// Combos that killed, with their hits and damage added up.
    pub kill_combos: u32,
    pub kill_combo_hits: u32,
    pub kill_combo_damage: i64,

    pub z_cancel_successes: u32,
    pub z_cancel_attempts: u32,

    pub attacks: CombinedAttacks,
    pub micro_stats: MicroStatCounts,
}

fn add_counts<K: Ord + Copy>(sum: &mut BTreeMap<K, u32>, more: &BTreeMap<K, u32>) {
    for (&key, &count) in more {
        *sum.entry(key).or_insert(0) += count;
    }
}

/// The sum of two sets of counts.
#[must_use]
pub fn merge_stats(a: &CombinedStats, b: &CombinedStats) -> CombinedStats {
    let mut sum = a.clone();
    add(&mut sum, b);
    sum
}

fn add(sum: &mut CombinedStats, more: &CombinedStats) {
    // Destructured so that a new count cannot be left out.
    let CombinedStats {
        total_games,
        skipped_games,
        analysed_games,
        wins,
        losses,
        total_frames,
        recovery_successes,
        recovery_total,
        edge_guard_effectiveness_sum,
        edge_guard_effectiveness_count,
        edge_guard_conversion_kills,
        edge_guard_conversion_total,
        ledge_getup_successes,
        ledge_getup_total,
        ledge_trap_successes,
        ledge_trap_total,
        angel_avoid_successes,
        angel_avoid_total,
        neutral_hits_landed,
        stocks_taken,
        openings_won,
        openings_lost,
        ref openings_won_by_reason,
        ref openings_lost_by_reason,
        ref openings_won_by_move,
        ref openings_lost_by_move,
        openings_won_by_reversal,
        openings_lost_by_reversal,
        damage_dealt_on_openings,
        damage_leak_on_openings,
        openings_converted_to_kill,
        kill_combos,
        kill_combo_hits,
        kill_combo_damage,
        z_cancel_successes,
        z_cancel_attempts,
        ref attacks,
        ref micro_stats,
    } = *more;
    sum.total_games += total_games;
    sum.skipped_games += skipped_games;
    sum.analysed_games += analysed_games;
    sum.wins += wins;
    sum.losses += losses;
    sum.total_frames += total_frames;
    sum.recovery_successes += recovery_successes;
    sum.recovery_total += recovery_total;
    sum.edge_guard_effectiveness_sum += edge_guard_effectiveness_sum;
    sum.edge_guard_effectiveness_count += edge_guard_effectiveness_count;
    sum.edge_guard_conversion_kills += edge_guard_conversion_kills;
    sum.edge_guard_conversion_total += edge_guard_conversion_total;
    sum.ledge_getup_successes += ledge_getup_successes;
    sum.ledge_getup_total += ledge_getup_total;
    sum.ledge_trap_successes += ledge_trap_successes;
    sum.ledge_trap_total += ledge_trap_total;
    sum.angel_avoid_successes += angel_avoid_successes;
    sum.angel_avoid_total += angel_avoid_total;
    sum.neutral_hits_landed += neutral_hits_landed;
    sum.stocks_taken += stocks_taken;
    sum.openings_won += openings_won;
    sum.openings_lost += openings_lost;
    add_counts(&mut sum.openings_won_by_reason, openings_won_by_reason);
    add_counts(&mut sum.openings_lost_by_reason, openings_lost_by_reason);
    add_counts(&mut sum.openings_won_by_move, openings_won_by_move);
    add_counts(&mut sum.openings_lost_by_move, openings_lost_by_move);
    sum.openings_won_by_reversal += openings_won_by_reversal;
    sum.openings_lost_by_reversal += openings_lost_by_reversal;
    sum.damage_dealt_on_openings += damage_dealt_on_openings;
    sum.damage_leak_on_openings += damage_leak_on_openings;
    sum.openings_converted_to_kill += openings_converted_to_kill;
    sum.kill_combos += kill_combos;
    sum.kill_combo_hits += kill_combo_hits;
    sum.kill_combo_damage += kill_combo_damage;
    sum.z_cancel_successes += z_cancel_successes;
    sum.z_cancel_attempts += z_cancel_attempts;
    add_counts(&mut sum.attacks.neutral, &attacks.neutral);
    add_counts(&mut sum.attacks.combo, &attacks.combo);
    add_counts(&mut sum.attacks.finisher, &attacks.finisher);
    add_counts(&mut sum.attacks.other, &attacks.other);
    add_counts(&mut sum.micro_stats, micro_stats);
}

fn stats_for_game(game: &GameToCombine<'_>) -> CombinedStats {
    let GameToCombine {
        match_details,
        stats,
        port,
    } = *game;
    let players = &match_details.players;
    let opponent = players.iter().find(|p| p.port != port);
    let (2, true, Some(opponent)) = (
        players.len(),
        players.iter().any(|p| p.port == port),
        opponent,
    ) else {
        return CombinedStats {
            skipped_games: 1,
            ..CombinedStats::default()
        };
    };

    let decided = !match_details.uneven_stock_start;
    let mut result = CombinedStats {
        total_games: 1,
        wins: u32::from(decided && match_details.winner_port == Some(port)),
        losses: u32::from(decided && match_details.winner_port == Some(opponent.port)),
        ..CombinedStats::default()
    };

    let Some(own) = stats.and_then(|stats| stats.get(&port)) else {
        return result;
    };
    result.angel_avoid_successes = own.angel_avoid_successes;
    result.angel_avoid_total = own.angel_avoid_situations;
    result.kill_combos = own.kill_combos;
    result.kill_combo_hits = own.combos_list.iter().map(|c| c.hit_count).sum();
    result.kill_combo_damage = own
        .combos_list
        .iter()
        .map(|c| i64::from(c.end_damage) - i64::from(c.start_damage))
        .sum();
    if let Some(z_cancel) = own.z_cancel {
        result.z_cancel_successes = z_cancel.z_cancel_successes;
        result.z_cancel_attempts = z_cancel.z_cancel_attempts;
    }
    result.micro_stats.clone_from(&own.micro_stats);
    if !supports_neutral_analysis(match_details.stage_id) {
        return result;
    }

    result.analysed_games = 1;
    result.total_frames = match_details.frame_count as u64;
    if let Some(theirs) = stats
        .and_then(|stats| stats.get(&opponent.port))
        .and_then(|theirs| theirs.stage.as_ref())
    {
        result.edge_guard_conversion_kills = theirs
            .recovery_situations
            .saturating_sub(theirs.recovery_successes);
        result.edge_guard_conversion_total = theirs.recovery_situations;
    }
    if let Some(stage) = &own.stage {
        result.recovery_successes = stage.recovery_successes;
        result.recovery_total = stage.recovery_situations;
        result.edge_guard_effectiveness_sum = i64::from(stage.edge_guard_effectiveness_sum);
        result.edge_guard_effectiveness_count = stage.edge_guard_effectiveness_count;
        result.ledge_getup_successes = stage.ledge_getup_successes;
        result.ledge_getup_total = stage.ledge_getup_situations;
        result.ledge_trap_successes = stage.ledge_trap_successes;
        result.ledge_trap_total = stage.ledge_trap_situations;
        result.neutral_hits_landed = stage.neutral_hits_landed;
        result.stocks_taken = stage.stocks_taken;
        result.openings_won = stage.openings_won;
        result.openings_lost = stage.openings_lost;
        result
            .openings_won_by_reason
            .clone_from(&stage.openings_won_by_reason);
        result
            .openings_lost_by_reason
            .clone_from(&stage.openings_lost_by_reason);
        result
            .openings_won_by_move
            .clone_from(&stage.openings_won_by_move);
        result
            .openings_lost_by_move
            .clone_from(&stage.openings_lost_by_move);
        result.openings_won_by_reversal = stage.openings_won_by_reversal;
        result.openings_lost_by_reversal = stage.openings_lost_by_reversal;
        result.damage_dealt_on_openings = stage.damage_dealt_on_openings.into();
        result.damage_leak_on_openings = stage.damage_leak_on_openings.into();
        result.openings_converted_to_kill = stage.openings_converted_to_kill;
    }
    if let Some(AttackDistribution {
        neutral,
        combo,
        finisher,
        other,
    }) = &own.attacks
    {
        result.attacks = CombinedAttacks {
            neutral: neutral.clone().unwrap_or_default(),
            combo: combo.clone(),
            finisher: finisher.clone(),
            other: other.clone(),
        };
    }
    result
}

/// Sums one player's counts over matches. Results can be added with [`merge_stats`].
#[must_use]
pub fn combine_stats<'a>(games: impl IntoIterator<Item = GameToCombine<'a>>) -> CombinedStats {
    let mut total = CombinedStats::default();
    for game in games {
        add(&mut total, &stats_for_game(&game));
    }
    total
}

/// [`CombinedStats`] with its rates. Percentages are 0-100. Anything with nothing to divide by is
/// `None`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct DerivedRates {
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub totals: CombinedStats,
    pub win_rate_pct: Option<f64>,
    pub recovery_pct: Option<f64>,
    /// Average edge guard effectiveness score (-50..100).
    pub edge_guard_effectiveness_avg: Option<f64>,
    pub edge_guard_conversion_pct: Option<f64>,
    pub ledge_getup_pct: Option<f64>,
    pub ledge_trap_pct: Option<f64>,
    pub angel_avoid_pct: Option<f64>,
    pub neutral_hits_per_stock: Option<f64>,
    /// Share of all openings that this player won.
    pub opening_share: Option<f64>,
    pub reversal_won_pct: Option<f64>,
    pub reversal_lost_pct: Option<f64>,
    pub damage_per_opening: Option<f64>,
    pub leak_per_opening: Option<f64>,
    pub conversion_to_kill_pct: Option<f64>,
    pub z_cancel_pct: Option<f64>,
    /// Minutes of analysed play.
    pub total_minutes: f64,
    /// Openings by either player.
    pub openings_per_minute: Option<f64>,
}

const FRAMES_PER_MINUTE: f64 = 60.0 * 60.0;

fn ratio(num: f64, den: f64) -> Option<f64> {
    (den > 0.0).then_some(num / den)
}

fn percent(num: f64, den: f64) -> Option<f64> {
    (den > 0.0).then_some((num / den) * 100.0)
}

#[must_use]
pub fn compute_rates(s: &CombinedStats) -> DerivedRates {
    let f = f64::from;
    let total_minutes = s.total_frames as f64 / FRAMES_PER_MINUTE;
    DerivedRates {
        totals: s.clone(),
        win_rate_pct: percent(f(s.wins), f(s.wins) + f(s.losses)),
        recovery_pct: percent(f(s.recovery_successes), f(s.recovery_total)),
        edge_guard_effectiveness_avg: ratio(
            s.edge_guard_effectiveness_sum as f64,
            f(s.edge_guard_effectiveness_count),
        ),
        edge_guard_conversion_pct: percent(
            f(s.edge_guard_conversion_kills),
            f(s.edge_guard_conversion_total),
        ),
        ledge_getup_pct: percent(f(s.ledge_getup_successes), f(s.ledge_getup_total)),
        ledge_trap_pct: percent(f(s.ledge_trap_successes), f(s.ledge_trap_total)),
        angel_avoid_pct: percent(f(s.angel_avoid_successes), f(s.angel_avoid_total)),
        neutral_hits_per_stock: ratio(f(s.neutral_hits_landed), f(s.stocks_taken)),
        opening_share: percent(f(s.openings_won), f(s.openings_won) + f(s.openings_lost)),
        reversal_won_pct: percent(f(s.openings_won_by_reversal), f(s.openings_won)),
        reversal_lost_pct: percent(f(s.openings_lost_by_reversal), f(s.openings_lost)),
        damage_per_opening: ratio(s.damage_dealt_on_openings as f64, f(s.openings_won)),
        leak_per_opening: ratio(s.damage_leak_on_openings as f64, f(s.openings_won)),
        conversion_to_kill_pct: percent(f(s.openings_converted_to_kill), f(s.openings_won)),
        z_cancel_pct: percent(f(s.z_cancel_successes), f(s.z_cancel_attempts)),
        total_minutes,
        openings_per_minute: ratio(f(s.openings_won) + f(s.openings_lost), total_minutes),
    }
}

/// How much of the openings won and lost one reason accounts for.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ReasonDifferential {
    pub reason: NeutralOpeningReason,
    pub won_pct: Option<f64>,
    pub lost_pct: Option<f64>,
    /// `won_pct - lost_pct`. Positive favours the followed player.
    pub differential: Option<f64>,
}

const REASON_ORDER: [NeutralOpeningReason; 16] = {
    use NeutralOpeningReason as R;
    [
        R::WhiffPunish,
        R::StuffedStartup,
        R::UnsafeHit,
        R::MissedZCancel,
        R::ShieldPressure,
        R::ShieldPunish,
        R::RollPunish,
        R::LandingLag,
        R::LedgePunish,
        R::TechChase,
        R::JumpPunish,
        R::AirHit,
        R::StandingHit,
        R::Trade,
        R::Reversal,
        R::Unknown,
    ]
};

/// For each way of opening someone up, its share of the openings won against its share of those
/// lost.
#[must_use]
pub fn compute_reason_differentials(s: &CombinedStats) -> Vec<ReasonDifferential> {
    let share = |counts: &OpeningReasonCounts, reason, total| {
        percent(
            f64::from(counts.get(&reason).copied().unwrap_or(0)),
            f64::from(total),
        )
    };
    REASON_ORDER
        .into_iter()
        .map(|reason| {
            let won_pct = share(&s.openings_won_by_reason, reason, s.openings_won);
            let lost_pct = share(&s.openings_lost_by_reason, reason, s.openings_lost);
            ReasonDifferential {
                reason,
                won_pct,
                lost_pct,
                differential: won_pct.zip(lost_pct).map(|(won, lost)| won - lost),
            }
        })
        .collect()
}
