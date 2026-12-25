//! Raw counters for one player in one match.

use std::collections::BTreeMap;

use rmgr::{get_seated_ports, PortIndex};

use crate::aerial_landings::{
    compute_aerial_landings, has_timed_z_cancel, supports_aerial_landings, AerialLandingOutcome,
};
use crate::angel_invincibility::{
    compute_angel_invincibility_events, compute_angel_invincibility_stats,
};
use crate::attack_log::{attack_distribution, compute_attacks, AttackDistribution};
use crate::classified_situations::{
    compute_classified_situations, edge_guard_effectiveness_score, hopeless_entered_frame_indices,
};
use crate::combos::compute_kill_combos;
use crate::edge_guard::{compute_edge_guard_events, compute_edge_guard_stats};
use crate::game::Game;
use crate::ledge_trap::{compute_ledge_trap_events, compute_ledge_trap_stats};
use crate::micro_stats::{compute_micro_stats, MicroStatCounts};
use crate::neutral_hits::{
    compute_neutral_hit_events, compute_neutral_hits_stats, NeutralOpeningReason,
};
use crate::neutral_moves::NeutralMoveId;

/// Opening counts by why the opponent was caught.
pub type OpeningReasonCounts = BTreeMap<NeutralOpeningReason, u32>;

/// Opening counts by the move that landed.
pub type OpeningMoveCounts = BTreeMap<NeutralMoveId, u32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct KillComboSummary {
    pub hit_count: u32,
    pub start_damage: u32,
    pub end_damage: u32,
}

/// The counters that need a stage with neutral analysis.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct StageCounters {
    pub recovery_situations: u32,
    pub recovery_successes: u32,
    /// The sum of the effectiveness scores of the situations this port edge-guarded.
    pub edge_guard_effectiveness_sum: i32,
    /// How many situations are in that sum: divide to get the average.
    pub edge_guard_effectiveness_count: u32,
    pub ledge_getup_situations: u32,
    pub ledge_getup_successes: u32,
    pub ledge_trap_situations: u32,
    pub ledge_trap_successes: u32,
    pub neutral_hits_landed: u32,
    pub stocks_taken: u32,
    /// Neutral openings this port won: it landed the initiating hit or grab.
    pub openings_won: u32,
    /// Neutral openings this port conceded.
    pub openings_lost: u32,
    pub openings_won_by_reason: OpeningReasonCounts,
    pub openings_lost_by_reason: OpeningReasonCounts,
    pub openings_won_by_move: OpeningMoveCounts,
    /// By the opponent's move that opened this port up.
    pub openings_lost_by_move: OpeningMoveCounts,
    /// Openings won that reversed an active disadvantage or scramble.
    pub openings_won_by_reversal: u32,
    pub openings_lost_by_reversal: u32,
    /// Total damage dealt across the openings this port won.
    pub damage_dealt_on_openings: u32,
    /// Total damage taken while holding the advantage on openings this port won.
    pub damage_leak_on_openings: u32,
    /// Openings won that were converted all the way to a kill.
    pub openings_converted_to_kill: u32,
}

/// Aerials landed with landing lag to cancel, and how many were cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ZCancelCounters {
    pub z_cancel_attempts: u32,
    pub z_cancel_successes: u32,
}

/// One port's counters. `S` is [`StageCounters`], or an `Option` of it where they may not have
/// been computed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Counters<S> {
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub stage: S,
    pub angel_avoid_situations: u32,
    pub angel_avoid_successes: u32,
    pub kill_combos: u32,
    pub combos_list: Vec<KillComboSummary>,
    /// `None` if this port's landings are not analysed.
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub z_cancel: Option<ZCancelCounters>,
    /// The attacks this port threw, by what they were used for.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub attacks: Option<AttackDistribution>,
    /// Secondary stats.
    pub micro_stats: MicroStatCounts,
}

/// Every counter, zero where there was nothing to count.
pub type RawCounters = Counters<StageCounters>;

/// Counters that are all zero.
#[must_use]
pub fn create_empty_counters() -> RawCounters {
    RawCounters::default()
}

/// The counters of one port of a 1v1 match. All zero for any other match or port.
#[must_use]
pub fn compute_raw_counters_for_port(game: &Game<'_>, port: PortIndex) -> RawCounters {
    let replay = game.replay();
    let seated = get_seated_ports(replay);
    if seated.len() != 2 || !seated.contains(&port) {
        return create_empty_counters();
    }

    // Situations that could not be survived when they began are left out of the recovery counts.
    let situations = compute_classified_situations(game);
    let hopeless = hopeless_entered_frame_indices(situations);
    let edge = compute_edge_guard_stats(compute_edge_guard_events(game), port, Some(&hopeless));
    let ledge = compute_ledge_trap_stats(compute_ledge_trap_events(game), port);
    let angel = compute_angel_invincibility_stats(&compute_angel_invincibility_events(game), port);
    let neutral = compute_neutral_hits_stats(game, port);

    let mut stage = StageCounters {
        recovery_situations: edge.recovery_situations,
        recovery_successes: edge.recovery_successes,
        ledge_getup_situations: ledge.ledge_getup_situations,
        ledge_getup_successes: ledge.ledge_getup_successes,
        ledge_trap_situations: ledge.ledge_trap_situations,
        ledge_trap_successes: ledge.ledge_trap_successes,
        neutral_hits_landed: neutral.total_hits_landed,
        stocks_taken: neutral.stocks_taken,
        ..StageCounters::default()
    };
    for score in situations
        .iter()
        .filter(|s| s.edge_guarding_port == port)
        .filter_map(edge_guard_effectiveness_score)
    {
        stage.edge_guard_effectiveness_sum += score;
        stage.edge_guard_effectiveness_count += 1;
    }
    for event in compute_neutral_hit_events(game) {
        if event.attacker_port == port {
            stage.openings_won += 1;
            *stage
                .openings_won_by_reason
                .entry(event.reason)
                .or_insert(0) += 1;
            if let Some(move_id) = event.attacker_move {
                *stage.openings_won_by_move.entry(move_id).or_insert(0) += 1;
            }
            stage.openings_won_by_reversal += u32::from(event.is_reversal);
            stage.damage_dealt_on_openings += event.total_damage_dealt;
            stage.damage_leak_on_openings += event.damage_taken_during_advantage;
            stage.openings_converted_to_kill += u32::from(event.converted_to_kill);
        } else if event.victim_port == port {
            stage.openings_lost += 1;
            *stage
                .openings_lost_by_reason
                .entry(event.reason)
                .or_insert(0) += 1;
            if let Some(move_id) = event.attacker_move {
                *stage.openings_lost_by_move.entry(move_id).or_insert(0) += 1;
            }
            stage.openings_lost_by_reversal += u32::from(event.is_reversal);
        }
    }

    let combos_list: Vec<KillComboSummary> = compute_kill_combos(game)
        .iter()
        .filter(|c| c.attacker_port == port)
        .map(|c| KillComboSummary {
            hit_count: c.hit_count,
            start_damage: c.start_damage,
            end_damage: c.end_damage,
        })
        .collect();

    let z_cancel =
        (has_timed_z_cancel(replay) && supports_aerial_landings(replay, port)).then(|| {
            let landings = compute_aerial_landings(game)
                .iter()
                .filter(|l| l.port == port && l.counts_for_z_cancel_rate);
            ZCancelCounters {
                z_cancel_attempts: landings.clone().count() as u32,
                z_cancel_successes: landings
                    .filter(|l| l.outcome == AerialLandingOutcome::ZCancelled)
                    .count() as u32,
            }
        });

    RawCounters {
        stage,
        angel_avoid_situations: angel.avoid_situations,
        angel_avoid_successes: angel.avoid_successes,
        kill_combos: combos_list.len() as u32,
        combos_list,
        z_cancel,
        attacks: Some(attack_distribution(compute_attacks(game), port)),
        micro_stats: compute_micro_stats(replay, port),
    }
}
