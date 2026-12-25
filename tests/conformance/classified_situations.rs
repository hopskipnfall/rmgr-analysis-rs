use rmgr_analysis::detectors::{
    average_edge_guard_effectiveness, compute_classified_situation_events,
    compute_classified_situations, edge_guard_effectiveness_grade, edge_guard_effectiveness_score,
    ClassifiedSituation,
};
use rmgr_analysis::Game;

use crate::support::{check_calls, from_json, json};

#[test]
fn classified_situations() {
    check_calls("classifiedSituations", &[], |call| {
        Some(match call.name.as_str() {
            "computeClassifiedSituations" => {
                json(compute_classified_situations(&Game::new(call.replay(0))))
            }
            "computeClassifiedSituationEvents" => json(compute_classified_situation_events(
                &Game::new(call.replay(0)),
            )),
            "averageEdgeGuardEffectiveness" => {
                let situations: Vec<ClassifiedSituation> = from_json(&call.args[0]);
                json(average_edge_guard_effectiveness(
                    &situations,
                    call.int(1) as u8,
                ))
            }
            "edgeGuardEffectivenessScore" => {
                json(edge_guard_effectiveness_score(&from_json(&call.args[0])))
            }
            "edgeGuardEffectivenessGrade" => json(edge_guard_effectiveness_grade(call.num(0))),
            _ => return None,
        })
    });
}
