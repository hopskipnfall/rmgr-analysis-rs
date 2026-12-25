//! Reading back over the frames that led to a hit.

use rmgr::{is_capture_state, is_shield_stun_state, ActionStateId, PortIndex, Replay, StateFrame};

use crate::neutral_moves::{classify_action_state_to_move, NeutralMoveId};

use super::states::{
    in_hitstun, is_fall, is_forced_post_attack_lag_state, is_post_attack_lag_or_missed_z_state,
};

/// A hit or grab by `attacker` on `victim`.
#[derive(Clone, Copy)]
pub(super) struct Hit<'a> {
    pub replay: &'a Replay,
    pub index: usize,
    pub victim: PortIndex,
    pub attacker: PortIndex,
}

/// One move, from its first frame to its last.
pub(super) struct Swing {
    pub move_id: NeutralMoveId,
    pub start: usize,
    pub end: usize,
}

impl<'a> Hit<'a> {
    pub fn state(&self, frame_index: usize, port: PortIndex) -> Option<&'a StateFrame> {
        self.replay
            .frames
            .get(frame_index)?
            .port(port)?
            .state
            .as_ref()
    }

    pub fn victim_state(&self, frame_index: usize) -> Option<&'a StateFrame> {
        self.state(frame_index, self.victim)
    }

    pub fn attacker_state(&self, frame_index: usize) -> Option<&'a StateFrame> {
        self.state(frame_index, self.attacker)
    }

    /// The frames before `end`, latest first, at most `count` of them.
    pub fn frames_before(end: usize, count: usize) -> impl Iterator<Item = usize> {
        (0..end).rev().take(count)
    }

    pub fn move_of(&self, state: &StateFrame) -> Option<NeutralMoveId> {
        classify_action_state_to_move(
            state.action_state_id,
            Some(state.character_id),
            Some(&self.replay.header.good_name),
        )
    }

    /// How many frames up to `from` the fighter has been in this one use of `move_id`.
    pub fn consecutive_move_frames(
        &self,
        from: usize,
        port: PortIndex,
        move_id: NeutralMoveId,
    ) -> usize {
        let mut count = 0;
        let mut next: Option<&StateFrame> = None;
        for f in (0..=from).rev().take(60) {
            let Some(state) = self.state(f, port) else {
                break;
            };
            if self.move_of(state) != Some(move_id) {
                break;
            }
            // Stop where the move started over, or at another phase of the jab. The phases of a
            // special stay together.
            if next.is_some_and(|next| {
                (state.action_state_id == next.action_state_id
                    && state.action_frame_counter > next.action_frame_counter)
                    || (move_id == NeutralMoveId::Jab
                        && state.action_state_id != next.action_state_id)
            }) {
                break;
            }
            next = Some(state);
            count += 1;
        }
        count
    }

    /// The victim's action frame at the hit, had the move not been interrupted. `previous` is
    /// the victim one frame before it.
    pub fn victim_move_frame(&self, previous: &StateFrame, frames_in_move: usize) -> u64 {
        let stuck = self
            .index
            .checked_sub(2)
            .and_then(|f| self.victim_state(f))
            .is_some_and(|before| {
                before.action_state_id == previous.action_state_id
                    && before.action_frame_counter == previous.action_frame_counter
            });
        // Replays made up without action frames count the frames spent in the move instead.
        if stuck {
            frames_in_move as u64
        } else {
            u64::from(previous.action_frame_counter) + 1
        }
    }

    /// Whether the attacker was freshly hit, shield-stunned or caught on a frame of the range.
    /// Hitstun or shield stun left over from before does not count.
    pub fn attacker_was_hit_or_shielded(&self, start: usize, end: usize) -> bool {
        (start.max(1)..=end).any(|f| {
            let (Some(curr), Some(prev)) = (self.attacker_state(f), self.attacker_state(f - 1))
            else {
                return false;
            };
            curr.damage_percent > prev.damage_percent
                || curr.combo_hit_count > prev.combo_hit_count
                || (in_hitstun(curr)
                    && (!in_hitstun(prev) || curr.hitstun_counter > prev.hitstun_counter))
                || (is_shield_stun_state(curr.action_state_id)
                    && (!is_shield_stun_state(prev.action_state_id)
                        || curr.action_frame_counter < prev.action_frame_counter))
                || (is_capture_state(curr.action_state_id)
                    && !is_capture_state(prev.action_state_id))
        })
    }

    /// The latest frame of the range on which the attacker entered shield stun, or was stunned
    /// again by a multi-hit move.
    pub fn fresh_shield_stun_frame(&self, start: usize, end: usize) -> Option<usize> {
        (start..=end).rev().find(|&f| {
            let Some(curr) = self
                .attacker_state(f)
                .filter(|s| is_shield_stun_state(s.action_state_id))
            else {
                return false;
            };
            f == 0
                || self.attacker_state(f - 1).is_none_or(|prev| {
                    !is_shield_stun_state(prev.action_state_id)
                        || curr.action_frame_counter < prev.action_frame_counter
                })
        })
    }

    /// The last frame of the shield stun that began on `from`.
    pub fn shield_stun_end(&self, from: usize) -> usize {
        let mut end = from;
        while end + 1 < self.index
            && self
                .attacker_state(end + 1)
                .is_some_and(|s| is_shield_stun_state(s.action_state_id))
        {
            end += 1;
        }
        end
    }

    /// The move whose landing or special-fall lag the victim is in just before the hit. Any
    /// frame on which the victim could act ends the search.
    pub fn preceding_forced_lag_move(&self) -> Option<Swing> {
        let mut swing: Option<Swing> = None;
        // The state on the earliest frame of the swing found so far.
        let mut earliest: Option<&StateFrame> = None;
        let mut bridging_fall_frames = 0;

        for f in Self::frames_before(self.index, 35) {
            let Some(state) = self.victim_state(f) else {
                break;
            };
            if in_hitstun(state) || is_capture_state(state.action_state_id) {
                break;
            }

            if let Some(move_id) = self.move_of(state) {
                match &mut swing {
                    None => {
                        swing = Some(Swing {
                            move_id,
                            start: f,
                            end: f,
                        });
                    }
                    Some(swing) => {
                        let another = move_id != swing.move_id
                            || earliest.is_some_and(|next| {
                                (state.action_state_id == next.action_state_id
                                    && state.action_frame_counter > next.action_frame_counter)
                                    || (move_id == NeutralMoveId::Jab
                                        && state.action_state_id != next.action_state_id)
                            });
                        if another {
                            break;
                        }
                        swing.start = f;
                    }
                }
                earliest = Some(state);
                continue;
            }

            if swing.is_some() {
                break;
            }
            if is_forced_post_attack_lag_state(state.action_state_id) {
                continue;
            }
            // A couple of falling frames between an aerial and its landing.
            if is_fall(state.action_state_id) && bridging_fall_frames < 2 {
                bridging_fall_frames += 1;
                continue;
            }
            break;
        }

        swing.filter(|swing| self.index - swing.end <= 30)
    }

    /// The first frame after `move_end` on which the victim is past the move's forced or
    /// missed Z-cancel lag.
    pub fn skip_leading_post_attack_lag(&self, move_end: usize) -> usize {
        let id = |f| self.victim_state(f).map(|s| s.action_state_id);
        let mut cursor = move_end + 1;
        let mut bridging_fall_frames = 0;
        while cursor < self.index && bridging_fall_frames < 2 && id(cursor).is_some_and(is_fall) {
            bridging_fall_frames += 1;
            cursor += 1;
        }
        let lagging = |f| id(f).is_some_and(is_post_attack_lag_or_missed_z_state);
        if cursor < self.index && lagging(cursor) {
            while cursor < self.index && lagging(cursor) {
                cursor += 1;
            }
            return cursor;
        }
        move_end + 1
    }

    /// Whether the victim is just out of shield by dropping through a platform. A longer fall in
    /// that state is just being airborne.
    pub fn is_early_shield_drop(&self, from: usize) -> bool {
        /// Frames in `ShieldDrop` that still count as leaving the shield.
        const MAX_EARLY_SHIELD_DROP_FRAMES: usize = 11;

        let dropping = |f| {
            self.victim_state(f)
                .is_some_and(|s| s.action_state_id == ActionStateId::SHIELD_DROP)
        };
        dropping(from)
            && (0..=from)
                .rev()
                .take(MAX_EARLY_SHIELD_DROP_FRAMES + 1)
                .take_while(|&f| dropping(f))
                .count()
                <= MAX_EARLY_SHIELD_DROP_FRAMES
    }

    /// The first frame of the attacker's punishing move, or the hit frame if none is out (a
    /// lingering projectile).
    pub fn attacker_punish_start(&self) -> usize {
        let move_at = |f| self.attacker_state(f).and_then(|s| self.move_of(s));
        if let Some(move_id) = move_at(self.index) {
            let frames = self.consecutive_move_frames(self.index, self.attacker, move_id);
            return (self.index + 1).saturating_sub(frames);
        }
        if let Some(before) = self.index.checked_sub(1) {
            if let Some(move_id) = move_at(before) {
                let frames = self.consecutive_move_frames(before, self.attacker, move_id);
                return self.index.saturating_sub(frames);
            }
        }
        self.index
    }
}
