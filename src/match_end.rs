use rmgr::{PortIndex, Replay};

/// Whether the match ended with this port losing its last stock. The recording stops at that
/// moment, before the stock count or the action state shows it, so only the match result tells.
pub(crate) fn lost_last_stock(replay: &Replay, port: PortIndex) -> bool {
    replay
        .match_result
        .as_ref()
        .and_then(|result| result.placements.get(usize::from(port)))
        == Some(&-1)
}

/// Whether this port lost its last stock and the frames never show it: they still have the port
/// on its last stock when the recording stops. Counting drops in `stocks_remaining` misses it.
pub(crate) fn last_stock_loss_unrecorded(replay: &Replay, port: PortIndex) -> bool {
    let last = replay
        .frames
        .last()
        .and_then(|frame| frame.port(port))
        .and_then(|data| data.state.as_ref());
    lost_last_stock(replay, port) && last.is_some_and(|state| state.stocks_remaining == 0)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    #[test]
    fn matches_the_recorded_calls() {
        let root = env!("CARGO_MANIFEST_DIR");
        let file = std::fs::File::open(format!("{root}/fixtures/cases/matchEnd.jsonl.gz")).unwrap();
        let mut text = String::new();
        flate2::read::GzDecoder::new(file)
            .read_to_string(&mut text)
            .unwrap();
        let mut count = 0;
        for line in text.lines() {
            let call: serde_json::Value = serde_json::from_str(line).unwrap();
            let name = call["args"][0]["$fixture"].as_str().unwrap();
            let bytes = std::fs::read(format!("{root}/fixtures/replays/{name}.rmgr")).unwrap();
            let replay = rmgr::parse_replay(&bytes).unwrap();
            let port = call["args"][1].as_u64().unwrap() as PortIndex;
            let actual = match call["fn"].as_str().unwrap() {
                "lostLastStock" => lost_last_stock(&replay, port),
                "lastStockLossUnrecorded" => last_stock_loss_unrecorded(&replay, port),
                other => panic!("{other}"),
            };
            assert_eq!(Some(actual), call["result"].as_bool(), "{line}");
            count += 1;
        }
        assert_eq!(count, 24);
    }
}
