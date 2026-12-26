//! Whether a fighter off Dream Land can still get back: a search over each one's recovery
//! physics. NA fighters and their JP variants.

mod common;
mod donkey_kong;
mod falcon;
mod fox;
mod frames;
mod kirby;
mod link;
mod mario_luigi;
mod ness;
mod no_up_b;
mod pikachu;
mod samus;

pub use ness::ness_pkt1_hits_dream_land;

use common::{facing_toward_stage, to_recovery_verdict, Motion};
pub(crate) use common::{LEDGE_L_X, LEDGE_R_X};

const CHAR_MARIO: u8 = 0x00;
const CHAR_FOX: u8 = 0x01;
const CHAR_DONKEY_KONG: u8 = 0x02;
const CHAR_SAMUS: u8 = 0x03;
const CHAR_LUIGI: u8 = 0x04;
const CHAR_LINK: u8 = 0x05;
const CHAR_YOSHI: u8 = 0x06;
const CHAR_FALCON: u8 = 0x07;
const CHAR_KIRBY: u8 = 0x08;
const CHAR_PIKACHU: u8 = 0x09;
const CHAR_JIGGLYPUFF: u8 = 0x0a;
const CHAR_NESS: u8 = 0x0b;

const CHAR_MARIO_JP: u8 = 0x2a;
const CHAR_LUIGI_JP: u8 = 0x2b;
const CHAR_FALCON_JP: u8 = 0x28;
const CHAR_KIRBY_JP: u8 = 0x30;
const CHAR_FOX_JP: u8 = 0x29;
const CHAR_DONKEY_KONG_JP: u8 = 0x2c;
const CHAR_SAMUS_JP: u8 = 0x24;
const CHAR_LINK_JP: u8 = 0x27;
const CHAR_YOSHI_JP: u8 = 0x31;
const CHAR_PIKACHU_JP: u8 = 0x32;
const CHAR_JIGGLYPUFF_JP: u8 = 0x2e;
const CHAR_NESS_JP: u8 = 0x25;

/// The character ids [`classify`] can judge.
pub const SUPPORTED_CHARACTERS: [u8; 24] = [
    CHAR_MARIO,
    CHAR_FOX,
    CHAR_DONKEY_KONG,
    CHAR_SAMUS,
    CHAR_LUIGI,
    CHAR_LINK,
    CHAR_YOSHI,
    CHAR_PIKACHU,
    CHAR_JIGGLYPUFF,
    CHAR_FALCON,
    CHAR_KIRBY,
    CHAR_NESS,
    CHAR_MARIO_JP,
    CHAR_FOX_JP,
    CHAR_DONKEY_KONG_JP,
    CHAR_SAMUS_JP,
    CHAR_LUIGI_JP,
    CHAR_LINK_JP,
    CHAR_YOSHI_JP,
    CHAR_PIKACHU_JP,
    CHAR_JIGGLYPUFF_JP,
    CHAR_FALCON_JP,
    CHAR_KIRBY_JP,
    CHAR_NESS_JP,
];

/// The name of a supported character.
pub fn character_name(character_id: u8) -> Option<&'static str> {
    Some(match character_id {
        CHAR_MARIO => "Mario",
        CHAR_FOX => "Fox",
        CHAR_DONKEY_KONG => "Donkey Kong",
        CHAR_SAMUS => "Samus",
        CHAR_LUIGI => "Luigi",
        CHAR_LINK => "Link",
        CHAR_YOSHI => "Yoshi",
        CHAR_FALCON => "Captain Falcon",
        CHAR_KIRBY => "Kirby",
        CHAR_PIKACHU => "Pikachu",
        CHAR_JIGGLYPUFF => "Jigglypuff",
        CHAR_NESS => "Ness",
        CHAR_MARIO_JP => "Mario (JP)",
        CHAR_FOX_JP => "Fox (JP)",
        CHAR_DONKEY_KONG_JP => "Donkey Kong (JP)",
        CHAR_SAMUS_JP => "Samus (JP)",
        CHAR_LUIGI_JP => "Luigi (JP)",
        CHAR_LINK_JP => "Link (JP)",
        CHAR_YOSHI_JP => "Yoshi (JP)",
        CHAR_FALCON_JP => "Captain Falcon (JP)",
        CHAR_KIRBY_JP => "Kirby (JP)",
        CHAR_PIKACHU_JP => "Pikachu (JP)",
        CHAR_JIGGLYPUFF_JP => "Jigglypuff (JP)",
        CHAR_NESS_JP => "Ness (JP)",
        _ => return None,
    })
}

pub(crate) const ACTION_STATE_JUMP_AERIAL_F: u16 = 0x018;
pub(crate) const ACTION_STATE_JUMP_AERIAL_B: u16 = 0x019;

// The committed aerial up-B states: the move has launched and ends in helpless fall, so a fresh
// jump and up-B is impossible. Windup states are left out, except Ness's, which already lock out
// his double jump. Yoshi's and Jigglypuff's up-Bs are not recoveries.
const ACTION_STATE_PIKACHU_SPECIAL_AIR_HI: u16 = 0x0ec;
const ACTION_STATE_PIKACHU_SPECIAL_AIR_HI_END: u16 = 0x0ed;
const ACTION_STATE_MARIO_SPECIAL_HI: u16 = 0x0e1;
const ACTION_STATE_MARIO_SPECIAL_AIR_HI: u16 = 0x0e2;
const ACTION_STATE_MARIO_SPECIAL_AIR_LW: u16 = 0x0e4;
const ACTION_STATE_FOX_SPECIAL_AIR_HI: u16 = 0x0e8;
const ACTION_STATE_FOX_SPECIAL_AIR_HI_END: u16 = 0x0ea;
const ACTION_STATE_FOX_SPECIAL_AIR_HI_BOUND: u16 = 0x0eb;
const ACTION_STATE_DK_SPECIAL_AIR_HI: u16 = 0x0e7;
const ACTION_STATE_SAMUS_SPECIAL_AIR_HI: u16 = 0x0e4;
const ACTION_STATE_LINK_SPECIAL_AIR_HI: u16 = 0x0e4;
const ACTION_STATE_FALCON_SPECIAL_AIR_HI: u16 = 0x0ee;
const ACTION_STATE_KIRBY_SPECIAL_AIR_HI: u16 = 0x102;
const ACTION_STATE_KIRBY_SPECIAL_AIR_HI_FALL: u16 = 0x103;
const ACTION_STATE_NESS_SPECIAL_AIR_HI_START: u16 = 0x0e8;
const ACTION_STATE_NESS_SPECIAL_AIR_HI_HOLD: u16 = 0x0e9;
const ACTION_STATE_NESS_SPECIAL_AIR_HI_END: u16 = 0x0ea;
const ACTION_STATE_NESS_SPECIAL_AIR_HI_BOUND: u16 = 0x0eb;
const ACTION_STATE_NESS_SPECIAL_AIR_HI_JIBAKU: u16 = 0x0ec;

/// Whether the fighter is in a committed aerial up-B, where it can no longer jump, delay or start
/// a fresh one.
pub(crate) fn is_committed_special_air_hi_state(character_id: u8, action_state_id: u16) -> bool {
    let states: &[u16] = match character_id {
        // The grounded Super Jump Punch keeps its state after leaving the floor.
        CHAR_MARIO | CHAR_MARIO_JP | CHAR_LUIGI | CHAR_LUIGI_JP => &[
            ACTION_STATE_MARIO_SPECIAL_HI,
            ACTION_STATE_MARIO_SPECIAL_AIR_HI,
        ],
        CHAR_PIKACHU | CHAR_PIKACHU_JP => &[
            ACTION_STATE_PIKACHU_SPECIAL_AIR_HI,
            ACTION_STATE_PIKACHU_SPECIAL_AIR_HI_END,
        ],
        CHAR_FOX | CHAR_FOX_JP => &[
            ACTION_STATE_FOX_SPECIAL_AIR_HI,
            ACTION_STATE_FOX_SPECIAL_AIR_HI_END,
            ACTION_STATE_FOX_SPECIAL_AIR_HI_BOUND,
        ],
        CHAR_DONKEY_KONG | CHAR_DONKEY_KONG_JP => &[ACTION_STATE_DK_SPECIAL_AIR_HI],
        CHAR_SAMUS | CHAR_SAMUS_JP => &[ACTION_STATE_SAMUS_SPECIAL_AIR_HI],
        CHAR_LINK | CHAR_LINK_JP => &[ACTION_STATE_LINK_SPECIAL_AIR_HI],
        CHAR_FALCON | CHAR_FALCON_JP => &[ACTION_STATE_FALCON_SPECIAL_AIR_HI],
        CHAR_KIRBY | CHAR_KIRBY_JP => &[
            ACTION_STATE_KIRBY_SPECIAL_AIR_HI,
            ACTION_STATE_KIRBY_SPECIAL_AIR_HI_FALL,
        ],
        CHAR_NESS | CHAR_NESS_JP => &[
            ACTION_STATE_NESS_SPECIAL_AIR_HI_START,
            ACTION_STATE_NESS_SPECIAL_AIR_HI_HOLD,
            ACTION_STATE_NESS_SPECIAL_AIR_HI_END,
            ACTION_STATE_NESS_SPECIAL_AIR_HI_BOUND,
            ACTION_STATE_NESS_SPECIAL_AIR_HI_JIBAKU,
        ],
        _ => &[],
    };
    states.contains(&action_state_id)
}

/// Whether the fighter is in Mario's or Luigi's aerial Tornado, which cannot be interrupted.
pub(crate) fn is_committed_special_air_lw_state(character_id: u8, action_state_id: u16) -> bool {
    matches!(
        character_id,
        CHAR_MARIO | CHAR_MARIO_JP | CHAR_LUIGI | CHAR_LUIGI_JP
    ) && action_state_id == ACTION_STATE_MARIO_SPECIAL_AIR_LW
}

/// What becomes of a fighter trying to get back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum RecoveryVerdict {
    /// Neither the stage nor the ledge is reachable.
    Dead,
    /// Only the ledge is, so survival depends on it being free.
    DeadIfLedgeOccupied,
    /// The fighter can land on the stage.
    ReachesStage,
    /// Not assessed, such as a turnaround the model does not cover.
    NotImplemented,
}

/// The situation [`classify`] judges, as a state frame records it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecoveryInput {
    pub character_id: u8,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub jumps_remaining: u8,
    pub action_state_id: u16,
    /// 1 right, -1 left.
    pub facing_direction: i32,
    /// False on stages without Dream Land's platforms (omega stages).
    pub platforms: bool,
}

/// Whether the fighter can get back. `None` if the character, jump count or action state is out
/// of the model's scope.
pub fn classify(input: &RecoveryInput) -> Option<RecoveryVerdict> {
    let RecoveryInput {
        character_id,
        x,
        y,
        vx,
        vy,
        jumps_remaining: jumps,
        action_state_id,
        facing_direction,
        platforms,
    } = *input;
    if is_committed_special_air_hi_state(character_id, action_state_id)
        || is_committed_special_air_lw_state(character_id, action_state_id)
        || !SUPPORTED_CHARACTERS.contains(&character_id)
        || jumps > 1
    {
        return None;
    }

    // Yoshi's and Ness's double jumps move them by their animations, so the velocity recorded
    // during one says nothing.
    if matches!(
        character_id,
        CHAR_YOSHI | CHAR_YOSHI_JP | CHAR_NESS | CHAR_NESS_JP
    ) && matches!(
        action_state_id,
        ACTION_STATE_JUMP_AERIAL_F | ACTION_STATE_JUMP_AERIAL_B
    ) {
        return None;
    }

    let start = Motion { x, y, vx, vy };
    let facing_away = !facing_toward_stage(x, facing_direction);
    Some(match character_id {
        // Super Jump Punch can turn around.
        CHAR_MARIO | CHAR_MARIO_JP => to_recovery_verdict(mario_luigi::recovery_outcomes(
            start,
            jumps,
            false,
            character_id == CHAR_MARIO_JP,
        )),
        CHAR_LUIGI | CHAR_LUIGI_JP => to_recovery_verdict(mario_luigi::recovery_outcomes(
            start,
            jumps,
            true,
            character_id == CHAR_LUIGI_JP,
        )),
        CHAR_LINK | CHAR_LINK_JP => {
            let verdict = to_recovery_verdict(link::recovery_outcomes(
                start,
                jumps,
                character_id == CHAR_LINK_JP,
            ));
            // Link's turnaround is too slow to be of use.
            if facing_away && verdict == RecoveryVerdict::DeadIfLedgeOccupied {
                RecoveryVerdict::Dead
            } else {
                verdict
            }
        }
        // Quick Attack aims anywhere.
        CHAR_PIKACHU | CHAR_PIKACHU_JP => {
            to_recovery_verdict(pikachu::recovery_outcomes(start, jumps))
        }
        CHAR_SAMUS | CHAR_SAMUS_JP => {
            let verdict = to_recovery_verdict(samus::recovery_outcomes(start, jumps));
            // Turning around with Charge Shot is not modelled.
            if facing_away && verdict != RecoveryVerdict::Dead {
                RecoveryVerdict::NotImplemented
            } else {
                verdict
            }
        }
        CHAR_DONKEY_KONG | CHAR_DONKEY_KONG_JP => {
            let verdict = to_recovery_verdict(donkey_kong::recovery_outcomes(
                start,
                jumps,
                character_id == CHAR_DONKEY_KONG_JP,
            ));
            // Turning around with neutral-B is not modelled.
            if facing_away && verdict != RecoveryVerdict::Dead {
                RecoveryVerdict::NotImplemented
            } else {
                verdict
            }
        }
        // Fire Fox aims anywhere.
        CHAR_FOX | CHAR_FOX_JP => to_recovery_verdict(fox::recovery_outcomes(start, jumps)),
        // Both can turn around with a double jump.
        CHAR_YOSHI | CHAR_YOSHI_JP => to_recovery_verdict(no_up_b::yoshi_recovery_outcomes(
            start,
            jumps,
            character_id == CHAR_YOSHI_JP,
        )),
        CHAR_JIGGLYPUFF | CHAR_JIGGLYPUFF_JP => {
            to_recovery_verdict(no_up_b::jigglypuff_recovery_outcomes(start, jumps))
        }
        CHAR_FALCON | CHAR_FALCON_JP => to_recovery_verdict(falcon::recovery_outcomes(
            start,
            jumps,
            character_id == CHAR_FALCON_JP,
        )),
        CHAR_KIRBY | CHAR_KIRBY_JP => {
            let verdict = to_recovery_verdict(kirby::recovery_outcomes(start, jumps));
            // A double jump turns Kirby around, but Final Cutter cannot: without the jump,
            // grabbing the ledge would take a turnaround with neutral-B, which is not modelled.
            if jumps == 0 && facing_away && verdict == RecoveryVerdict::DeadIfLedgeOccupied {
                RecoveryVerdict::NotImplemented
            } else {
                verdict
            }
        }
        CHAR_NESS | CHAR_NESS_JP => ness::recovery_verdict(
            start,
            jumps,
            facing_direction,
            character_id == CHAR_NESS_JP,
            platforms,
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod recovery_tests {
    use super::*;

    fn samus(x: f64, y: f64, vx: f64) -> Option<RecoveryVerdict> {
        classify(&RecoveryInput {
            character_id: 3,
            x,
            y,
            vx,
            vy: -42.0,
            jumps_remaining: 1,
            action_state_id: 0x1a,
            facing_direction: if x > 0.0 { -1 } else { 1 },
            platforms: true,
        })
    }

    #[test]
    fn samus_bombs_carry_her_farther_than_falling() {
        // Both from real games, recovered with a Bomb and then Screw Attack.
        assert_ne!(samus(8301.0, 3711.0, -2.1), Some(RecoveryVerdict::Dead));
        assert_ne!(samus(-7765.0, 2523.0, 2.0), Some(RecoveryVerdict::Dead));
        // Only the ledge is in reach of a plain fall.
        assert_eq!(
            classify(&RecoveryInput {
                character_id: 3,
                x: -5460.0,
                y: 1557.0,
                vx: 0.0,
                vy: -10.0,
                jumps_remaining: 0,
                action_state_id: 0x1a,
                facing_direction: 1,
                platforms: true,
            }),
            Some(RecoveryVerdict::ReachesStage)
        );
    }

    #[test]
    fn fox_passes_the_ledge_while_charging_and_can_dash_on_to_the_stage() {
        assert_eq!(
            classify(&RecoveryInput {
                character_id: 1,
                x: -2547.0,
                y: -319.0,
                vx: 0.0,
                vy: 0.0,
                jumps_remaining: 0,
                action_state_id: 0x1a,
                facing_direction: 1,
                platforms: true,
            }),
            Some(RecoveryVerdict::ReachesStage)
        );
    }

    #[test]
    fn falcon_cannot_catch_the_ledge_early_in_the_dive_s_descent() {
        assert_eq!(
            classify(&RecoveryInput {
                character_id: 7,
                x: -3637.0,
                y: -1766.0,
                vx: 0.0,
                vy: 0.0,
                jumps_remaining: 0,
                action_state_id: 0x1a,
                facing_direction: 1,
                platforms: true,
            }),
            Some(RecoveryVerdict::Dead)
        );
    }

    #[test]
    fn samus_falls_for_longer_than_90_frames_before_she_has_to_act() {
        assert_ne!(samus(8220.0, 3408.0, -2.1), Some(RecoveryVerdict::Dead));
    }
}
