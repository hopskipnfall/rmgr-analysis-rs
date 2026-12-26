use rmgr_analysis::assign_item_holders;
use serde_json::{json as value, Value};

use crate::support::{check_calls, check_table, fixture, json, table_names};

#[test]
fn item_holders_calls() {
    check_calls("itemHolders", &[], |call| {
        let assigned = assign_item_holders(call.replay(0));
        // Only what the function changes: the rest of the result is the replay itself.
        let mut expected = call.result.clone();
        for (i, frame) in assigned.frames.iter().enumerate() {
            for (j, item) in frame.items.iter().enumerate() {
                let was = expected["frames"][i]["items"].get_mut(j);
                if let Some(was) = was.and_then(Value::as_object_mut) {
                    was.insert("holderPort".into(), value!(item.holder_port));
                }
            }
        }
        Some(expected)
    });
}

#[test]
fn item_holders_tables() {
    let prefix = "assignItemHolders@";
    let names = table_names("itemHolders", prefix);
    assert!(!names.is_empty());
    for name in names {
        let replay = fixture(&name[prefix.len()..]);
        let assigned = assign_item_holders(&replay);
        check_table("itemHolders", &name, |index, _| {
            let items = &assigned.frames[index as usize].items;
            json(items.iter().map(|i| i.holder_port).collect::<Vec<_>>())
        });
    }
}
