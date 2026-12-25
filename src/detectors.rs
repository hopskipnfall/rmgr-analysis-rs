//! Single detectors, for running one by itself.

pub use crate::action_states::{
    get_death_direction, is_any_clang_state, is_any_tech_state, is_clang_recoil_state,
    is_clang_state, is_dash_attack_state, is_dash_or_run_state, is_dizzy_state, is_dk_charging,
    is_dsmash_state, is_dtilt_state, is_egg_encased_state, is_fire_fox_flight_state,
    is_fsmash_state, is_grabbed_state, is_ground_tech_in_place_state, is_idle_state,
    is_jump_action_state, is_ledge_attack_state, is_light_landing_state, is_missed_tech_state,
    is_normal_roll_state, is_quick_attack_landing_state, is_quick_attack_state,
    is_quick_ledge_attack_state, is_revive_state, is_roll_forward, is_samus_charging,
    is_shield_break_action_state, is_shield_break_fly_state, is_shield_drop_state, is_sleep_state,
    is_slow_ledge_attack_state, is_special_landing_lag_state, is_special_state, is_taunt_state,
    is_tech_in_place_state, is_teeter_state, is_turn_state, is_usmash_state, is_utilt_state,
    is_vulnerable_stun_state, is_walk_state, is_yoshi_shield_invincible_state, DeathDirection,
    REVIVE2_ACTION_STATE_ID, SHIELD_BREAK_FLY_ACTION_STATE_ID,
};
pub use crate::aerial_landings::{
    compute_aerial_landings, has_timed_z_cancel, supports_aerial_landings, AerialLanding,
    AerialLandingOutcome, AerialMoveId,
};
pub use crate::angel_invincibility::{
    compute_angel_invincibility_events, compute_angel_invincibility_stats, AngelInvincibilityEvent,
    AngelInvincibilityEventKind, AngelInvincibilityStats, POST_DROP_INVULNERABILITY_FRAMES,
};
pub use crate::attack_log::{
    attack_distribution, compute_attacks, AdvantageAtStart, Attack, AttackCounts,
    AttackDistribution, AttackMoveId, AttackResult, AttackRole, FinishKind,
};
pub use crate::character_meta::{
    compute_jigglypuff_fthrow_events, compute_jigglypuff_fthrow_stats,
    compute_shield_pressure_events, compute_shield_pressure_stats,
    get_jigglypuff_fthrow_situations, get_shield_pressure_situations, has_character_meta,
    JigglypuffFThrowEvent, JigglypuffFThrowEventKind, JigglypuffFThrowOutcome,
    JigglypuffFThrowSituation, JigglypuffFThrowStats, ShieldPressureEvent, ShieldPressureEventKind,
    ShieldPressureOutcome, ShieldPressureSituation, ShieldPressureStats,
    FTHROW_GRACE_WINDOW_FRAMES, SHIELD_PRESSURE_GRACE_WINDOW_FRAMES,
};
pub use crate::classified_situations::{
    average_edge_guard_effectiveness, compute_classified_situation_events,
    compute_classified_situations, edge_guard_effectiveness_grade, edge_guard_effectiveness_score,
    edge_guard_effectiveness_tier, hopeless_entered_frame_indices, ClassifiedSituation,
    ClassifiedSituationEvent, ClassifiedSituationEventKind, EdgeGuardEffectivenessGrade,
    EdgeGuardEffectivenessScores, EdgeGuardEffectivenessTier, SituationCategory,
    EDGE_GUARD_EFFECTIVENESS_SCORE,
};
pub use crate::combos::{
    compute_combo_escape_gaps, compute_combos, compute_kill_combos, compute_roll_escape_gaps,
    count_attacks, join_combos_across_gaps, Combo, ComboEscapeGap, KillCombo, COMBO_GAP_MAX_FRAMES,
    COMBO_JUMP_LEAD_IN_FRAMES,
};
pub use crate::controller_input::{
    analysis_input, is_applied_input_derivable, is_cpu_port, raw_coverage, select_displayed_input,
    AnalysisInput, AnalysisInputStatus, DisplayedInput, InputNote, InputViewMode, RawCoverage,
    APPLIED_STICK_MAX, RAW_STICK_MAX,
};
pub use crate::desync_heuristic::{
    assess_desync, can_assess_desync, is_vanilla_smash64, DesyncAssessment, DesyncSignal,
    DesyncVerdict, DESYNC_MIN_FRAMES,
};
pub use crate::di::{
    calculate_di_frames, calculate_hit_di, calculate_hitlag_frames, check_di_activation,
    classify_di_cardinal, classify_di_relative, di_stick_displacement_factor,
    extract_all_hits_with_di, DiCardinalDirection, DiDisplacement, DiInputUnavailable, DiPosition,
    DiRelativeDirection, DiSingleStickInput, DiTheoreticalDisplacement, GameRegionVersion,
    HitDiResult, HitlagOptions, HitlagTargetState, DI_DEADZONE_STICK, DI_MIN_MAGNITUDE,
    DI_STICK_MAX,
};
pub use crate::edge_guard::{
    compute_edge_guard_events, compute_edge_guard_stats, is_hitstun_state, EdgeGuardEvent,
    EdgeGuardEventKind, EdgeGuardStats,
};
pub use crate::edge_guard_situations::{
    find_edge_guard_situations, jumps_at_recovery_start, EdgeGuardSituation,
    RecoveryTrajectoryPoint, SituationOutcome,
};
pub use crate::game_stats::{
    compute_raw_counters_for_port, create_empty_counters, Counters, KillComboSummary,
    OpeningMoveCounts, OpeningReasonCounts, RawCounters, StageCounters, ZCancelCounters,
};
pub use crate::ledge_trap::{
    compute_ledge_trap_events, compute_ledge_trap_stats, LedgeTrapEvent, LedgeTrapEventKind,
    LedgeTrapStats,
};
pub use crate::match_format::{
    format_for, recorded_rules, replay_format, rom_region, MatchFormat, RomRegion, Rules,
};
pub use crate::match_timeline::{
    classify_match_frames, compute_advantage_timeline, find_stock_loss_frames, AdvantageSpan,
    FrameClassification, StockLossMarker, StockLossSide,
};
pub use crate::micro_stats::{compute_micro_stats, MicroStatCounts, MicroStatId};
pub use crate::neutral_heatmap::{collect_heatmap_points, HeatmapPoint, HeatmapPoints};
pub use crate::neutral_hits::{
    classify_neutral_opening, compute_neutral_hit_events, compute_neutral_hits_per_stock,
    compute_neutral_hits_stats, NeutralHitEvent, NeutralHitsStats, NeutralInteractionOutcome,
    NeutralOpeningClassification, NeutralOpeningReason, NeutralOpeningZone, VictimSpot,
    NEUTRAL_RESET_FRAMES, REVERSAL_MAX_ACTIONABLE_FRAMES,
};
pub use crate::neutral_moves::{
    classify_action_state_to_move, is_missed_z_cancel_state, missed_z_cancel_aerial_move, HitType,
    NeutralMoveId,
};
pub use crate::recovery_verdicts::{
    compute_recovery_verdict_frames, compute_recovery_verdict_spans, RecoveryVerdictEventKind,
    RecoveryVerdictFrame, VerdictSpan,
};
