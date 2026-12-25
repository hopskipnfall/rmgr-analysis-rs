use rmgr::{InputFrame, PortIndex};
use rmgr_analysis::detectors::{
    analysis_input, is_applied_input_derivable, is_cpu_port, raw_coverage, select_displayed_input,
};
use serde_json::Value;

use crate::support::{check_calls, from_json, json, Call};

fn input(call: &Call, arg: usize) -> Option<InputFrame> {
    let value = call.arg(arg)?;
    let int = |key: &str| value[key].as_i64().unwrap_or(0);
    Some(InputFrame {
        frame: int("frame") as i32,
        port: int("port") as PortIndex,
        buttons: int("buttons") as u16,
        stick_x: int("stickX") as i8,
        stick_y: int("stickY") as i8,
    })
}

#[test]
fn controller_input_calls() {
    check_calls("controllerInput", &[], |call| {
        let replay = call.replay(0);
        let port = |arg| call.int(arg) as PortIndex;
        Some(match call.name.as_str() {
            "analysisInput" => json(analysis_input(replay, input(call, 1).as_ref())),
            "isAppliedInputDerivable" => Value::Bool(is_applied_input_derivable(replay, port(1))),
            "isCpuPort" => Value::Bool(is_cpu_port(replay, port(1))),
            "rawCoverage" => json(raw_coverage(replay)),
            "selectDisplayedInput" => json(select_displayed_input(
                replay,
                input(call, 1).as_ref(),
                from_json(&call.args[2]),
            )),
            _ => return None,
        })
    });
}
