use rmgr::{InputFrame, Replay};
use rmgr_analysis::{
    analyze_match, AnalysisPart, AnalyzeOptions, Game, MatchAnalysis, PlayEvent, PlayEventKind,
};
use serde_json::{json, Value};

use crate::support::{check_calls, difference, fixture, fixture_names, from_json, read_gz, EXACT};

/// The path to the first object whose properties differ: [`difference`] takes an absent property
/// for a null one, and the analysis has to tell them apart.
fn different_keys(expected: &Value, actual: &Value, path: &str) -> Option<String> {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => {
            if !a.keys().eq(b.keys()) {
                let (a, b): (Vec<_>, Vec<_>) = (a.keys().collect(), b.keys().collect());
                return Some(format!("{path}: {a:?} expected, got {b:?}"));
            }
            a.iter()
                .find_map(|(k, v)| different_keys(v, &b[k], &format!("{path}.{k}")))
        }
        (Value::Array(a), Value::Array(b)) => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(i, (a, b))| different_keys(a, b, &format!("{path}[{i}]"))),
        _ => None,
    }
}

#[test]
fn whole_analyses() {
    for name in fixture_names() {
        let replay = fixture(&name);
        let expected: Value =
            serde_json::from_str(&read_gz(&format!("analyses/{name}.json.gz"))).unwrap();
        let actual = serde_json::to_value(analyze_match(
            &Game::new(&replay),
            &AnalyzeOptions::default(),
        ))
        .unwrap();
        assert_eq!(difference(&expected, &actual, EXACT, ""), None, "{name}");
        assert_eq!(different_keys(&expected, &actual, ""), None, "{name}");
    }
}

#[test]
fn recorded_calls() {
    check_calls("playByPlay", &[], |call| {
        let parts = call.arg(1).map(|options| &options["parts"]);
        let options = match parts {
            Some(parts) => AnalyzeOptions::only(from_json::<Vec<AnalysisPart>>(parts)),
            None => AnalyzeOptions::default(),
        };
        (call.name == "analyzeMatch").then(|| {
            let replay = call.replay(0);
            let analysis =
                serde_json::to_value(analyze_match(&Game::new(replay), &options)).unwrap();
            without_what_a_mock_leaves_out(replay, analysis)
        })
    });
}

/// The replays made up by the TypeScript tests leave out two things that a Rust replay always has:
/// the time of recording, which TypeScript then leaves out too, and the controller input, without
/// which TypeScript calls DI unsupported and reports no hit's DI. A replay with neither time nor
/// input is given TypeScript's answer for those, and nothing else is touched.
fn without_what_a_mock_leaves_out(replay: &Replay, mut analysis: Value) -> Value {
    if replay.header.recorded_at_epoch_millis == 0 {
        analysis["match"]["recordedAtEpochMillis"] = Value::Null;
    }
    let mut ports = replay.frames.iter().flat_map(|f| f.ports.iter().flatten());
    let has_input = ports.any(|p| p.input != InputFrame::default());
    if !has_input && analysis["supported"]["di"]["supported"] == true {
        analysis["supported"]["di"] = json!({ "supported": false, "reason": "input" });
        if let Some(events) = analysis["events"].as_array_mut() {
            events.retain(|event| event["kind"] != "hit-di");
        }
    }
    analysis
}

/// The events of an analysis that one part gives.
fn events_of(analysis: &MatchAnalysis, kind: PlayEventKind) -> Vec<PlayEvent> {
    let events = analysis.events.iter().filter(|e| e.kind() == kind);
    events.cloned().collect()
}

#[test]
fn a_part_does_not_depend_on_the_others() {
    use AnalysisPart as Part;
    use PlayEventKind as Kind;

    for name in fixture_names() {
        let replay = fixture(&name);
        let all = analyze_match(&Game::new(&replay), &AnalyzeOptions::default());
        for (part, kind) in [
            (Part::NeutralHits, Some(Kind::NeutralHit)),
            (Part::Combos, Some(Kind::Combo)),
            (Part::ComboGaps, Some(Kind::ComboGap)),
            (Part::EdgeGuards, Some(Kind::EdgeGuard)),
            (Part::LedgeTraps, Some(Kind::LedgeTrap)),
            (Part::StockLosses, Some(Kind::StockLoss)),
            (Part::AerialLandings, Some(Kind::AerialLanding)),
            (Part::HitDi, Some(Kind::HitDi)),
            (Part::Attacks, None),
            (Part::Timeline, None),
            (Part::Stats, None),
            (Part::Desync, None),
        ] {
            let one = analyze_match(&Game::new(&replay), &AnalyzeOptions::only([part]));
            assert_eq!(one.parts, [part]);
            assert_eq!(one.supported, all.supported);
            let mut expected = kind.map_or_else(Vec::new, |kind| events_of(&all, kind));
            // The documented exception.
            for event in &mut expected {
                if let PlayEvent::StockLoss(loss) = event {
                    loss.finisher = None;
                }
            }
            assert_eq!(one.events, expected, "{name}: {part:?}");
            assert_eq!(
                one.attacks,
                all.attacks.clone().filter(|_| part == Part::Attacks)
            );
            assert_eq!(
                one.timeline,
                all.timeline.clone().filter(|_| part == Part::Timeline)
            );
            assert_eq!(one.stats, all.stats.clone().filter(|_| part == Part::Stats));
            assert_eq!(
                one.desync,
                all.desync.clone().filter(|_| part == Part::Desync)
            );
        }
    }
}

#[test]
fn an_analysis_survives_serialization() {
    for name in fixture_names() {
        let replay = fixture(&name);
        let analysis = analyze_match(&Game::new(&replay), &AnalyzeOptions::default());
        let text = serde_json::to_string(&analysis).unwrap();
        let read: MatchAnalysis = serde_json::from_str(&text).unwrap();
        assert_eq!(read, analysis, "{name}");
    }
}

#[test]
fn a_game_can_be_shared_between_threads() {
    fn shareable<T: Send + Sync>() {}
    shareable::<Game<'_>>();
    shareable::<MatchAnalysis>();
}

#[test]
fn a_replay_with_nothing_in_it_can_be_analysed() {
    let mut no_frames = (*fixture(&fixture_names()[0])).clone();
    no_frames.frames.clear();
    for replay in [Replay::default(), no_frames] {
        let analysis = analyze_match(&Game::new(&replay), &AnalyzeOptions::default());
        assert!(analysis.events.is_empty());
    }
}
