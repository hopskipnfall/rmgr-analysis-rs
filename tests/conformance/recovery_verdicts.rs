use rmgr_analysis::detectors::{compute_recovery_verdict_frames, compute_recovery_verdict_spans};
use rmgr_analysis::Game;

use crate::support::{check_calls, json};

#[test]
fn recovery_verdicts() {
    check_calls("recoveryVerdicts", &[], |call| {
        let game = Game::new(call.replay(0));
        Some(match call.name.as_str() {
            "computeRecoveryVerdictSpans" => json(compute_recovery_verdict_spans(&game)),
            "computeRecoveryVerdictFrames" => json(compute_recovery_verdict_frames(&game)),
            _ => return None,
        })
    });
}
