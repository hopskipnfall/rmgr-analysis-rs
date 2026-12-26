//! The whole analysis of one match: what applies to it, what happened and how each player did.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use rmgr::{get_seated_ports, is_dead_state, PortIndex, Replay};

use crate::action_states::{get_death_direction, DeathDirection};
use crate::aerial_landings::{
    compute_aerial_landings, has_timed_z_cancel, supports_aerial_landings, AerialLandingOutcome,
    AerialMoveId,
};
use crate::analysis_version::ANALYSIS_VERSION;
use crate::attack_log::{compute_attacks, Attack, AttackMoveId, FinishKind};
use crate::classified_situations::{compute_classified_situations, SituationCategory};
use crate::combos::{
    compute_combo_escape_gaps, compute_combos, compute_roll_escape_gaps, count_attacks,
    ComboEscapeGap, COMBO_GAP_MAX_FRAMES,
};
use crate::controller_input::{analysis_input, AnalysisInputStatus};
use crate::desync_heuristic::{
    assess_desync, is_vanilla_smash64, DesyncAssessment, DesyncSignal, DesyncVerdict,
    DESYNC_MIN_FRAMES,
};
use crate::di::{extract_all_hits_with_di, DiCardinalDirection, DiRelativeDirection};
use crate::edge_guard::EdgeGuardEventKind;
use crate::edge_guard_situations::jumps_at_recovery_start;
use crate::game::Game;
use crate::game_stats::{compute_raw_counters_for_port, Counters, StageCounters};
use crate::ledge_trap::{compute_ledge_trap_events, LedgeTrapEventKind};
use crate::match_details::{describe_match, MatchDetails};
use crate::match_end::last_stock_loss_unrecorded;
use crate::match_timeline::{
    compute_advantage_timeline, find_stock_loss_frames, AdvantageSpan, StockLossSide,
};
use crate::neutral_hits::{
    compute_neutral_hit_events, NeutralHitEvent, NeutralInteractionOutcome, NeutralOpeningReason,
    NeutralOpeningZone,
};
use crate::neutral_moves::{HitType, NeutralMoveId};
use crate::recovery_heuristics::{RecoveryVerdict, SUPPORTED_CHARACTERS};
use crate::stage_geometry::supports_neutral_analysis;

/// Why a part of the analysis does not apply to a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum UnsupportedReason {
    #[cfg_attr(feature = "serde", serde(rename = "not-1v1"))]
    Not1v1,
    Stage,
    Fighter,
    Game,
    Settings,
    TooShort,
    /// Neither player's game input is known: a CPU, or a Remix D-pad setting.
    Input,
}

/// Whether a part applies to a match. As JSON: `{supported: true}`, or `{supported: false,
/// reason}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(into = "SupportJson", try_from = "SupportJson")
)]
pub enum PartSupport {
    Supported,
    Unsupported { reason: UnsupportedReason },
}

/// Whether a part applies, and to which players, by the fighter they use. As JSON:
/// `{supported: true, ports}`, or `{supported: false, reason}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(into = "SupportJson", try_from = "SupportJson")
)]
pub enum FighterSupport {
    Supported { ports: Vec<PortIndex> },
    Unsupported { reason: UnsupportedReason },
}

impl PartSupport {
    #[must_use]
    pub const fn is_supported(self) -> bool {
        matches!(self, Self::Supported)
    }
}

impl FighterSupport {
    #[must_use]
    pub const fn is_supported(&self) -> bool {
        matches!(self, Self::Supported { .. })
    }

    /// Empty if unsupported.
    #[must_use]
    pub fn ports(&self) -> &[PortIndex] {
        match self {
            Self::Supported { ports } => ports,
            Self::Unsupported { .. } => &[],
        }
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
struct SupportJson {
    supported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ports: Option<Vec<PortIndex>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<UnsupportedReason>,
}

#[cfg(feature = "serde")]
impl From<PartSupport> for SupportJson {
    fn from(support: PartSupport) -> Self {
        let reason = match support {
            PartSupport::Supported => None,
            PartSupport::Unsupported { reason } => Some(reason),
        };
        Self {
            supported: reason.is_none(),
            ports: None,
            reason,
        }
    }
}

#[cfg(feature = "serde")]
impl TryFrom<SupportJson> for PartSupport {
    type Error = &'static str;

    fn try_from(json: SupportJson) -> Result<Self, Self::Error> {
        match (json.supported, json.reason) {
            (true, _) => Ok(Self::Supported),
            (false, Some(reason)) => Ok(Self::Unsupported { reason }),
            (false, None) => Err("unsupported without a reason"),
        }
    }
}

#[cfg(feature = "serde")]
impl From<FighterSupport> for SupportJson {
    fn from(support: FighterSupport) -> Self {
        let (ports, reason) = match support {
            FighterSupport::Supported { ports } => (Some(ports), None),
            FighterSupport::Unsupported { reason } => (None, Some(reason)),
        };
        Self {
            supported: reason.is_none(),
            ports,
            reason,
        }
    }
}

#[cfg(feature = "serde")]
impl TryFrom<SupportJson> for FighterSupport {
    type Error = &'static str;

    fn try_from(json: SupportJson) -> Result<Self, Self::Error> {
        match (json.supported, json.ports, json.reason) {
            (true, Some(ports), _) => Ok(Self::Supported { ports }),
            (false, _, Some(reason)) => Ok(Self::Unsupported { reason }),
            _ => Err("neither ports nor a reason"),
        }
    }
}

/// Which parts of the analysis apply to a match.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct MatchSupport {
    pub neutral_hits: PartSupport,
    pub edge_guards: PartSupport,
    pub ledge_traps: PartSupport,
    pub combos: PartSupport,
    pub combo_gaps: PartSupport,
    pub stock_losses: PartSupport,
    pub stats: PartSupport,
    /// The desync check is validated only for Smash 64 itself, 1v1, 30 s or longer.
    pub desync: PartSupport,
    /// The reachability verdicts on edge guards, for the recovering fighters listed.
    pub recovery_verdicts: FighterSupport,
    /// Aerial landings and the Z-cancel counters.
    pub aerial_landings: FighterSupport,
    /// [`MatchAnalysis::attacks`]. What needs the timeline is left out of them on other stages.
    pub attacks: PartSupport,
    pub timeline: PartSupport,
    /// [`PlayEvent::HitDi`], for hits taken by the players listed.
    pub di: FighterSupport,
}

/// The parts of the analysis that [`analyze_match`] can be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum AnalysisPart {
    NeutralHits,
    Combos,
    ComboGaps,
    EdgeGuards,
    LedgeTraps,
    StockLosses,
    AerialLandings,
    HitDi,
    Attacks,
    Timeline,
    Stats,
    Desync,
}

impl AnalysisPart {
    pub const ALL: [Self; 12] = [
        Self::NeutralHits,
        Self::Combos,
        Self::ComboGaps,
        Self::EdgeGuards,
        Self::LedgeTraps,
        Self::StockLosses,
        Self::AerialLandings,
        Self::HitDi,
        Self::Attacks,
        Self::Timeline,
        Self::Stats,
        Self::Desync,
    ];
}

/// What [`analyze_match`] should work out. The default is everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnalyzeOptions {
    /// Everything if `None`; only the match and what it supports if empty.
    pub parts: Option<BTreeSet<AnalysisPart>>,
}

impl AnalyzeOptions {
    /// Asks for these parts alone.
    #[must_use]
    pub fn only(parts: impl IntoIterator<Item = AnalysisPart>) -> Self {
        Self {
            parts: Some(parts.into_iter().collect()),
        }
    }
}

/// The kind of a [`PlayEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum PlayEventKind {
    NeutralHit,
    Combo,
    EdgeGuard,
    LedgeTrap,
    StockLoss,
    ComboGap,
    AerialLanding,
    HitDi,
}

/// How an edge guard ended, from the recovering player's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum EdgeGuardOutcome {
    RecoverySuccess,
    RecoveryFailure,
    /// The match ended before the recovering player's fate was known.
    Unresolved,
}

/// How a ledge trap ended, from the ledge player's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum LedgeTrapOutcome {
    GetupSuccess,
    GetupFailure,
    /// The match ended with neither losing a stock.
    Unresolved,
}

/// What a combo gap followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum ComboGapSource {
    /// Between two combos.
    Combo,
    /// After a roll, before getting hit.
    Roll,
}

/// One neutral opening and the exchange that followed it: a [`NeutralHitEvent`] positioned by
/// frame index alone.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct NeutralHitPlay {
    /// Indices into the replay's frames, both inclusive.
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    /// Who landed the opening.
    pub attacker_port: PortIndex,
    pub victim_port: PortIndex,
    pub hit_type: HitType,
    pub reason: NeutralOpeningReason,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub reason_detail: Option<Cow<'static, str>>,
    /// The move the attacker opened with.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub attacker_move: Option<NeutralMoveId>,
    /// Item or weapon kind name, when `attacker_move` came from a projectile.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub attacker_projectile_kind: Option<Cow<'static, str>>,
    /// The victim's move involved in getting opened up.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub victim_move: Option<NeutralMoveId>,
    /// The opening reversed an active disadvantage or scramble.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub is_reversal: bool,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub victim_zone: Option<NeutralOpeningZone>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub victim_cornered: bool,
    /// Who came out ahead.
    pub winner_port: PortIndex,
    pub total_hits_landed: u32,
    /// Hits before the victim was first edge-guarded or ledge-trapped.
    pub pre_situation_hits: u32,
    /// Hits after that. The two add up to `total_hits_landed`.
    pub situation_hits: u32,
    /// Each player's damage just before the opening hit.
    pub attacker_start_damage: u32,
    pub victim_start_damage: u32,
    pub total_damage_dealt: u32,
    pub damage_taken_during_advantage: u32,
    pub converted_to_edge_guard: bool,
    pub converted_to_ledge_trap: bool,
    /// The attacker took the victim's stock. False when the attacker is the one who lost a stock.
    pub converted_to_kill: bool,
    pub outcome: NeutralInteractionOutcome,
    pub opening_end_frame_index: usize,
    pub last_hit_frame_index: usize,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub edge_guard_start_frame_index: Option<usize>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub edge_guard_end_frame_index: Option<usize>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub ledge_trap_start_frame_index: Option<usize>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub ledge_trap_end_frame_index: Option<usize>,
    /// When the stock was lost.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub kill_frame_index: Option<usize>,
}

impl From<&NeutralHitEvent> for NeutralHitPlay {
    fn from(event: &NeutralHitEvent) -> Self {
        let NeutralHitEvent {
            frame: _,
            frame_index,
            end_frame: _,
            end_frame_index,
            attacker_port,
            victim_port,
            hit_type,
            reason,
            ref reason_detail,
            attacker_move,
            ref attacker_projectile_kind,
            victim_move,
            is_reversal,
            victim_zone,
            victim_cornered,
            winner_port,
            total_hits_landed,
            pre_situation_hits,
            situation_hits,
            attacker_start_damage,
            victim_start_damage,
            total_damage_dealt,
            damage_taken_during_advantage,
            converted_to_edge_guard,
            converted_to_ledge_trap,
            converted_to_kill,
            outcome,
            opening_end_frame_index,
            last_hit_frame_index,
            edge_guard_start_frame_index,
            edge_guard_end_frame_index,
            ledge_trap_start_frame_index,
            ledge_trap_end_frame_index,
            kill_frame_index,
        } = *event;
        Self {
            start_frame_index: frame_index,
            end_frame_index,
            attacker_port,
            victim_port,
            hit_type,
            reason,
            reason_detail: reason_detail.clone(),
            attacker_move,
            attacker_projectile_kind: attacker_projectile_kind.clone(),
            victim_move,
            is_reversal,
            victim_zone,
            victim_cornered,
            winner_port,
            total_hits_landed,
            pre_situation_hits,
            situation_hits,
            attacker_start_damage,
            victim_start_damage,
            total_damage_dealt,
            damage_taken_during_advantage,
            converted_to_edge_guard,
            converted_to_ledge_trap,
            converted_to_kill,
            outcome,
            opening_end_frame_index,
            last_hit_frame_index,
            edge_guard_start_frame_index,
            edge_guard_end_frame_index,
            ledge_trap_start_frame_index,
            ledge_trap_end_frame_index,
            kill_frame_index,
        }
    }
}

/// A true combo: the combo meter never reset.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ComboPlay {
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    /// The last frame the victim was still being comboed; a kill ends later, at
    /// `end_frame_index`.
    pub combo_end_frame_index: usize,
    pub attacker_port: PortIndex,
    pub victim_port: PortIndex,
    /// Hits on the combo meter.
    pub hit_count: u32,
    /// Attacks thrown, counting a multi-hit attack once.
    pub attack_count: u32,
    pub start_damage: u32,
    pub end_damage: u32,
    pub damage_dealt: u32,
    pub killed: bool,
}

/// One edge-guard situation. It is also the recovery: `recovering_port` recovers while
/// `edge_guarding_port` guards.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct EdgeGuardPlay {
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    pub recovering_port: PortIndex,
    pub edge_guarding_port: PortIndex,
    pub outcome: EdgeGuardOutcome,
    pub category: SituationCategory,
    /// Whether the stage or ledge could be reached from the start. `None` if not computed.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub entry_verdict: Option<RecoveryVerdict>,
    /// Where the recovering fighter was at the start, in world units.
    pub start_x: f64,
    pub start_y: f64,
    /// Jumps they had left at the start.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub jumps_remaining: Option<u8>,
    /// Their damage at the start.
    pub recovering_damage: u32,
    /// The verdict after a jump during the situation. `None` if there was none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub jump_verdict: Option<RecoveryVerdict>,
    /// Damage the edge guarder dealt during the situation.
    pub damage_dealt: u32,
    pub edge_guarder_held_ledge: bool,
    pub edge_guarder_was_hit: bool,
    /// `None` when unresolved.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub missed_ledge_hog: Option<bool>,
    /// `None` when unresolved.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub accidental_save: Option<bool>,
}

/// One ledge trap. It is also the getup: `ledge_port` gets up while `trap_port` traps.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct LedgeTrapPlay {
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    pub ledge_port: PortIndex,
    pub trap_port: PortIndex,
    pub outcome: LedgeTrapOutcome,
    pub damage_at_entry: u32,
    pub is_under_100: bool,
}

/// A lost stock.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct StockLossPlay {
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    /// Who lost the stock.
    pub port: PortIndex,
    pub opponent_port: PortIndex,
    /// Their damage when they died.
    pub damage_percent: u32,
    /// `None` if the recording does not show the death, as is usual for the stock that ends a
    /// match.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub death_direction: Option<DeathDirection>,
    /// The opponent's finisher that took this stock, if one did. Only present when
    /// [`AnalysisPart::Attacks`] is asked for too.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub finisher: Option<StockFinisher>,
}

/// The attack that took a stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct StockFinisher {
    #[cfg_attr(feature = "serde", serde(rename = "move"))]
    pub move_id: AttackMoveId,
    pub start_frame_index: usize,
    pub finish: FinishKind,
}

/// A damaging hit and what the victim's stick did during its hitlag.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct HitDiPlay {
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    pub attacker_port: PortIndex,
    pub victim_port: PortIndex,
    pub damage_dealt: u32,
    pub start_damage: u32,
    pub end_damage: u32,
    pub hitlag_frames: u32,
    pub is_electric: bool,
    /// DI inputs the game registered during hitlag.
    pub input_count: u32,
    pub activation_frame_indices: Vec<usize>,
    /// How far DI moved them during hitlag, in world units.
    pub displacement_x: f64,
    pub displacement_y: f64,
    pub direction: DiCardinalDirection,
    pub direction_from_attacker: DiRelativeDirection,
}

/// Frames where the victim could have acted to get away.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct ComboGapPlay {
    pub start_frame_index: usize,
    pub end_frame_index: usize,
    pub attacker_port: PortIndex,
    pub victim_port: PortIndex,
    pub source: ComboGapSource,
    pub actionable_frame_indices: Vec<usize>,
    pub actionable_frame_count: usize,
    /// Where the victim was on the first actionable frame.
    pub anchor_world_x: f64,
    pub anchor_world_y: f64,
    pub anchor_facing_right: bool,
}

/// A landing in the middle of an aerial: an [`AerialLanding`](crate::AerialLanding) as an event.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct AerialLandingPlay {
    /// The frame they landed.
    pub start_frame_index: usize,
    /// The last frame of the landing animation, if one began.
    pub end_frame_index: usize,
    pub port: PortIndex,
    #[cfg_attr(feature = "serde", serde(rename = "move"))]
    pub move_id: AerialMoveId,
    pub outcome: AerialLandingOutcome,
    pub lag_frames: usize,
    pub counts_for_z_cancel_rate: bool,
}

/// Something that happened in a match.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "kind", rename_all = "kebab-case"))]
// Boxing the largest would get in the way of matching on events.
#[allow(clippy::large_enum_variant)]
pub enum PlayEvent {
    NeutralHit(NeutralHitPlay),
    Combo(ComboPlay),
    EdgeGuard(EdgeGuardPlay),
    LedgeTrap(LedgeTrapPlay),
    StockLoss(StockLossPlay),
    ComboGap(ComboGapPlay),
    AerialLanding(AerialLandingPlay),
    HitDi(HitDiPlay),
}

impl PlayEvent {
    #[must_use]
    pub const fn kind(&self) -> PlayEventKind {
        match self {
            Self::NeutralHit(_) => PlayEventKind::NeutralHit,
            Self::Combo(_) => PlayEventKind::Combo,
            Self::EdgeGuard(_) => PlayEventKind::EdgeGuard,
            Self::LedgeTrap(_) => PlayEventKind::LedgeTrap,
            Self::StockLoss(_) => PlayEventKind::StockLoss,
            Self::ComboGap(_) => PlayEventKind::ComboGap,
            Self::AerialLanding(_) => PlayEventKind::AerialLanding,
            Self::HitDi(_) => PlayEventKind::HitDi,
        }
    }

    /// The first and last frame of the event, as indices into the replay's frames.
    const fn span(&self) -> (usize, usize) {
        macro_rules! span {
            ($play:ident) => {
                ($play.start_frame_index, $play.end_frame_index)
            };
        }
        match self {
            Self::NeutralHit(p) => span!(p),
            Self::Combo(p) => span!(p),
            Self::EdgeGuard(p) => span!(p),
            Self::LedgeTrap(p) => span!(p),
            Self::StockLoss(p) => span!(p),
            Self::ComboGap(p) => span!(p),
            Self::AerialLanding(p) => span!(p),
            Self::HitDi(p) => span!(p),
        }
    }

    #[must_use]
    pub const fn start_frame_index(&self) -> usize {
        self.span().0
    }

    /// Inclusive.
    #[must_use]
    pub const fn end_frame_index(&self) -> usize {
        self.span().1
    }
}

/// One port's counters, without the stage counters on a stage that has no neutral analysis.
pub type PortStats = Counters<Option<StageCounters>>;

/// The analysis of one match.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct MatchAnalysis {
    /// [`ANALYSIS_VERSION`] of the library that made this.
    pub analysis_version: u32,
    /// The parts that were asked for, supported or not.
    pub parts: Vec<AnalysisPart>,
    #[cfg_attr(feature = "serde", serde(rename = "match"))]
    pub match_details: MatchDetails,
    pub supported: MatchSupport,
    /// Sorted by start frame.
    pub events: Vec<PlayEvent>,
    /// Every attack thrown, sorted by start frame. `None` unless the match is 1v1.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub attacks: Option<Vec<Attack>>,
    /// Who had the advantage, over the whole match. `None` without neutral analysis.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub timeline: Option<Vec<AdvantageSpan>>,
    /// `None` unless the match is 1v1.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub stats: Option<BTreeMap<PortIndex, PortStats>>,
    /// Whether the replay seems to have drifted from the original game.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub desync: Option<DesyncResult>,
}

/// [`assess_desync`](crate::detectors::assess_desync)'s answer for a replay it applies to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct DesyncResult {
    pub verdict: DesyncVerdict,
    /// Frame index at which the suspect region starts; it runs to the end of the match.
    pub region_start: usize,
    /// First frame at which a signal fired.
    pub first_fire: Option<usize>,
    pub signals: Vec<DesyncSignal>,
    pub frame_count: usize,
}

const fn part_if(supported: bool, reason: UnsupportedReason) -> PartSupport {
    if supported {
        PartSupport::Supported
    } else {
        PartSupport::Unsupported { reason }
    }
}

/// `ports`, or `reason` if there are none.
fn fighters(ports: Vec<PortIndex>, reason: UnsupportedReason) -> FighterSupport {
    if ports.is_empty() {
        FighterSupport::Unsupported { reason }
    } else {
        FighterSupport::Supported { ports }
    }
}

fn match_support(replay: &Replay) -> MatchSupport {
    use UnsupportedReason as Reason;

    let seated = get_seated_ports(replay);
    let one_on_one = seated.len() == 2;
    let settings = replay.match_settings.as_ref();
    let any_match = part_if(one_on_one, Reason::Not1v1);
    let staged = if one_on_one {
        part_if(
            supports_neutral_analysis(settings.map(|s| s.stage_id)),
            Reason::Stage,
        )
    } else {
        any_match
    };
    let ports_where = |wanted: &dyn Fn(PortIndex) -> bool| -> Vec<PortIndex> {
        seated
            .iter()
            .copied()
            .filter(|&port| wanted(port))
            .collect()
    };
    let has_verdicts = |port: PortIndex| {
        settings
            .and_then(|s| s.character_id.get(usize::from(port)))
            .is_some_and(|id| SUPPORTED_CHARACTERS.contains(id))
    };
    MatchSupport {
        neutral_hits: staged,
        edge_guards: staged,
        ledge_traps: staged,
        combos: any_match,
        combo_gaps: any_match,
        stock_losses: any_match,
        stats: any_match,
        desync: if !is_vanilla_smash64(replay) {
            part_if(false, Reason::Game)
        } else if !one_on_one {
            any_match
        } else {
            part_if(replay.frames.len() >= DESYNC_MIN_FRAMES, Reason::TooShort)
        },
        recovery_verdicts: match staged {
            PartSupport::Unsupported { reason } => FighterSupport::Unsupported { reason },
            PartSupport::Supported => fighters(ports_where(&has_verdicts), Reason::Fighter),
        },
        aerial_landings: if !one_on_one {
            FighterSupport::Unsupported {
                reason: Reason::Not1v1,
            }
        } else if !has_timed_z_cancel(replay) {
            FighterSupport::Unsupported {
                reason: Reason::Settings,
            }
        } else {
            fighters(
                ports_where(&|port| supports_aerial_landings(replay, port)),
                Reason::Fighter,
            )
        },
        attacks: any_match,
        timeline: staged,
        di: if one_on_one {
            fighters(
                ports_where(&|port| has_known_input(replay, port)),
                Reason::Input,
            )
        } else {
            FighterSupport::Unsupported {
                reason: Reason::Not1v1,
            }
        },
    }
}

/// Whether the game-applied input of this port is recorded.
fn has_known_input(replay: &Replay, port: PortIndex) -> bool {
    // The last input: some older recordings hold the raw pad only before the match.
    replay
        .frames
        .iter()
        .rev()
        .find_map(|frame| frame.port(port))
        .is_some_and(|data| {
            analysis_input(replay, Some(&data.input)).status == AnalysisInputStatus::Ok
        })
}

fn neutral_hit_plays<'a>(game: &'a Game<'_>) -> impl Iterator<Item = PlayEvent> + 'a {
    compute_neutral_hit_events(game)
        .iter()
        .map(|event| PlayEvent::NeutralHit(event.into()))
}

fn combo_plays<'a>(game: &'a Game<'_>) -> impl Iterator<Item = PlayEvent> + 'a {
    compute_combos(game, 1).into_iter().map(|c| {
        PlayEvent::Combo(ComboPlay {
            start_frame_index: c.start_frame_index,
            end_frame_index: c.end_frame_index,
            combo_end_frame_index: c.combo_end_frame_index,
            attacker_port: c.attacker_port,
            victim_port: c.victim_port,
            hit_count: c.hit_count,
            attack_count: count_attacks(
                game,
                c.attacker_port,
                c.victim_port,
                c.start_frame_index,
                c.combo_end_frame_index,
            ),
            start_damage: c.start_damage,
            end_damage: c.end_damage,
            damage_dealt: c.damage_dealt,
            killed: c.killed,
        })
    })
}

fn edge_guard_plays<'a>(game: &'a Game<'_>) -> impl Iterator<Item = PlayEvent> + 'a {
    let verdict = |v: Option<RecoveryVerdict>| v.filter(|&v| v != RecoveryVerdict::NotImplemented);
    compute_classified_situations(game)
        .iter()
        .filter_map(move |s| {
            let start = game.state(s.entered_frame_index, s.recovering_port)?;
            let resolved = !s.unresolved;
            Some(PlayEvent::EdgeGuard(EdgeGuardPlay {
                start_frame_index: s.entered_frame_index,
                end_frame_index: s.resolution_frame_index,
                recovering_port: s.recovering_port,
                edge_guarding_port: s.edge_guarding_port,
                outcome: match s.resolution_kind {
                    _ if s.unresolved => EdgeGuardOutcome::Unresolved,
                    EdgeGuardEventKind::RecoverySuccess => EdgeGuardOutcome::RecoverySuccess,
                    _ => EdgeGuardOutcome::RecoveryFailure,
                },
                category: s.category,
                entry_verdict: verdict(s.entry_verdict),
                start_x: f64::from(start.position_x),
                start_y: f64::from(start.position_y),
                jumps_remaining: jumps_at_recovery_start(
                    game.replay(),
                    s.recovering_port,
                    s.entered_frame_index,
                ),
                recovering_damage: start.damage_percent,
                jump_verdict: verdict(s.jump_verdict),
                damage_dealt: s.damage_dealt_by_guarder,
                edge_guarder_held_ledge: s.edge_guarder_held_ledge,
                edge_guarder_was_hit: s.edge_guarder_was_hit,
                missed_ledge_hog: resolved.then_some(s.missed_ledge_hog_opportunity),
                accidental_save: resolved.then_some(s.possible_accidental_save),
            }))
        })
}

fn ledge_trap_plays<'a>(game: &'a Game<'_>) -> impl Iterator<Item = PlayEvent> + 'a {
    // Entries and resolutions strictly alternate: one situation is open at a time.
    compute_ledge_trap_events(game).chunks_exact(2).map(|pair| {
        let (entered, resolution) = (&pair[0], &pair[1]);
        PlayEvent::LedgeTrap(LedgeTrapPlay {
            start_frame_index: entered.frame_index,
            end_frame_index: resolution.frame_index,
            ledge_port: entered.ledge_port,
            trap_port: entered.trap_port,
            outcome: match resolution.kind {
                _ if resolution.unresolved => LedgeTrapOutcome::Unresolved,
                LedgeTrapEventKind::LedgeGetupSuccess => LedgeTrapOutcome::GetupSuccess,
                _ => LedgeTrapOutcome::GetupFailure,
            },
            damage_at_entry: entered.damage_at_entry,
            is_under_100: entered.is_under_100,
        })
    })
}

/// The first frame of the death shown at `frame_index`, or `frame_index` itself if none is.
fn death_start(game: &Game<'_>, port: PortIndex, frame_index: usize) -> usize {
    let dead = |i: usize| {
        game.state(i, port)
            .is_some_and(|state| is_dead_state(state.action_state_id))
    };
    let mut start = frame_index;
    // The last stock's loss is put on the last frame, which can be well after the death.
    if dead(start) {
        while start > 0 && dead(start - 1) {
            start -= 1;
        }
    }
    start
}

fn stock_loss_plays(game: &Game<'_>, attacks: Option<&[Attack]>) -> Vec<PlayEvent> {
    let replay = game.replay();
    let &[first, second] = get_seated_ports(replay).as_slice() else {
        return Vec::new();
    };
    let stock_loss = |port: PortIndex, frame_index: usize| {
        let died = death_start(game, port, frame_index);
        let state = game.state(died, port)?;
        let finisher = attacks
            .into_iter()
            .flatten()
            .find(|a| a.opponent_port == port && a.death_frame_index == Some(died))
            .and_then(|a| {
                Some(StockFinisher {
                    move_id: a.move_id,
                    start_frame_index: a.start_frame_index,
                    finish: a.finish?,
                })
            });
        Some(PlayEvent::StockLoss(StockLossPlay {
            start_frame_index: frame_index,
            end_frame_index: frame_index,
            port,
            opponent_port: if port == first { second } else { first },
            damage_percent: state.damage_percent,
            death_direction: get_death_direction(
                state.action_state_id,
                f64::from(state.position_x),
            ),
            finisher,
        }))
    };
    let shown = find_stock_loss_frames(replay, first, second)
        .into_iter()
        .filter_map(|marker| {
            let port = match marker.side {
                StockLossSide::Perspective => first,
                StockLossSide::Opponent => second,
            };
            stock_loss(port, marker.frame_index)
        });
    let last_stocks = [first, second]
        .into_iter()
        .filter(|&port| last_stock_loss_unrecorded(replay, port))
        .filter_map(|port| stock_loss(port, replay.frames.len().checked_sub(1)?));
    shown.chain(last_stocks).collect()
}

fn combo_gap_plays(game: &Game<'_>) -> Vec<PlayEvent> {
    let combo = compute_combo_escape_gaps(game, COMBO_GAP_MAX_FRAMES);
    let roll = compute_roll_escape_gaps(game, COMBO_GAP_MAX_FRAMES, Some(&combo));
    let play = |source| {
        move |gap: ComboEscapeGap| {
            PlayEvent::ComboGap(ComboGapPlay {
                start_frame_index: gap.gap_start_frame_index,
                end_frame_index: gap.gap_end_frame_index,
                attacker_port: gap.attacker_port,
                victim_port: gap.victim_port,
                source,
                actionable_frame_indices: gap.actionable_frame_indices,
                actionable_frame_count: gap.actionable_frame_count,
                anchor_world_x: gap.anchor_world_x,
                anchor_world_y: gap.anchor_world_y,
                anchor_facing_right: gap.anchor_facing_right,
            })
        }
    };
    let combo = combo.into_iter().map(play(ComboGapSource::Combo));
    let roll = roll.into_iter().map(play(ComboGapSource::Roll));
    combo.chain(roll).collect()
}

fn aerial_landing_plays<'a>(game: &'a Game<'_>) -> impl Iterator<Item = PlayEvent> + 'a {
    compute_aerial_landings(game).iter().map(|landing| {
        PlayEvent::AerialLanding(AerialLandingPlay {
            start_frame_index: landing.frame_index,
            end_frame_index: landing.end_frame_index,
            port: landing.port,
            move_id: landing.move_id,
            outcome: landing.outcome,
            lag_frames: landing.lag_frames,
            counts_for_z_cancel_rate: landing.counts_for_z_cancel_rate,
        })
    })
}

fn hit_di_plays<'a>(
    game: &'a Game<'_>,
    ports: &'a [PortIndex],
) -> impl Iterator<Item = PlayEvent> + 'a {
    extract_all_hits_with_di(game.replay())
        .into_iter()
        .filter(|hit| ports.contains(&hit.victim_port) && hit.input_unavailable.is_none())
        .filter_map(|hit| {
            Some(PlayEvent::HitDi(HitDiPlay {
                start_frame_index: hit.hit_frame_index,
                end_frame_index: hit.end_hitlag_frame_index,
                attacker_port: hit.attacker_port?,
                victim_port: hit.victim_port,
                damage_dealt: hit.damage_dealt,
                start_damage: hit.start_damage,
                end_damage: hit.end_damage,
                hitlag_frames: hit.di_window_frames,
                is_electric: hit.is_electric,
                input_count: hit.input_count,
                activation_frame_indices: hit
                    .inputs
                    .iter()
                    .filter(|input| input.is_activation)
                    .map(|input| input.frame_index)
                    .collect(),
                displacement_x: hit.displacement.dx,
                displacement_y: hit.displacement.dy,
                direction: hit.cardinal,
                direction_from_attacker: hit.relative,
            }))
        })
}

fn match_stats(game: &Game<'_>) -> BTreeMap<PortIndex, PortStats> {
    let replay = game.replay();
    let on_stage = supports_neutral_analysis(replay.match_settings.as_ref().map(|s| s.stage_id));
    get_seated_ports(replay)
        .into_iter()
        .map(|port| {
            let raw = compute_raw_counters_for_port(game, port);
            let counters = PortStats {
                stage: on_stage.then_some(raw.stage),
                angel_avoid_situations: raw.angel_avoid_situations,
                angel_avoid_successes: raw.angel_avoid_successes,
                kill_combos: raw.kill_combos,
                combos_list: raw.combos_list,
                z_cancel: raw.z_cancel,
                attacks: raw.attacks,
                micro_stats: raw.micro_stats,
            };
            (port, counters)
        })
        .collect()
}

fn desync_result(replay: &Replay) -> Option<DesyncResult> {
    match assess_desync(replay) {
        DesyncAssessment::NotApplicable => None,
        DesyncAssessment::Applicable {
            verdict,
            region_start,
            first_fire,
            signals,
            frame_count,
        } => Some(DesyncResult {
            verdict,
            region_start,
            first_fire,
            signals,
            frame_count,
        }),
    }
}

/// Everything the library can say about one match, or the parts of it asked for. A part has the
/// same content however many others are asked for, except [`StockLossPlay::finisher`].
#[must_use]
pub fn analyze_match(game: &Game<'_>, options: &AnalyzeOptions) -> MatchAnalysis {
    use AnalysisPart as Part;

    let asked = |part| options.parts.as_ref().is_none_or(|p| p.contains(&part));
    let supported = match_support(game.replay());
    let wants = |part, supported: bool| asked(part) && supported;

    let attacks =
        wants(Part::Attacks, supported.attacks.is_supported()).then(|| compute_attacks(game));
    let mut events = Vec::new();
    if wants(Part::NeutralHits, supported.neutral_hits.is_supported()) {
        events.extend(neutral_hit_plays(game));
    }
    if wants(Part::Combos, supported.combos.is_supported()) {
        events.extend(combo_plays(game));
    }
    if wants(Part::EdgeGuards, supported.edge_guards.is_supported()) {
        events.extend(edge_guard_plays(game));
    }
    if wants(Part::LedgeTraps, supported.ledge_traps.is_supported()) {
        events.extend(ledge_trap_plays(game));
    }
    if wants(Part::StockLosses, supported.stock_losses.is_supported()) {
        events.extend(stock_loss_plays(game, attacks));
    }
    if wants(Part::ComboGaps, supported.combo_gaps.is_supported()) {
        events.extend(combo_gap_plays(game));
    }
    if wants(
        Part::AerialLandings,
        supported.aerial_landings.is_supported(),
    ) {
        events.extend(aerial_landing_plays(game));
    }
    if wants(Part::HitDi, supported.di.is_supported()) {
        events.extend(hit_di_plays(game, supported.di.ports()));
    }
    // Stable: events that start together keep the order above.
    events.sort_by_key(PlayEvent::start_frame_index);

    let timeline = wants(Part::Timeline, supported.timeline.is_supported())
        .then(|| compute_advantage_timeline(game));
    let stats = wants(Part::Stats, supported.stats.is_supported()).then(|| match_stats(game));
    let desync = asked(Part::Desync)
        .then(|| desync_result(game.replay()))
        .flatten();

    MatchAnalysis {
        analysis_version: ANALYSIS_VERSION,
        parts: Part::ALL.into_iter().filter(|&p| asked(p)).collect(),
        match_details: describe_match(game),
        supported,
        events,
        attacks: attacks.map(<[Attack]>::to_vec),
        timeline,
        stats,
        desync,
    }
}
