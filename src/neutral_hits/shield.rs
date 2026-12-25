//! Attacks into shield and what the shielder did with them.

use rmgr::{
    is_capture_state, is_jump_squat_state, is_jump_state, is_shield_state, is_shield_stun_state,
    ActionStateId, StateFrame,
};

use crate::neutral_moves::{
    find_allowed_projectile_near_target, get_move_first_active_afc, NeutralMoveId,
    PROJECTILE_PRIMARY_MAX_DIST,
};

use super::reading::Hit;
use super::states::{
    in_hitstun, is_fall, is_forced_post_attack_lag_state, is_shield_break_or_stun_state,
    is_shield_roll_state,
};

/// The most frames a victim can have been free to act, after a move that hit shield and its
/// forced lag, for a punish out of shield to still be about that move.
const MAX_SHIELD_PRESSURE_ACTIONABLE_FRAMES: usize = 6;

impl Hit<'_> {
    /// Whether the attacker went from the shield stun ending on `stun_end` straight into the
    /// punish. Waiting in shield or falling from the pushback while the victim is still in lag
    /// (up to `victim_lag_end`) costs nothing.
    pub(super) fn is_direct_out_of_shield_punish(
        &self,
        stun_end: usize,
        victim_lag_end: usize,
    ) -> bool {
        use ActionStateId as Id;

        let punish_start = self.attacker_punish_start();
        if punish_start <= stun_end + 1 {
            return true;
        }

        // Only then is a midair jump part of getting back to the victim.
        let pushed_off_platform = self
            .attacker_state(stun_end + 1)
            .is_some_and(|s| is_fall(s.action_state_id));

        let mut shield_frames = 0;
        let mut shield_drop_frames = 0;
        let mut air_frames = 0;
        let mut jump_squat_frames = 0;
        let mut shield_off_frames = 0;
        let mut idle_frames = 0;

        for f in stun_end + 1..punish_start {
            let Some(state) = self.attacker_state(f) else {
                continue;
            };
            let after_victim_lag = u32::from(f > victim_lag_end);
            let (frames, limit, step) = match state.action_state_id {
                Id::SHIELD | Id::SHIELD_ON | Id::SHIELD_STUN => {
                    (&mut shield_frames, 10, after_victim_lag)
                }
                Id::SHIELD_DROP => (&mut shield_drop_frames, 15, after_victim_lag),
                id if is_jump_squat_state(id) => (&mut jump_squat_frames, 8, 1),
                Id::JUMP_F | Id::JUMP_B | Id::FALL | Id::FALL_AERIAL => {
                    (&mut air_frames, 8, after_victim_lag)
                }
                id if pushed_off_platform && is_jump_state(id, Some(state.character_id)) => {
                    (&mut air_frames, 8, after_victim_lag)
                }
                Id::SHIELD_OFF => (&mut shield_off_frames, 12, 1),
                Id::IDLE => (&mut idle_frames, 2, 1),
                _ => return false,
            };
            *frames += step;
            if step > 0 && *frames > limit {
                return false;
            }
        }
        true
    }

    /// The victim's move that hit shield and got them punished, if that is what happened: still
    /// in the move, in its forced lag, or just out of it when the attacker answers out of shield.
    /// A later move that did not hit shield is left to the other rules.
    pub(super) fn unsafe_shield_pressure(
        &self,
        previous: &StateFrame,
        current: Option<&StateFrame>,
    ) -> Option<NeutralMoveId> {
        let before = self.index.checked_sub(1)?;

        // Still inside a move.
        if let Some(move_id) = self.move_of(previous) {
            if move_id == NeutralMoveId::Grab {
                return None;
            }
            let frames_in_move = self.consecutive_move_frames(before, self.victim, move_id);
            let first_active = get_move_first_active_afc(
                move_id,
                Some(previous.character_id),
                Some(previous.action_state_id),
                Some(&self.replay.header.good_name),
            );
            if self.victim_move_frame(previous, frames_in_move) < u64::from(first_active) {
                return None;
            }
            let move_start = self.index.saturating_sub(frames_in_move);
            let stun = self.fresh_shield_stun_frame(move_start, before)?;
            let active_from = i64::from(first_active) - 1;
            let connected = stun as i64 - move_start as i64 >= active_from
                || self
                    .victim_state(stun)
                    .is_some_and(|s| i64::from(s.action_frame_counter) >= active_from);
            return connected.then_some(move_id);
        }

        // Rolls and shield punishes are their own rules.
        let id = previous.action_state_id;
        if is_shield_roll_state(id)
            || current.is_some_and(|s| is_shield_roll_state(s.action_state_id))
            || is_shield_break_or_stun_state(id)
            || is_shield_state(id)
            || is_shield_stun_state(id)
            || self.is_early_shield_drop(before)
        {
            return None;
        }

        // In the forced lag of a move.
        if is_forced_post_attack_lag_state(id) {
            if let Some(swing) = self.preceding_forced_lag_move() {
                let hit_shield = swing.move_id != NeutralMoveId::Grab
                    && self
                        .fresh_shield_stun_frame(swing.start, before.min(swing.end + 2))
                        .is_some();
                return hit_shield.then_some(swing.move_id);
            }
        }

        self.punished_after_shield_hit(before)
    }

    /// The victim left a move that hit shield and was punished out of shield right away.
    fn punished_after_shield_hit(&self, before: usize) -> Option<NeutralMoveId> {
        let mut last = None;
        for f in Self::frames_before(self.index, 35) {
            let Some(state) = self.victim_state(f) else {
                break;
            };
            let id = state.action_state_id;
            if in_hitstun(state)
                || is_capture_state(id)
                || is_shield_roll_state(id)
                || is_shield_state(id)
                || is_shield_break_or_stun_state(id)
            {
                return None;
            }
            if let Some(move_id) = self.move_of(state) {
                last = Some((f, move_id, state.character_id));
                break;
            }
        }
        let (move_end, move_id, character_id) = last?;
        if move_id == NeutralMoveId::Grab {
            return None;
        }

        let frames_in_move = self.consecutive_move_frames(move_end, self.victim, move_id);
        let move_start = (move_end + 1).saturating_sub(frames_in_move);
        let cursor = self.skip_leading_post_attack_lag(move_end);
        if self.index - cursor > MAX_SHIELD_PRESSURE_ACTIONABLE_FRAMES {
            return None;
        }

        let stun = self
            .fresh_shield_stun_frame(move_start, before.min(move_end + 2))
            .or_else(|| {
                // Later stun still counts if it came from the move's own projectile.
                (move_end + 3..self.index).rev().find(|&f| {
                    self.fresh_shield_stun_frame(f, f).is_some()
                        && find_allowed_projectile_near_target(
                            self.replay,
                            f,
                            character_id,
                            self.attacker,
                            PROJECTILE_PRIMARY_MAX_DIST,
                        )
                        .is_some_and(|projectile| projectile.move_id == move_id)
                })
            })?;

        self.is_direct_out_of_shield_punish(self.shield_stun_end(stun), cursor - 1)
            .then_some(move_id)
    }

    /// Whether the shield drop that `from` is part of got the victim out of shield pressure.
    pub(super) fn shield_drop_escaped_shield_stun(&self, from: usize) -> bool {
        let id = |f| self.victim_state(f).map(|s| s.action_state_id);
        let mut drop_start = from;
        while drop_start > 0 && id(drop_start - 1) == Some(ActionStateId::SHIELD_DROP) {
            drop_start -= 1;
        }
        for state_id in Self::frames_before(drop_start, 12).map(id) {
            let Some(state_id) = state_id else {
                break;
            };
            if is_shield_stun_state(state_id) {
                return true;
            }
            if !is_shield_state(state_id) {
                break;
            }
        }
        false
    }
}
