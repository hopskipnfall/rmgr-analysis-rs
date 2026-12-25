use rmgr_analysis::improve_combo_meter;
use serde_json::{json, Value};

use crate::support::check_calls;

#[test]
fn combo_meter() {
    check_calls("comboMeter", &[], |call| {
        let improved = improve_combo_meter(call.replay(0));
        // Only what the function changes: the rest of the result is the replay itself.
        let mut expected = call.result.clone();
        for (i, frame) in improved.frames.iter().enumerate() {
            for (port, data) in frame.ports.iter().enumerate() {
                let ports = &mut expected["frames"][i]["ports"];
                let data_was = match ports {
                    Value::Array(list) => list.get_mut(port),
                    ports => ports.get_mut(port.to_string()),
                };
                let Some(state) = data_was.and_then(|d| d.get_mut("state")) else {
                    continue;
                };
                if let (Some(Some(now)), Value::Object(was)) =
                    (data.as_ref().map(|d| d.state.as_ref()), state)
                {
                    was["comboHitCount"] = json!(now.combo_hit_count);
                    was["comboDamage"] = json!(now.combo_damage);
                }
            }
        }
        Some(expected)
    });
}
