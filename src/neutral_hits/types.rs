use std::borrow::Cow;

use rmgr::PortIndex;

use crate::neutral_moves::{HitType, NeutralMoveId};

/// What the victim did wrong, or how the exchange started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum NeutralOpeningReason {
    MissedZCancel,
    ShieldPressure,
    ShieldPunish,
    RollPunish,
    WhiffPunish,
    StuffedStartup,
    UnsafeHit,
    LandingLag,
    LedgePunish,
    TechChase,
    JumpPunish,
    AirHit,
    StandingHit,
    Trade,
    Reversal,
    Unknown,
}

/// Where on the stage the victim was caught. `Other` on stages without Dream Land's ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum NeutralOpeningZone {
    Center,
    Corner,
    SidePlatform,
    TopPlatform,
    Air,
    Other,
}

/// How an exchange ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum NeutralInteractionOutcome {
    Reset,
    Ko,
    Reversal,
    Incomplete,
}

/// The victim's position just before the hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct VictimSpot {
    #[cfg_attr(feature = "serde", serde(rename = "victimZone"))]
    pub zone: NeutralOpeningZone,
    /// Backed into the corner with the opponent between them and center.
    #[cfg_attr(feature = "serde", serde(rename = "victimCornered"))]
    pub cornered: bool,
}

/// Why a neutral opening happened.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct NeutralOpeningClassification {
    pub reason: NeutralOpeningReason,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub reason_detail: Option<Cow<'static, str>>,
    /// The victim's move involved in getting opened up.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub victim_move: Option<NeutralMoveId>,
    /// `None` only if there is nothing to go on, with an `Unknown` reason.
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub victim_spot: Option<VictimSpot>,
}

/// One exchange, from the opening hit or grab until neutral resets or a stock is lost.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(rename_all = "camelCase", tag = "kind", rename = "neutral-hit")
)]
pub struct NeutralHitEvent {
    /// The recorded frame number of the opening.
    pub frame: i32,
    /// The index into the replay's frames of the opening.
    pub frame_index: usize,
    pub end_frame: i32,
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
    /// Present with `edge_guard_end_frame_index` when `converted_to_edge_guard`.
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
    /// Present with `ledge_trap_end_frame_index` when `converted_to_ledge_trap`.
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

/// How many openings a player needs to take a stock.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct NeutralHitsStats {
    /// Stocks taken from the opponents.
    pub stocks_taken: u32,
    pub total_hits_landed: u32,
    /// `None` if no stock was taken.
    pub average_hits_per_stock: Option<f64>,
}
