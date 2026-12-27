//! "Possibly desynced" heuristic: flags a replay whose re-simulation (from a Project64k krec)
//! drifted away from the original game. After a desync the fighters stop interacting: no damage,
//! they drift apart, they die at low percent or while the opponent is respawning.
//!
//! The constants and logic are those of a frozen, validated script. Do not tune them; if the
//! heuristic changes, port the new frozen version.
//!
//! A "hit" is a damage increase to one player, merged with increases to the same player at most
//! `HIT_GAP` frames apart. A window of `WINDOW` frames is "alive" if it holds `EVIDENCE_HITS`
//! hits. A desync never re-syncs, so the suspect region starts at the last hit of the last alive
//! window.
//!
//! No signal is "good", `SIGNS_FOR_DESYNC` or more signs is "desync", and fewer is "possible".
//! `UnprovokedDeath` and `DoubleDeath` count as one sign, since they are often the same moment:
//! both players dying close together.

use std::collections::{BTreeSet, HashMap};

use rmgr::{
    get_recognized_rom_by_good_name, get_seated_ports, is_attack_state, GoodName, PortIndex,
    Replay, StateFrame,
};

use crate::js::{hypot, sign};
use crate::stage_geometry::stage_ledges;

const WINDOW: usize = 1200;
const STEP: usize = 120;
const HIT_GAP: usize = 30;
const EVIDENCE_HITS: usize = 3;
const LOW_DEATH_PCT: u32 = 17;
const LONG_QUIET_FRAMES: usize = 12 * 60;
const LONG_PATTERN_PCT: u32 = 40;
const DRIFT_RUN: usize = 3;
const DRIFT_ATTACK_LOOKBACK: usize = 90;
const SHARE_MIN_DEATHS: usize = 4;
const SHARE_LOW: f64 = 0.75;
const REDEATH_FRAMES: usize = 300;
const DOUBLE_DEATH_FRAMES: usize = 300;
/// Fewer signs than this, but at least one, is only a possible desync.
const SIGNS_FOR_DESYNC: usize = 2;

/// Matches shorter than this (30 s) were not validated; no verdict is given.
pub const DESYNC_MIN_FRAMES: usize = 1800;

/// A sign of a desync. `DriftingApart` is for display only and never counts toward a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum DesyncSignal {
    LowDamageDeath,
    AwayMoves,
    BadGrabs,
    ManyDeaths,
    LowDeathShare,
    UnprovokedDeath,
    EarlyRedeath,
    DoubleDeath,
    DriftingApart,
    LongQuietEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum DesyncVerdict {
    /// No signs.
    Good,
    /// One sign, which is usually just odd play, such as a missed edge guard.
    Possible,
    /// Two or more signs.
    Desync,
}

/// Something that happened to port `p` on frame `f`.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Event {
    pub f: usize,
    pub p: PortIndex,
}

/// The start of a move or grab.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Start {
    pub f: usize,
    #[cfg_attr(not(feature = "serde"), allow(dead_code))] // the heuristic does not read it
    pub p: PortIndex,
    /// To the opponent.
    pub dist: f64,
    /// Whether the fighter faces the opponent.
    pub facing: bool,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Death {
    pub f: usize,
    pub p: PortIndex,
    /// The victim's percent.
    pub pct: u32,
    /// The opponent's action state.
    pub opp: Option<u16>,
}

/// What the heuristic works on.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub(crate) struct DesyncEvents {
    /// Frame count.
    pub n: usize,
    pub grabs: Vec<Start>,
    pub moves: Vec<Start>,
    pub deaths: Vec<Death>,
    /// Damage increases.
    pub dmg: Vec<Event>,
    pub attacks: Vec<Event>,
    pub spawns: Vec<Event>,
    /// `(frame, x0, y0, x1, y1)` every 30 frames.
    pub pos: Vec<(usize, f64, f64, f64, f64)>,
    /// Ledge-to-ledge width of the stage, if known.
    pub ledge_w: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub(crate) struct DesyncAnalysis {
    pub verdict: DesyncVerdict,
    /// First frame of the suspect region.
    pub region_start: usize,
    /// First frame at which a signal fired inside the region.
    pub first_fire: Option<usize>,
    pub signals: Vec<DesyncSignal>,
}

/// The frames of the hits, in order.
fn cluster_hits(dmg: &[Event]) -> Vec<usize> {
    let mut sorted = dmg.to_vec();
    sorted.sort_by_key(|x| x.f);
    let mut hits = Vec::new();
    let mut last: HashMap<PortIndex, usize> = HashMap::new();
    for x in sorted {
        if last
            .insert(x.p, x.f)
            .is_none_or(|prev| x.f - prev > HIT_GAP)
        {
            hits.push(x.f);
        }
    }
    hits
}

/// Frames ending a run of `DRIFT_RUN` growing distances, each wider than the stage.
fn drift_frames(m: &DesyncEvents) -> Vec<usize> {
    let Some(width) = m.ledge_w.filter(|w| *w != 0.0) else {
        return Vec::new();
    };
    let samples: Vec<(usize, f64)> = m
        .pos
        .iter()
        .filter(|r| !m.deaths.iter().any(|d| d.f <= r.0 + 90 && r.0 <= d.f + 300))
        .map(|&(f, x0, y0, x1, y1)| (f, hypot(x0 - x1, y0 - y1)))
        .collect();
    let mut frames = Vec::new();
    let mut run = 0;
    let mut prev: Option<(usize, f64)> = None;
    for &(f, d) in &samples {
        if prev.is_some_and(|(pf, pd)| d > width && d > pd && f == pf + 30) {
            run += 1;
        } else {
            run = 0;
        }
        prev = Some((f, d));
        if run >= DRIFT_RUN
            && m.attacks
                .iter()
                .any(|a| f <= a.f + DRIFT_ATTACK_LOOKBACK && a.f <= f)
        {
            frames.push(f);
        }
    }
    frames
}

/// Adds the signals seen in frames `a..b` to `signals`, and says whether there were any.
fn span_signals(
    m: &DesyncEvents,
    (a, b): (usize, usize),
    drift: &[usize],
    hit_frames: &[usize],
    signals: &mut BTreeSet<DesyncSignal>,
) -> bool {
    let inside = |f: usize| a <= f && f < b;
    let mut fire = Vec::new();
    let mut deaths: Vec<&Death> = m.deaths.iter().filter(|x| inside(x.f)).collect();
    let low: Vec<&Death> = deaths
        .iter()
        .copied()
        .filter(|x| x.pct < LOW_DEATH_PCT)
        .collect();
    if !low.is_empty() {
        fire.push(DesyncSignal::LowDamageDeath);
    }
    let moves: Vec<&Start> = m
        .moves
        .iter()
        .filter(|x| inside(x.f) && x.dist >= 300.0)
        .collect();
    if moves.len() >= 3 && moves.iter().filter(|x| !x.facing).count() * 2 >= moves.len() {
        fire.push(DesyncSignal::AwayMoves);
    }
    let grabs: Vec<&Start> = m.grabs.iter().filter(|x| inside(x.f)).collect();
    if grabs.len() >= 5 && grabs.iter().all(|x| x.dist > 1200.0 || !x.facing) {
        fire.push(DesyncSignal::BadGrabs);
    }
    if deaths.len() >= 3 {
        fire.push(DesyncSignal::ManyDeaths);
    }
    if drift.iter().any(|&f| inside(f)) {
        fire.push(DesyncSignal::DriftingApart);
    }
    // Nobody could have caused this death: the opponent was dead, reviving or entering.
    if deaths.iter().any(|x| x.opp.is_some_and(|opp| opp <= 9)) {
        fire.push(DesyncSignal::UnprovokedDeath);
    }
    if low.iter().any(|x| {
        m.spawns
            .iter()
            .any(|q| q.f < x.f && x.f - q.f <= REDEATH_FRAMES && q.p == x.p)
    }) {
        fire.push(DesyncSignal::EarlyRedeath);
    }
    deaths.sort_by_key(|x| x.f);
    if deaths.windows(2).any(|pair| {
        let (x, y) = (pair[0], pair[1]);
        y.p != x.p
            && y.f - x.f <= DOUBLE_DEATH_FRAMES
            && !hit_frames.iter().any(|&h| x.f < h && h < y.f)
    }) {
        fire.push(DesyncSignal::DoubleDeath);
    }
    let fired = !fire.is_empty();
    signals.extend(fire);
    fired
}

/// The last hit of the last alive window, else 0.
fn region_start_from(hits: &[usize], n: usize) -> usize {
    let Some(latest) = n.checked_sub(WINDOW) else {
        return 0;
    };
    // `hits` is in order.
    (0..=latest / STEP)
        .rev()
        .find_map(|k| {
            let start = k * STEP;
            let from = hits.partition_point(|&f| f < start);
            let to = hits.partition_point(|&f| f < start + WINDOW);
            let inside = &hits[from..to];
            inside.last().filter(|_| inside.len() >= EVIDENCE_HITS)
        })
        .copied()
        .unwrap_or(0)
}

/// Runs the heuristic over one match's events.
pub(crate) fn analyse_desync(m: &DesyncEvents) -> DesyncAnalysis {
    let hits = cluster_hits(&m.dmg);
    let drift = drift_frames(m);
    let n = m.n;
    let region_start = region_start_from(&hits, n);

    let mut spans: Vec<(usize, usize)> = Vec::new();
    if let Some(latest) = n.checked_sub(WINDOW) {
        spans.extend(
            (region_start..=latest)
                .step_by(STEP)
                .map(|s| (s, s + WINDOW)),
        );
    }
    if spans.is_empty() && n > region_start {
        spans.push((region_start, n));
    }
    // The whole region first, so that short end regions and match-wide patterns count.
    if n > region_start {
        spans.insert(0, (region_start, n));
    }

    let mut signals = BTreeSet::new();
    let mut first_fire = None;
    for span in spans {
        if span_signals(m, span, &drift, &hits, &mut signals) {
            first_fire.get_or_insert(span.0);
        }
    }
    // Match-wide, not limited to the region: most deaths are low-damage.
    let lows: Vec<&Death> = m.deaths.iter().filter(|x| x.pct < LOW_DEATH_PCT).collect();
    if m.deaths.len() >= SHARE_MIN_DEATHS && lows.len() as f64 >= SHARE_LOW * m.deaths.len() as f64
    {
        signals.insert(DesyncSignal::LowDeathShare);
        if let Some(death) = lows.first() {
            first_fire.get_or_insert(death.f);
        }
    }
    if n >= region_start + LONG_QUIET_FRAMES
        && (m
            .deaths
            .iter()
            .any(|x| x.f >= region_start && x.pct < LONG_PATTERN_PCT)
            || drift.iter().any(|&f| f >= region_start))
    {
        signals.insert(DesyncSignal::LongQuietEnd);
    }
    signals.remove(&DesyncSignal::DriftingApart);

    // A double death counts as the same sign as an unprovoked one.
    let same_sign = signals.contains(&DesyncSignal::UnprovokedDeath)
        && signals.contains(&DesyncSignal::DoubleDeath);
    let signs = signals.len() - usize::from(same_sign);
    let verdict = if signs >= SIGNS_FOR_DESYNC {
        DesyncVerdict::Desync
    } else if signs > 0 {
        DesyncVerdict::Possible
    } else {
        DesyncVerdict::Good
    };
    DesyncAnalysis {
        verdict,
        region_start,
        first_fire: first_fire
            .or(Some(region_start))
            .filter(|_| !signals.is_empty()),
        signals: signals.into_iter().collect(),
    }
}

/// The ftilts, the dtilt and the fsmashes.
const fn is_watched_move_state(id: u16) -> bool {
    matches!(id, 0xc1..=0xc5 | 0xc9..=0xce)
}

const GRAB_STATE: u16 = 0xa6;

fn state_at(replay: &Replay, frame_index: usize, port: PortIndex) -> Option<&StateFrame> {
    replay.frames.get(frame_index)?.port(port)?.state.as_ref()
}

/// The heuristic's input, from a 1v1 replay.
pub(crate) fn extract_desync_events(replay: &Replay, [a, b]: [PortIndex; 2]) -> DesyncEvents {
    let n = replay.frames.len();
    let ledge_w = replay
        .match_settings
        .as_ref()
        .and_then(|settings| stage_ledges(Some(settings.stage_id)))
        .map(|[left, right]| right.x - left.x);
    let mut m = DesyncEvents {
        n,
        grabs: Vec::new(),
        moves: Vec::new(),
        deaths: Vec::new(),
        dmg: Vec::new(),
        attacks: Vec::new(),
        spawns: Vec::new(),
        pos: Vec::new(),
        ledge_w,
    };
    for f in 1..n {
        for (p, o) in [(a, b), (b, a)] {
            let (Some(s), Some(prev)) = (state_at(replay, f, p), state_at(replay, f - 1, p)) else {
                continue;
            };
            if s.damage_percent > prev.damage_percent {
                m.dmg.push(Event { f, p });
            }
            let id = s.action_state_id;
            if id == prev.action_state_id {
                continue;
            }
            if is_attack_state(id, Some(s.character_id)) {
                m.attacks.push(Event { f, p });
            }
            if prev.action_state_id <= 9 && id > 9 {
                m.spawns.push(Event { f, p });
            }
            let opponent = state_at(replay, f, o);
            if id <= 3 {
                m.deaths.push(Death {
                    f,
                    p,
                    pct: prev.damage_percent,
                    opp: opponent.map(|os| os.action_state_id),
                });
                continue;
            }
            let Some(os) = opponent else { continue };
            let dx = f64::from(os.position_x) - f64::from(s.position_x);
            let dy = f64::from(os.position_y) - f64::from(s.position_y);
            let start = Start {
                f,
                p,
                dist: hypot(dx, dy),
                facing: sign(dx) == f64::from(s.facing_direction) || dx == 0.0,
            };
            if id == GRAB_STATE {
                m.grabs.push(start);
            } else if is_watched_move_state(id) {
                m.moves.push(start);
            }
        }
    }
    for f in (0..n).step_by(30) {
        let (Some(s), Some(t)) = (state_at(replay, f, a), state_at(replay, f, b)) else {
            continue;
        };
        if s.stocks_remaining < 0 || t.stocks_remaining < 0 {
            continue;
        }
        m.pos.push((
            f,
            f64::from(s.position_x),
            f64::from(s.position_y),
            f64::from(t.position_x),
            f64::from(t.position_y),
        ));
    }
    m
}

/// The heuristic's answer for a replay.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(into = "AssessmentJson", from = "AssessmentJson")
)]
pub enum DesyncAssessment {
    /// The heuristic was not validated for this kind of match.
    NotApplicable,
    Applicable {
        verdict: DesyncVerdict,
        /// Frame index at which the suspect region starts; it runs to the end of the match.
        region_start: usize,
        /// First frame at which a signal fired.
        first_fire: Option<usize>,
        signals: Vec<DesyncSignal>,
        frame_count: usize,
    },
}

/// The JSON form, told apart by the `applicable` flag.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssessmentJson {
    applicable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verdict: Option<DesyncVerdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    region_start: Option<usize>,
    /// Present but null when applicable and nothing fired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_fire: Option<Option<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signals: Option<Vec<DesyncSignal>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frame_count: Option<usize>,
}

#[cfg(feature = "serde")]
impl From<DesyncAssessment> for AssessmentJson {
    fn from(assessment: DesyncAssessment) -> Self {
        match assessment {
            DesyncAssessment::NotApplicable => Self {
                applicable: false,
                verdict: None,
                region_start: None,
                first_fire: None,
                signals: None,
                frame_count: None,
            },
            DesyncAssessment::Applicable {
                verdict,
                region_start,
                first_fire,
                signals,
                frame_count,
            } => Self {
                applicable: true,
                verdict: Some(verdict),
                region_start: Some(region_start),
                first_fire: Some(first_fire),
                signals: Some(signals),
                frame_count: Some(frame_count),
            },
        }
    }
}

#[cfg(feature = "serde")]
impl From<AssessmentJson> for DesyncAssessment {
    fn from(json: AssessmentJson) -> Self {
        match (
            json.applicable,
            json.verdict,
            json.region_start,
            json.signals,
            json.frame_count,
        ) {
            (true, Some(verdict), Some(region_start), Some(signals), Some(frame_count)) => {
                Self::Applicable {
                    verdict,
                    region_start,
                    first_fire: json.first_fire.flatten(),
                    signals,
                    frame_count,
                }
            }
            _ => Self::NotApplicable,
        }
    }
}

/// True for vanilla Smash 64 (not Remix, 19XXTE or another family).
#[must_use]
pub fn is_vanilla_smash64(replay: &Replay) -> bool {
    replay.header.game_family == "smash64"
        && replay.remix_settings.is_none()
        && get_recognized_rom_by_good_name(&replay.header.good_name).is_some_and(|rom| {
            [GoodName::SUPER_SMASH_BROS_U, GoodName::SUPER_SMASH_BROS_J].contains(&rom.good_name)
        })
}

/// Whether the heuristic was validated for this replay: vanilla Smash 64, 1v1, at least
/// [`DESYNC_MIN_FRAMES`] frames.
#[must_use]
pub fn can_assess_desync(replay: &Replay) -> bool {
    is_vanilla_smash64(replay)
        && replay.frames.len() >= DESYNC_MIN_FRAMES
        && get_seated_ports(replay).len() == 2
}

/// Runs the heuristic over a replay, if it is one the heuristic was validated for.
#[must_use]
pub fn assess_desync(replay: &Replay) -> DesyncAssessment {
    let seated = get_seated_ports(replay);
    let &[a, b] = seated.as_slice() else {
        return DesyncAssessment::NotApplicable;
    };
    if !can_assess_desync(replay) {
        return DesyncAssessment::NotApplicable;
    }
    let analysis = analyse_desync(&extract_desync_events(replay, [a, b]));
    DesyncAssessment::Applicable {
        verdict: analysis.verdict,
        region_start: analysis.region_start,
        first_fire: analysis.first_fire,
        signals: analysis.signals,
        frame_count: replay.frames.len(),
    }
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;
    use crate::test_support::{check_calls, from_json, json};

    #[test]
    fn recorded_analyses() {
        // The others are public: see the conformance tests.
        let skipped = ["assessDesync", "canAssessDesync", "isVanillaSmash64"];
        check_calls("desyncHeuristic", &skipped, |call| {
            (call.name == "analyseDesync").then(|| json(analyse_desync(&from_json(&call.args[0]))))
        });
    }
}
