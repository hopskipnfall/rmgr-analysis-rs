//! Who holds Link's bomb, in replays that do not say (`smash64` familyVersion 6 and older).
//!
//! Those record a held bomb at its offset from the holder's hand, not at a place on the stage. A
//! fighter comes to hold one by pulling it out (Link's down special) or by picking up a free one.

use std::borrow::Cow;
use std::collections::HashMap;

use rmgr::{is_item_held, Frame, ITKind, ItemLinkId, ItemUpdate, PortIndex, Replay, PORT_COUNT};

use crate::character_specials::is_link_like;
use crate::combo_meter::improve_combo_meter;

const HAND_OFFSET: [f64; 3] = [-69.791, 341.639, 113.819];
const OFFSET_TOLERANCE: f64 = 0.01;
/// Picking an item up.
const LIGHT_GET_STATE: u16 = 0x64;

/// Link's down special, on the ground and in the air.
const fn is_pull_state(id: u16) -> bool {
    matches!(id, 0xeb | 0xec)
}

type Taken = [bool; PORT_COUNT];

/// Decided by the file alone, never by what its items look like.
fn records_holders(replay: &Replay) -> bool {
    replay.has_item_holder_data || replay.header.family_version >= 7
}

fn is_bomb(item: &ItemUpdate) -> bool {
    item.link_id == ItemLinkId::ITEM && item.kind == ITKind::BOMB
}

fn is_at_hand_offset(item: &ItemUpdate) -> bool {
    [item.position_x, item.position_y, item.position_z]
        .iter()
        .zip(HAND_OFFSET)
        .all(|(&at, offset)| (f64::from(at) - offset).abs() <= OFFSET_TOLERANCE)
}

/// The fighter nearest `from` who is picking something up.
fn picking_up(frame: &Frame, from: (f64, f64), taken: &Taken) -> Option<PortIndex> {
    let mut best = None;
    let mut best_distance = f64::INFINITY;
    for (port, data) in frame.ports.iter().enumerate() {
        let Some(state) = data.as_ref().and_then(|d| d.state.as_ref()) else {
            continue;
        };
        if taken[port] || state.action_state_id != LIGHT_GET_STATE {
            continue;
        }
        let dx = f64::from(state.position_x) - from.0;
        let dy = f64::from(state.position_y) - from.1;
        let distance = dx * dx + dy * dy;
        if distance < best_distance {
            best = Some(port as PortIndex);
            best_distance = distance;
        }
    }
    best
}

/// The Link furthest into pulling a bomb out.
fn pulling(frame: &Frame, taken: &Taken) -> Option<PortIndex> {
    let mut best = None;
    let mut best_frames = None;
    for (port, data) in frame.ports.iter().enumerate() {
        let Some(state) = data.as_ref().and_then(|d| d.state.as_ref()) else {
            continue;
        };
        if taken[port] || !is_link_like(state.character_id) || !is_pull_state(state.action_state_id)
        {
            continue;
        }
        if best_frames.is_none_or(|most| state.action_frame_counter > most) {
            best = Some(port as PortIndex);
            best_frames = Some(state.action_frame_counter);
        }
    }
    best
}

/// A holder to set: frame index, item index, port.
type Holder = (usize, usize, PortIndex);

fn find_item_holders(replay: &Replay) -> Vec<Holder> {
    if records_holders(replay) {
        return Vec::new();
    }
    let mut found = Vec::new();
    // The bombs of the frame before, by object address.
    let mut held_by: HashMap<u32, PortIndex> = HashMap::new();
    let mut free_at: HashMap<u32, (f64, f64)> = HashMap::new();

    for (index, frame) in replay.frames.iter().enumerate() {
        if !frame.items.iter().any(is_bomb) {
            held_by.clear();
            free_at.clear();
            continue;
        }
        let held_before = std::mem::take(&mut held_by);
        let free_before = std::mem::take(&mut free_at);
        let mut taken = Taken::default();
        let mut unclaimed = Vec::new();
        let mut hold = |address: u32, port: PortIndex, taken: &mut Taken| {
            held_by.insert(address, port);
            if let Some(slot) = taken.get_mut(usize::from(port)) {
                *slot = true;
            }
        };
        // Bombs already in a hand first, so that their holders cannot take another.
        for (i, item) in frame.items.iter().enumerate().filter(|(_, it)| is_bomb(it)) {
            let address = item.object_address;
            if item.holder_port.is_some() || !is_at_hand_offset(item) {
                match item.holder_port.filter(|_| is_item_held(item)) {
                    Some(port) => hold(address, port, &mut taken),
                    None => {
                        let at = (f64::from(item.position_x), f64::from(item.position_y));
                        free_at.insert(address, at);
                    }
                }
            } else if let Some(&port) = held_before.get(&address) {
                found.push((index, i, port));
                hold(address, port, &mut taken);
            } else {
                unclaimed.push((i, address));
            }
        }
        for (i, address) in unclaimed {
            let port = free_before
                .get(&address)
                .and_then(|&from| picking_up(frame, from, &taken))
                .or_else(|| pulling(frame, &taken));
            if let Some(port) = port {
                found.push((index, i, port));
                hold(address, port, &mut taken);
            }
        }
    }
    found
}

fn set_item_holders(replay: &mut Cow<'_, Replay>, holders: &[Holder]) {
    if holders.is_empty() {
        return;
    }
    let frames = &mut replay.to_mut().frames;
    for &(frame, item, port) in holders {
        frames[frame].items[item].holder_port = Some(port);
    }
}

/// Returns the replay with `holder_port` set on every held bomb of a file that does not record item
/// holders. Its position stays as recorded, and is not a place on the stage: draw a held item with
/// [`get_held_item_placement`](crate::drawing::get_held_item_placement). `has_item_holder_data`
/// still describes the file. A file that records holders (`familyVersion` 7 and later) is returned
/// as it is.
///
/// [`Game::new`](crate::Game::new) does this itself; use it alone to draw a replay.
#[must_use]
pub fn assign_item_holders(replay: &Replay) -> Cow<'_, Replay> {
    let mut result = Cow::Borrowed(replay);
    set_item_holders(&mut result, &find_item_holders(replay));
    result
}

/// Whether the replay has any held item once holders are assigned.
pub(crate) fn has_held_item(replay: &Replay) -> bool {
    replay
        .frames
        .iter()
        .any(|f| f.items.iter().any(is_item_held))
        || !find_item_holders(replay).is_empty()
}

/// The replay as the library reads it: with the improved combo meter, and with the holders of held
/// bombs.
pub(crate) fn correct_replay(replay: &Replay) -> Cow<'_, Replay> {
    let mut result = improve_combo_meter(replay);
    let holders = find_item_holders(&result);
    set_item_holders(&mut result, &holders);
    result
}

#[cfg(test)]
mod tests {
    use rmgr::{FramePortData, StateFrame};

    use super::*;
    use crate::drawing::{extract_bomb_explosions, should_draw_synthetic_held_item};
    use crate::{analyze_match, AnalyzeOptions, Game};

    const LINK: u8 = 0x05;
    const YOUNG_LINK: u8 = 0x1f;
    const FOX: u8 = 0x01;
    const PULL: u16 = 0xeb;
    const AIR_PULL: u16 = 0xec;
    const GET: u16 = LIGHT_GET_STATE;
    const WAIT: u16 = 0x0a;

    fn bomb() -> ItemUpdate {
        ItemUpdate {
            object_address: 0x8000,
            link_id: ItemLinkId::ITEM,
            kind: ITKind::BOMB,
            position_x: -69.791,
            position_y: 341.639,
            position_z: 113.819,
            ..ItemUpdate::default()
        }
    }

    fn free(x: f32, y: f32) -> ItemUpdate {
        ItemUpdate {
            position_x: x,
            position_y: y,
            position_z: 0.0,
            ..bomb()
        }
    }

    /// Each fighter: character, action state, x, frames into the state.
    fn frame(fighters: &[(u8, u16, f32, u32)], items: &[ItemUpdate]) -> Frame {
        let mut frame = Frame {
            items: items.to_vec(),
            ..Frame::default()
        };
        for (port, &(character_id, action_state_id, x, counter)) in fighters.iter().enumerate() {
            frame.ports[port] = Some(FramePortData {
                state: Some(StateFrame {
                    character_id,
                    action_state_id,
                    position_x: x,
                    action_frame_counter: counter,
                    ..StateFrame::default()
                }),
                ..FramePortData::default()
            });
        }
        frame
    }

    fn replay_of(frames: Vec<Frame>) -> Replay {
        Replay {
            frames,
            ..Replay::default()
        }
    }

    fn holders(replay: &Replay) -> Vec<Vec<Option<u8>>> {
        assign_item_holders(replay)
            .frames
            .iter()
            .map(|f| f.items.iter().map(|i| i.holder_port).collect())
            .collect()
    }

    #[test]
    fn a_pulled_bomb_stays_with_its_link() {
        let replay = replay_of(vec![
            frame(&[(FOX, WAIT, 0.0, 0), (LINK, PULL, 0.0, 0)], &[bomb()]),
            frame(&[(FOX, WAIT, 0.0, 0), (LINK, WAIT, 0.0, 0)], &[bomb()]),
        ]);
        assert_eq!(holders(&replay), [[Some(1)], [Some(1)]]);
    }

    #[test]
    fn every_link_pulls_bombs() {
        for character in [LINK, 0x13, 0x27, 0x23, YOUNG_LINK, 0x5b] {
            let replay = replay_of(vec![frame(&[(character, AIR_PULL, 0.0, 0)], &[bomb()])]);
            assert_eq!(holders(&replay), [[Some(0)]]);
        }
    }

    #[test]
    fn a_thrown_bomb_is_let_go_and_caught() {
        let replay = replay_of(vec![
            frame(&[(LINK, PULL, 0.0, 0), (FOX, WAIT, 0.0, 0)], &[bomb()]),
            frame(
                &[(LINK, WAIT, 0.0, 0), (FOX, WAIT, 0.0, 0)],
                &[free(500.0, 100.0)],
            ),
            frame(&[(LINK, WAIT, 0.0, 0), (FOX, GET, 600.0, 0)], &[bomb()]),
        ]);
        assert_eq!(holders(&replay), [[Some(0)], [None], [Some(1)]]);
    }

    #[test]
    fn the_nearest_fighter_picks_it_up() {
        let replay = replay_of(vec![
            frame(
                &[(FOX, WAIT, 0.0, 0), (FOX, WAIT, 0.0, 0)],
                &[free(500.0, 0.0)],
            ),
            frame(&[(FOX, GET, 100.0, 0), (FOX, GET, 450.0, 0)], &[bomb()]),
        ]);
        assert_eq!(holders(&replay), [[None], [Some(1)]]);
    }

    #[test]
    fn a_reused_address_is_a_new_pull() {
        let replay = replay_of(vec![
            frame(&[(LINK, PULL, 0.0, 0), (LINK, WAIT, 0.0, 0)], &[bomb()]),
            frame(
                &[(LINK, WAIT, 0.0, 0), (LINK, WAIT, 0.0, 0)],
                &[free(500.0, 100.0)],
            ),
            frame(&[(LINK, WAIT, 0.0, 0), (LINK, PULL, 0.0, 0)], &[bomb()]),
        ]);
        assert_eq!(holders(&replay), [[Some(0)], [None], [Some(1)]]);
    }

    #[test]
    fn held_bombs_are_settled_first() {
        let other = ItemUpdate {
            object_address: 0x9000,
            ..bomb()
        };
        let replay = replay_of(vec![
            frame(&[(LINK, PULL, 0.0, 0), (LINK, WAIT, 0.0, 0)], &[bomb()]),
            frame(
                &[(LINK, PULL, 0.0, 30), (LINK, PULL, 0.0, 10)],
                &[other, bomb()],
            ),
        ]);
        assert_eq!(holders(&replay), [vec![Some(0)], vec![Some(1), Some(0)]]);
    }

    #[test]
    fn the_link_furthest_into_the_pull_gets_it() {
        let fighters = [(LINK, PULL, 0.0, 3), (LINK, AIR_PULL, 0.0, 8)];
        let replay = replay_of(vec![frame(&fighters, &[bomb()])]);
        assert_eq!(holders(&replay), [[Some(1)]]);
    }

    #[test]
    fn a_bomb_nobody_could_hold_stays_as_recorded() {
        let fighters = [(LINK, WAIT, 0.0, 0), (FOX, PULL, 0.0, 0)];
        let replay = replay_of(vec![frame(&fighters, &[bomb()])]);
        assert!(matches!(assign_item_holders(&replay), Cow::Borrowed(_)));
    }

    #[test]
    fn a_file_that_records_holders_is_never_touched() {
        let unheld = ItemUpdate {
            holder_port: Some(0xff),
            ..bomb()
        };
        let pulling = [(LINK, PULL, 0.0, 0)];
        for (has_data, family_version) in [(true, 7), (true, 0), (false, 8)] {
            for items in [vec![unheld.clone()], vec![bomb()], vec![]] {
                let mut replay = replay_of(vec![frame(&pulling, &items)]);
                replay.has_item_holder_data = has_data;
                replay.header.family_version = family_version;
                assert!(matches!(assign_item_holders(&replay), Cow::Borrowed(_)));
            }
        }
    }

    #[test]
    fn the_input_is_not_changed() {
        let replay = replay_of(vec![frame(&[(LINK, PULL, 0.0, 0)], &[bomb()])]);
        let before = replay.clone();
        assert!(matches!(assign_item_holders(&replay), Cow::Owned(_)));
        assert_eq!(replay, before);
    }

    #[test]
    fn no_second_bomb_is_drawn() {
        let replay = replay_of(vec![frame(&[(LINK, PULL, 0.0, 0)], &[bomb()])]);
        assert!(!should_draw_synthetic_held_item(Some(&replay)));
        let assigned = assign_item_holders(&replay);
        assert!(!should_draw_synthetic_held_item(Some(&assigned)));
        let no_items = replay_of(vec![frame(&[(LINK, PULL, 0.0, 0)], &[])]);
        assert!(should_draw_synthetic_held_item(Some(&no_items)));
    }

    #[test]
    fn a_bomb_that_went_with_its_holder_does_not_explode() {
        let replay = replay_of(vec![
            frame(&[(LINK, PULL, 0.0, 0)], &[bomb()]),
            frame(&[(LINK, WAIT, 0.0, 0)], &[]),
        ]);
        assert!(extract_bomb_explosions(&replay).is_empty());
    }

    #[test]
    fn loading_with_holders_assigned_changes_no_result() {
        let bytes = include_bytes!("../fixtures/replays/20260813-175723-George-Harold.rmgr");
        let replay = rmgr::parse_replay(bytes).unwrap();
        let assigned = assign_item_holders(&replay);
        assert!(!replay
            .frames
            .iter()
            .any(|f| f.items.iter().any(is_item_held)));
        assert!(assigned
            .frames
            .iter()
            .any(|f| f.items.iter().any(is_item_held)));
        let options = AnalyzeOptions::default();
        assert_eq!(
            analyze_match(&Game::new(&replay), &options),
            analyze_match(&Game::new(&assigned), &options)
        );
        assert_eq!(
            extract_bomb_explosions(&replay),
            extract_bomb_explosions(&assigned)
        );
    }
}
