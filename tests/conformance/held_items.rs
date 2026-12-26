use rmgr::{ItemUpdate, Replay};
use rmgr_analysis::drawing::{
    get_held_item_placement, get_item_world_position, is_heavy_item, is_item_hidden_action,
    should_draw_link_special, should_draw_synthetic_held_item,
};
use serde_json::{json as value, Value};

use crate::support::{check_calls, check_table, fixture, from_json, json, mock_frame, table_names};

fn item(mock: &Value) -> ItemUpdate {
    mock_frame(&value!({ "items": [mock] })).items.remove(0)
}

/// The tests passed bare objects, not whole replays.
fn replay(mock: Option<&Value>) -> Option<Replay> {
    mock.map(|mock| Replay {
        has_item_holder_data: mock["hasItemHolderData"] == true,
        ..Replay::default()
    })
}

#[test]
fn held_items_calls() {
    check_calls("heldItems", &[], |call| {
        let held = || item(&call.args[0]);
        let frame = || mock_frame(&call.args[1]);
        let replay_arg = |i| {
            let whole = call.whole_replay(i).cloned();
            whole.or_else(|| replay(call.arg(i)))
        };
        Some(match call.name.as_str() {
            "getHeldItemPlacement" => {
                json(get_held_item_placement(&held(), &frame(), call.text(2)))
            }
            "getItemWorldPosition" => {
                json(get_item_world_position(&held(), &frame(), call.text(2)))
            }
            "isHeavyItem" => json(is_heavy_item(&held())),
            "isItemHiddenAction" => json(is_item_hidden_action(call.int(0) as u16)),
            "shouldDrawLinkSpecial" => json(should_draw_link_special(
                call.arg(0).map(from_json),
                replay_arg(1).as_ref(),
            )),
            "shouldDrawSyntheticHeldItem" => {
                json(should_draw_synthetic_held_item(replay_arg(0).as_ref()))
            }
            _ => return None,
        })
    });
}

#[test]
fn held_items_tables() {
    check_table("heldItems", "isItemHiddenAction", |id, _| {
        json(is_item_hidden_action(id as u16))
    });
    for (prefix, placement) in [
        ("getHeldItemPlacement@", true),
        ("getItemWorldPosition@", false),
    ] {
        let names = table_names("heldItems", prefix);
        assert!(!names.is_empty());
        for name in names {
            let replay = fixture(&name[prefix.len()..]);
            check_table("heldItems", &name, |index, _| {
                let frame = &replay.frames[index as usize];
                let good_name = Some(replay.header.good_name.as_str());
                let per_item = frame.items.iter().map(|item| {
                    if placement {
                        json(get_held_item_placement(item, frame, good_name))
                    } else {
                        json(get_item_world_position(item, frame, good_name))
                    }
                });
                Value::Array(per_item.collect())
            });
        }
    }
}
