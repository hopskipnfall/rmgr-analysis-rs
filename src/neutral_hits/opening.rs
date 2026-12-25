//! Why an opening happened.

use rmgr::{
    is_capture_state, is_down_state, is_get_up_attack_state, is_jump_squat_state, is_jump_state,
    is_landing_state, is_prone_state, is_shield_state, is_shield_stun_state, is_tech_state,
    ActionStateId, PortIndex, StateFrame,
};

use crate::game::Game;
use crate::js::sign;
use crate::neutral_moves::{
    attribute_opening_move, get_move_first_active_afc, is_missed_z_cancel_state,
    missed_z_cancel_aerial_move, HitType, NeutralMoveId,
};
use crate::stage_geometry::{stage_geometry, SurfaceKind};

use super::reading::Hit;
use super::states::{
    in_hitstun, is_airborne, is_fall, is_forced_post_attack_lag_state, is_non_attack_ledge_state,
    is_shield_break_or_stun_state, is_shield_roll_state,
};
use super::types::{
    NeutralOpeningClassification, NeutralOpeningReason as Reason, NeutralOpeningZone as Zone,
    VictimSpot,
};

/// Distance inward from the edge of the main stage that counts as the corner.
const CORNER_EDGE_MARGIN: f64 = 550.0;

/// The farthest an opponent can be and still be pressing a cornered victim.
const CORNER_PRESSURE_MAX_DX: f64 = 1800.0;

/// The most frames of standing idle after a whiff that still make a hit its punish.
const MAX_POST_WHIFF_IDLE_FRAMES: usize = 6;
/// The same when the victim started to move.
const MAX_POST_WHIFF_MOVEMENT_FRAMES: usize = 4;

fn victim_spot(
    stage_id: Option<u8>,
    victim: &StateFrame,
    attacker: Option<&StateFrame>,
) -> VictimSpot {
    let spot = |zone| VictimSpot {
        zone,
        cornered: false,
    };
    let Some(surfaces) = stage_geometry(stage_id) else {
        return spot(Zone::Other);
    };
    let Some(ground) = surfaces.iter().find(|s| s.kind == SurfaceKind::Ground) else {
        return spot(Zone::Other);
    };
    if is_airborne(victim) {
        return spot(Zone::Air);
    }

    let x = f64::from(victim.position_x);
    let y = f64::from(victim.position_y);
    let heights = || {
        surfaces
            .iter()
            .filter(|s| s.kind == SurfaceKind::Platform)
            .map(|s| s.y)
    };
    if heights().next().is_some() {
        let lowest = heights().fold(f64::INFINITY, f64::min);
        let highest = heights().fold(f64::NEG_INFINITY, f64::max);
        if highest > lowest + 100.0 && y >= highest - 100.0 {
            return spot(Zone::TopPlatform);
        }
        if y >= lowest - 100.0 {
            return spot(Zone::SidePlatform);
        }
    }

    if !(x <= ground.left_x + CORNER_EDGE_MARGIN || x >= ground.right_x - CORNER_EDGE_MARGIN) {
        return spot(Zone::Center);
    }

    let cornered = attacker.is_some_and(|attacker| {
        let attacker_x = f64::from(attacker.position_x);
        attacker_x.abs() < x.abs()
            && sign(x) * (x - attacker_x) > 0.0
            && (x - attacker_x).abs() <= CORNER_PRESSURE_MAX_DX
    });
    VictimSpot {
        zone: Zone::Corner,
        cornered,
    }
}

struct Verdict {
    reason: Reason,
    detail: &'static str,
    victim_move: Option<NeutralMoveId>,
}

const fn verdict(reason: Reason, detail: &'static str) -> Verdict {
    Verdict {
        reason,
        detail,
        victim_move: None,
    }
}

const fn verdict_on(reason: Reason, detail: &'static str, move_id: NeutralMoveId) -> Verdict {
    Verdict {
        reason,
        detail,
        victim_move: Some(move_id),
    }
}

/// Why `attacker_port`'s hit or grab on `victim_port` at `hit_frame_index` got through.
#[must_use]
pub fn classify_neutral_opening(
    game: &Game<'_>,
    hit_frame_index: usize,
    victim_port: PortIndex,
    attacker_port: PortIndex,
) -> NeutralOpeningClassification {
    let hit = Hit {
        replay: game.replay(),
        index: hit_frame_index,
        victim: victim_port,
        attacker: attacker_port,
    };
    let found = hit_frame_index
        .checked_sub(1)
        .and_then(|before| Some((before, hit.victim_state(before)?)));
    let Some((before, previous)) = found else {
        return NeutralOpeningClassification {
            reason: Reason::Unknown,
            reason_detail: None,
            victim_move: None,
            victim_spot: None,
        };
    };

    let stage_id = hit.replay.match_settings.as_ref().map(|s| s.stage_id);
    let spot = victim_spot(stage_id, previous, hit.attacker_state(before));
    let verdict = hit.classify(before, previous);
    NeutralOpeningClassification {
        reason: verdict.reason,
        reason_detail: Some(verdict.detail.into()),
        victim_move: verdict.victim_move,
        victim_spot: Some(spot),
    }
}

impl Hit<'_> {
    /// The rules in order of physical cause; the first that applies wins. `previous` is the
    /// victim on the frame `before` the hit.
    fn classify(&self, before: usize, previous: &StateFrame) -> Verdict {
        let current = self.victim_state(self.index);
        self.trade(before, previous)
            .or_else(|| self.missed_z_cancel(previous, current))
            .or_else(|| {
                let move_id = self.unsafe_shield_pressure(previous, current)?;
                Some(verdict_on(
                    Reason::ShieldPressure,
                    "Attacked into shield (punished out of shield)",
                    move_id,
                ))
            })
            .or_else(|| roll_punish(previous, current))
            .or_else(|| self.shield_punish(before, previous, current))
            .or_else(|| self.interrupted_move(before, previous))
            .or_else(|| self.whiffed_into_forced_lag(previous))
            .or_else(|| grounded_state_punish(previous))
            .unwrap_or_else(|| {
                if is_airborne(previous) {
                    self.airborne_hit(before, previous)
                } else {
                    self.grounded_hit(previous)
                }
            })
    }

    /// The attacker was hit on the same frame.
    fn trade(&self, before: usize, previous: &StateFrame) -> Option<Verdict> {
        let attacker_previous = self.attacker_state(before)?;
        let attacker = self.attacker_state(self.index)?;
        let caught = is_capture_state(attacker.action_state_id);
        if !(attacker.combo_hit_count > attacker_previous.combo_hit_count
            || attacker.damage_percent > attacker_previous.damage_percent
            || (caught && !is_capture_state(attacker_previous.action_state_id)))
        {
            return None;
        }
        // What the victim hit the attacker with.
        let victim_move = attribute_opening_move(
            self.replay,
            self.index,
            self.victim,
            self.attacker,
            if caught {
                HitType::Grab
            } else {
                HitType::Attack
            },
        )
        .map(|attribution| attribution.move_id)
        .or_else(|| self.move_of(previous));
        Some(Verdict {
            reason: Reason::Trade,
            detail: "Simultaneous trade",
            victim_move,
        })
    }

    fn missed_z_cancel(
        &self,
        previous: &StateFrame,
        current: Option<&StateFrame>,
    ) -> Option<Verdict> {
        let missed = [Some(previous), current]
            .into_iter()
            .flatten()
            .find(|s| is_missed_z_cancel_state(s.action_state_id))?;

        let mut aerial = missed_z_cancel_aerial_move(missed.action_state_id);
        let mut aerial_end = None;
        let mut bridging_fall_frames = 0;
        for f in Self::frames_before(self.index, 45) {
            let Some(state) = self.victim_state(f) else {
                break;
            };
            if in_hitstun(state) || is_capture_state(state.action_state_id) {
                break;
            }
            if is_missed_z_cancel_state(state.action_state_id) {
                continue;
            }
            use NeutralMoveId as Move;
            if let Some(
                move_id @ (Move::Nair | Move::Fair | Move::Bair | Move::Uair | Move::Dair),
            ) = self.move_of(state)
            {
                if aerial.is_none_or(|aerial| aerial == move_id) {
                    aerial = Some(move_id);
                    aerial_end = Some(f);
                }
                break;
            }
            if is_fall(state.action_state_id) && bridging_fall_frames < 2 {
                bridging_fall_frames += 1;
                continue;
            }
            break;
        }

        let stun = aerial_end.zip(aerial).and_then(|(end, move_id)| {
            let frames = self.consecutive_move_frames(end, self.victim, move_id);
            let start = (end + 1).saturating_sub(frames);
            self.fresh_shield_stun_frame(start, (self.index - 1).min(end + 2))
        });
        let detail = match stun {
            None => "Punished during missed Z-cancel landing lag",
            Some(stun) => {
                let stun_end = self.shield_stun_end(stun);
                if self.is_direct_out_of_shield_punish(stun_end, self.index - 1) {
                    "Missed Z-cancel on shield (punished out of shield)"
                } else {
                    "Missed Z-cancel on shield"
                }
            }
        };
        Some(Verdict {
            reason: Reason::MissedZCancel,
            detail,
            victim_move: aerial,
        })
    }

    fn shield_punish(
        &self,
        before: usize,
        previous: &StateFrame,
        current: Option<&StateFrame>,
    ) -> Option<Verdict> {
        let punish = |detail| Some(verdict(Reason::ShieldPunish, detail));
        let id = previous.action_state_id;
        let grabbed = current.is_some_and(|s| is_capture_state(s.action_state_id));

        if is_shield_break_or_stun_state(id) {
            return punish("Punished after shield break (dizzy)");
        }
        if is_shield_state(id) || is_shield_stun_state(id) {
            return punish(match (grabbed, id == ActionStateId::SHIELD_OFF) {
                (true, true) => "Grabbed while dropping shield",
                (true, false) => "Grabbed while shielding",
                (false, true) => "Caught dropping shield (ShieldOff lag)",
                (false, false) => "Shield-poked",
            });
        }
        if self.is_early_shield_drop(before) {
            return punish(if grabbed {
                "Grabbed while shield-dropping"
            } else if self.shield_drop_escaped_shield_stun(before) {
                "Caught escaping shield pressure (shield drop)"
            } else {
                "Caught shield-dropping"
            });
        }
        None
    }

    /// The victim was inside an attack or grab. It cannot have connected before its first active
    /// frame; after that, what matters is whether it did.
    fn interrupted_move(&self, before: usize, previous: &StateFrame) -> Option<Verdict> {
        let move_id = self.move_of(previous)?;
        let frames_in_move = self.consecutive_move_frames(before, self.victim, move_id);
        let first_active = get_move_first_active_afc(
            move_id,
            Some(previous.character_id),
            Some(previous.action_state_id),
            Some(&self.replay.header.good_name),
        );
        if self.victim_move_frame(previous, frames_in_move) < u64::from(first_active) {
            return Some(verdict_on(
                Reason::StuffedStartup,
                "Interrupted during attack startup",
                move_id,
            ));
        }

        let move_start = self.index.saturating_sub(frames_in_move);
        if self.attacker_was_hit_or_shielded(move_start, self.index) {
            let detail = if self.attacker_state(before).is_some_and(in_hitstun) {
                "Hit by lingering attack during move"
            } else {
                "Punished in move endlag after connecting"
            };
            return Some(verdict_on(Reason::UnsafeHit, detail, move_id));
        }
        let detail = if is_airborne(previous) {
            "Aerial beaten / whiff-punished"
        } else {
            "Whiff-punished during attack recovery"
        };
        Some(verdict_on(Reason::WhiffPunish, detail, move_id))
    }

    /// In the landing lag of an aerial or the special fall of an up special that missed.
    fn whiffed_into_forced_lag(&self, previous: &StateFrame) -> Option<Verdict> {
        let id = previous.action_state_id;
        if !is_forced_post_attack_lag_state(id) {
            return None;
        }
        let swing = self.preceding_forced_lag_move()?;
        if self.attacker_was_hit_or_shielded(swing.start, self.index.min(swing.end + 2)) {
            return None;
        }
        let detail = match id {
            ActionStateId::LANDING_SPECIAL | ActionStateId::FALL_SPECIAL => {
                "Whiff-punished in Up-B recovery lag"
            }
            _ => "Whiff-punished during Z-cancel landing lag",
        };
        Some(verdict_on(Reason::WhiffPunish, detail, swing.move_id))
    }

    /// The victim's whiffed move, when they were hit within a few frames of recovering from it by
    /// an attack that was already on its way.
    fn immediate_post_whiff(&self) -> Option<NeutralMoveId> {
        let mut last = None;
        for f in Self::frames_before(self.index, 25) {
            let Some(state) = self.victim_state(f) else {
                break;
            };
            let id = state.action_state_id;
            if in_hitstun(state)
                || is_capture_state(id)
                || is_shield_roll_state(id)
                || is_shield_state(id)
                || is_shield_stun_state(id)
                || is_shield_break_or_stun_state(id)
                || id == ActionStateId::SHIELD_DROP
                || is_non_attack_ledge_state(id)
                || is_tech_state(id)
                || is_down_state(id)
                || is_jump_squat_state(id)
                || is_jump_state(id, Some(state.character_id))
            {
                return None;
            }
            if let Some(move_id) = self.move_of(state) {
                last = Some((f, move_id));
                break;
            }
        }
        let (move_end, move_id) = last?;

        let frames_in_move = self.consecutive_move_frames(move_end, self.victim, move_id);
        let move_start = (move_end + 1).saturating_sub(frames_in_move);
        let cursor = self.skip_leading_post_attack_lag(move_end);
        let actionable_frames = self.index - cursor;
        if actionable_frames < 1 {
            return None;
        }

        let idle_only = (cursor..self.index).all(|f| {
            self.victim_state(f)
                .is_some_and(|s| s.action_state_id == ActionStateId::IDLE)
        });
        let most = if idle_only {
            MAX_POST_WHIFF_IDLE_FRAMES
        } else {
            MAX_POST_WHIFF_MOVEMENT_FRAMES
        };
        if actionable_frames > most
            || self.attacker_was_hit_or_shielded(move_start, self.index.min(move_end + 2))
            // The punish must have been started by two frames after the lag ended.
            || self.attacker_punish_start() > cursor + 1
        {
            return None;
        }
        Some(move_id)
    }

    /// Whether the victim is jumping, or jumped in the last half second without attacking.
    fn jumped_recently(&self, previous: &StateFrame) -> bool {
        if is_jump_state(previous.action_state_id, Some(previous.character_id)) {
            return true;
        }
        for f in Self::frames_before(self.index.saturating_sub(1), 29) {
            let Some(state) = self.victim_state(f) else {
                break;
            };
            if in_hitstun(state)
                || is_capture_state(state.action_state_id)
                || self.move_of(state).is_some()
            {
                break;
            }
            if is_jump_state(state.action_state_id, Some(state.character_id))
                || is_jump_squat_state(state.action_state_id)
            {
                return true;
            }
            if !is_airborne(state) {
                break;
            }
        }
        false
    }

    fn airborne_hit(&self, before: usize, previous: &StateFrame) -> Verdict {
        let toward_opponent = self.attacker_state(before).map_or(0.0, |attacker| {
            sign(f64::from(attacker.position_x) - f64::from(previous.position_x))
                * f64::from(previous.velocity_x)
        });

        if self.jumped_recently(previous) {
            let detail = if toward_opponent > 5.0 {
                "Advancing jump anti-aired"
            } else if toward_opponent < -5.0 {
                "Retreating jump caught"
            } else {
                "Jump intercepted without attacking"
            };
            return verdict(Reason::JumpPunish, detail);
        }

        if let Some(move_id) = self.immediate_post_whiff() {
            return verdict_on(
                Reason::WhiffPunish,
                "Aerial whiff-punished right after recovery",
                move_id,
            );
        }

        let detail = if toward_opponent > 5.0 {
            "Caught advancing in the air"
        } else if toward_opponent < -5.0 {
            "Caught retreating in the air"
        } else {
            "Caught airborne in neutral"
        };
        verdict(Reason::AirHit, detail)
    }

    fn grounded_hit(&self, previous: &StateFrame) -> Verdict {
        use ActionStateId as Id;

        if let Some(move_id) = self.immediate_post_whiff() {
            return verdict_on(
                Reason::WhiffPunish,
                "Whiff-punished right after attack recovery",
                move_id,
            );
        }
        verdict(
            Reason::StandingHit,
            match previous.action_state_id {
                Id::RUN_BRAKE | Id::TURN_RUN => "Caught in run skid / turnaround",
                Id::DASH | Id::RUN => "Caught dashing / running in neutral",
                Id::WALK_1 | Id::WALK_2 | Id::WALK_3 => "Caught walking in neutral",
                _ => "Hit while grounded in neutral",
            },
        )
    }
}

fn roll_punish(previous: &StateFrame, current: Option<&StateFrame>) -> Option<Verdict> {
    [Some(previous), current]
        .into_iter()
        .flatten()
        .any(|s| is_shield_roll_state(s.action_state_id))
        .then(|| verdict(Reason::RollPunish, "Caught during shield roll"))
}

/// Jump squat, landing lag, the ledge and the floor.
fn grounded_state_punish(previous: &StateFrame) -> Option<Verdict> {
    use ActionStateId as Id;
    let id = previous.action_state_id;

    if is_jump_squat_state(id) {
        let detail = if id == Id::SHIELD_JUMP_SQUAT {
            "Caught jumping out of shield (jump squat)"
        } else {
            "Caught during jump squat"
        };
        return Some(verdict(Reason::StuffedStartup, detail));
    }
    if id == Id::LANDING_SPECIAL {
        return Some(verdict_on(
            Reason::LandingLag,
            "Punished during Up-B landing lag",
            NeutralMoveId::SpecialHi,
        ));
    }
    if is_landing_state(id) {
        return Some(verdict(
            Reason::LandingLag,
            "Punished during empty landing lag",
        ));
    }
    if is_non_attack_ledge_state(id) {
        let detail = if matches!(id, Id::CLIFF_CATCH | Id::CLIFF_WAIT) {
            "Hit while hanging on ledge"
        } else {
            "Punished during ledge getup"
        };
        return Some(verdict(Reason::LedgePunish, detail));
    }
    if is_tech_state(id) || (is_down_state(id) && !is_get_up_attack_state(id)) {
        let detail = if id == Id::TECH {
            "Tech-in-place chased"
        } else if is_tech_state(id) {
            "Tech roll chased"
        } else if is_prone_state(id) {
            "Punished after missed tech"
        } else {
            "Punished during floor getup"
        };
        return Some(verdict(Reason::TechChase, detail));
    }
    None
}
