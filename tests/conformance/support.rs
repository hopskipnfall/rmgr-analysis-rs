//! Replays the calls recorded from the TypeScript library (`fixtures/cases`).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use rmgr::{parse_replay, Frame, FramePortData, ItemUpdate, Replay, StateFrame};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Map, Value};

/// Node's own trigonometry differs in the last bits between processors.
pub const EXACT: f64 = 1e-11;

fn fixture_path(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(path)
}

pub fn read_gz(path: &str) -> String {
    let bytes = fs::read(fixture_path(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Names of the sample replays.
#[allow(dead_code)] // until every module is ported
pub fn fixture_names() -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(fixture_path("replays"))
        .unwrap()
        .map(|e| {
            e.unwrap()
                .path()
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    names.sort();
    names
}

/// A sample replay, parsed once.
pub fn fixture(name: &str) -> Arc<Replay> {
    static PARSED: OnceLock<Mutex<HashMap<String, Arc<Replay>>>> = OnceLock::new();
    let mut parsed = PARSED.get_or_init(Default::default).lock().unwrap();
    parsed
        .entry(name.to_owned())
        .or_insert_with(|| {
            let bytes = fs::read(fixture_path(&format!("replays/{name}.rmgr"))).unwrap();
            Arc::new(parse_replay(&bytes).unwrap())
        })
        .clone()
}

/// What a detector returned, as JSON.
pub fn json<T: Serialize>(value: T) -> Value {
    serde_json::to_value(value).unwrap()
}

/// Reads an argument or a result back into one of the library's types.
pub fn from_json<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{e}: {value}"))
}

pub struct Call {
    pub name: String,
    pub args: Vec<Value>,
    pub result: Value,
    replays: HashMap<usize, Arc<Replay>>,
    /// Whether an argument was made up by a test. Such positions need not fit an `f32`.
    mocked: bool,
}

impl Call {
    pub fn replay(&self, arg: usize) -> &Replay {
        self.replays
            .get(&arg)
            .unwrap_or_else(|| panic!("{}: argument {arg} is not a replay", self.name))
    }

    /// `None` if absent or null.
    pub fn arg(&self, arg: usize) -> Option<&Value> {
        self.args.get(arg).filter(|v| !v.is_null())
    }

    pub fn num(&self, arg: usize) -> f64 {
        let value = self.arg(arg);
        value
            .and_then(Value::as_f64)
            .unwrap_or_else(|| panic!("{}: argument {arg} is {value:?}", self.name))
    }

    pub fn int(&self, arg: usize) -> i64 {
        self.num(arg) as i64
    }

    pub fn opt_int(&self, arg: usize) -> Option<i64> {
        self.arg(arg).map(|_| self.int(arg))
    }

    pub fn text(&self, arg: usize) -> Option<&str> {
        self.arg(arg)?.as_str()
    }
}

struct Table {
    name: String,
    numbers: Vec<i64>,
    rows: Vec<Value>,
}

struct Cases {
    calls: Vec<Call>,
    tables: Vec<Table>,
}

fn load(module: &str) -> Cases {
    let mut mocks: HashMap<String, Arc<Replay>> = HashMap::new();
    let mut cases = Cases {
        calls: vec![],
        tables: vec![],
    };
    for line in read_gz(&format!("cases/{module}.jsonl.gz")).lines() {
        let mut line: Value = serde_json::from_str(line).unwrap();
        if let Some(key) = line["replay"].as_str() {
            mocks.insert(key.to_owned(), Arc::new(mock_replay(&line["value"])));
        } else if let Some(name) = line["table"].as_str() {
            let numbers = match &line["numbers"] {
                Value::Array(list) => list.iter().map(|n| n.as_i64().unwrap()).collect(),
                count => (0..count.as_i64().unwrap()).collect(),
            };
            cases.tables.push(Table {
                name: name.to_owned(),
                numbers,
                rows: line["rows"].as_array().unwrap().clone(),
            });
        } else {
            let args: Vec<Value> = from_json(&line["args"]);
            let mut replays = HashMap::new();
            let mut mocked = false;
            for (i, arg) in args.iter().enumerate() {
                if let Some(key) = arg["$replay"].as_str() {
                    replays.insert(i, mocks[key].clone());
                    mocked = true;
                } else if let Some(name) = arg["$fixture"].as_str() {
                    replays.insert(i, fixture(name));
                } else if arg.get("frames").is_some() || arg.get("matchStart").is_some() {
                    replays.insert(i, Arc::new(mock_replay(arg)));
                    mocked = true;
                }
            }
            cases.calls.push(Call {
                name: line["fn"].as_str().unwrap().to_owned(),
                args,
                result: line["result"].take(),
                replays,
                mocked,
            });
        }
    }
    cases
}

/// Runs every recorded call to a module and compares the results.
///
/// `run` gives the port's result, or `None` for a call the port has no counterpart to. Those must
/// be named in `skipped`, so that nothing is left out by accident.
pub fn check_calls(module: &str, skipped: &[&str], run: impl Fn(&Call) -> Option<Value>) {
    let calls = load(module).calls;
    let mut failures: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (index, call) in calls.iter().enumerate() {
        if skipped.contains(&call.name.as_str()) {
            continue;
        }
        *counts.entry(call.name.clone()).or_default() += 1;
        let actual = run(call)
            .unwrap_or_else(|| panic!("{module}.{} is neither run nor skipped", call.name));
        let tolerance = if call.mocked { 1e-5 } else { EXACT };
        if let Some(diff) = difference(&call.result, &actual, tolerance, "") {
            let args: Vec<String> = call.args.iter().map(|a| shorten(a, 300)).collect();
            failures
                .entry(call.name.clone())
                .or_default()
                .push(format!("#{index} ({}): {diff}", args.join(", ")));
        }
    }
    report(module, &failures, &counts);
}

/// Checks one recorded table. `lookup` gets a number and the row (-1 often stands for "absent").
pub fn check_table(module: &str, table: &str, lookup: impl Fn(i64, i64) -> Value) {
    let tables = load(module).tables;
    let table = tables
        .iter()
        .find(|t| t.name == table)
        .unwrap_or_else(|| panic!("no table {table}"));
    let mut failures = BTreeMap::new();
    let mut count = 0;
    let absent = Value::Null;
    for row in &table.rows {
        let row = row.as_array().unwrap();
        let key = row[0].as_i64().unwrap();
        for &n in &table.numbers {
            count += 1;
            let expected = row[1..]
                .iter()
                .find(|r| r[0].as_i64().unwrap() <= n && n <= r[1].as_i64().unwrap())
                .map_or(&absent, |r| &r[2]);
            let actual = match lookup(n, key) {
                Value::Bool(false) => Value::Null,
                other => other,
            };
            if let Some(diff) = difference(expected, &actual, EXACT, "") {
                failures
                    .entry(table.name.clone())
                    .or_insert_with(Vec::new)
                    .push(format!("({n}, row {key}): {diff}"));
            }
        }
    }
    report(
        module,
        &failures,
        &BTreeMap::from([(table.name.clone(), count)]),
    );
}

/// The tables whose names start with `prefix`: some are per replay (`name@replay`).
pub fn table_names(module: &str, prefix: &str) -> Vec<String> {
    let names = load(module).tables.into_iter().map(|t| t.name);
    names.filter(|n| n.starts_with(prefix)).collect()
}

fn report(
    module: &str,
    failures: &BTreeMap<String, Vec<String>>,
    counts: &BTreeMap<String, usize>,
) {
    println!("{module}: {counts:?}");
    if failures.is_empty() {
        return;
    }
    let mut text = String::new();
    for (name, list) in failures {
        text += &format!(
            "\n{module}.{name}: {} of {} differ",
            list.len(),
            counts[name]
        );
        for failure in list.iter().take(4) {
            text += &format!("\n  {failure}");
        }
    }
    panic!("{text}");
}

fn shorten(value: &Value, length: usize) -> String {
    let text = value.to_string();
    if text.len() <= length {
        return text;
    }
    text.chars().take(length).collect::<String>() + "..."
}

/// The first difference, or `None`. An absent property equals a null one.
pub fn difference(expected: &Value, actual: &Value, tolerance: f64, path: &str) -> Option<String> {
    let differs = || {
        Some(format!(
            "at {}: expected {}, got {}",
            if path.is_empty() { "the top" } else { path },
            shorten(expected, 300),
            shorten(actual, 300)
        ))
    };
    if let Some(special) = expected.get("$num").and_then(Value::as_str) {
        // JSON has no infinity, so serde writes null.
        return if actual.is_null() || actual.as_str() == Some(special) {
            None
        } else {
            differs()
        };
    }
    if let Some(set) = expected.get("$set") {
        return difference(set, actual, tolerance, path);
    }
    match (expected, actual) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            let allowed = tolerance * a.abs().max(1.0);
            if a == b || (a - b).abs() <= allowed {
                None
            } else {
                differs()
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if let Some(diff) = a
                .iter()
                .zip(b)
                .enumerate()
                .find_map(|(i, (a, b))| difference(a, b, tolerance, &format!("{path}[{i}]")))
            {
                return Some(diff);
            }
            if a.len() == b.len() {
                return None;
            }
            Some(format!(
                "at {path}: {} items expected, got {}: next is {}",
                a.len(),
                b.len(),
                shorten(a.get(b.len()).or(b.get(a.len())).unwrap(), 300)
            ))
        }
        (Value::Object(a), Value::Object(b)) => {
            let keys = a.keys().chain(b.keys().filter(|k| !a.contains_key(*k)));
            keys.into_iter().find_map(|key| {
                let get = |m: &Map<String, Value>| m.get(key).cloned().unwrap_or(Value::Null);
                difference(&get(a), &get(b), tolerance, &format!("{path}.{key}"))
            })
        }
        _ if expected == actual => None,
        _ => differs(),
    }
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// Fills in what a test left out of a mocked object, and renames its fields.
fn complete<T: Serialize + DeserializeOwned + Default>(mock: &Value) -> T {
    let mut full = json(T::default());
    if let (Some(full), Some(mock)) = (full.as_object_mut(), mock.as_object()) {
        for (key, value) in mock {
            let key = snake_case(key);
            if let Some(slot) = full.get_mut(&key) {
                *slot = match value.get("$bigint").and_then(Value::as_str) {
                    Some(digits) => json!(digits.parse::<u64>().unwrap()),
                    None => value.clone(),
                };
            }
        }
    }
    from_json(&full)
}

/// `ports` is a list or an object, in the mocks.
pub fn mock_frame(mock: &Value) -> Frame {
    let mut frame = Frame {
        frame: mock["frame"].as_i64().unwrap_or(0) as i32,
        hazard_flags: mock["hazardFlags"].as_u64().unwrap_or(0) as u8,
        rng_seed: mock["rngSeed"].as_i64().map(|s| s as i32),
        ..Frame::default()
    };
    for (port, slot) in frame.ports.iter_mut().enumerate() {
        let data = match &mock["ports"] {
            Value::Array(list) => list.get(port),
            ports => ports.get(port.to_string()),
        };
        *slot = data.filter(|d| !d.is_null()).map(|data| FramePortData {
            input: complete(&data["input"]),
            state: data.get("state").filter(|s| !s.is_null()).map(|state| {
                let mut state = state.clone();
                // Whole numbers in every recording, but not in every mock.
                for key in ["damagePercent", "hitstunCounter", "actionFrameCounter"] {
                    if let Some(n) = state[key].as_f64() {
                        state[key] = json!(n as u32);
                    }
                }
                // Where a mock does not say, the TypeScript library goes by height, which a
                // replay cannot leave open.
                if state.get("grounded").is_none() {
                    let y = state["positionY"].as_f64().unwrap_or(0.0);
                    state["grounded"] = json!(y.abs() <= 5.0);
                }
                complete::<StateFrame>(&state)
            }),
        });
    }
    if let Some(items) = mock["items"].as_array() {
        frame.items = items.iter().map(complete::<ItemUpdate>).collect();
    }
    frame
}

/// A replay made up by a TypeScript test, which has only the fields the test needed.
fn mock_replay(mock: &Value) -> Replay {
    let some = |key: &str| Some(&mock[key]).filter(|v| !v.is_null());
    let mut replay = Replay {
        header: complete(&mock["header"]),
        match_start: complete(&mock["matchStart"]),
        match_settings: some("matchSettings").map(|settings| {
            let mut settings = settings.clone();
            let gameplay = settings["gameplaySettings"].take();
            let stage = settings
                .get_mut("stageSettings")
                .map(Value::take)
                .unwrap_or_default();
            // Some mocks only list the ports in use.
            if let Some(ids) = settings
                .get_mut("characterId")
                .and_then(Value::as_array_mut)
            {
                ids.resize(rmgr::PORT_COUNT, json!(0));
            }
            let mut full: rmgr::MatchSettings = complete(&settings);
            if !gameplay.is_null() {
                full.gameplay_settings = Some(complete(&gameplay));
            }
            if !stage.is_null() {
                full.stage_settings = Some(complete(&stage));
            }
            full
        }),
        remix_settings: some("remixSettings").map(complete),
        has_remix_settings: mock["hasRemixSettings"].as_bool().unwrap_or(false),
        match_end: complete(&mock["matchEnd"]),
        match_result: some("matchResult").map(complete),
        ..Replay::default()
    };
    let frames = |key: &str| -> Vec<Frame> {
        mock[key]
            .as_array()
            .into_iter()
            .flatten()
            .map(mock_frame)
            .collect()
    };
    replay.frames = frames("frames");
    replay.countdown_frames = frames("countdownFrames");
    if some("header").is_none() {
        // The TypeScript library leaves the combo meter alone then.
        replay.header.good_name = "SmashRemix2.0.1".into();
    }
    replay
}

/// Compares the events of one kind in a sample replay's whole analysis.
pub fn check_events(name: &str, kind: &str, actual: Vec<Value>) {
    let analysis: Value =
        serde_json::from_str(&read_gz(&format!("analyses/{name}.json.gz"))).unwrap();
    let expected: Vec<Value> = analysis["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == kind)
        .cloned()
        .collect();
    let diff = difference(
        &Value::Array(expected),
        &Value::Array(actual),
        EXACT,
        "events",
    );
    assert_eq!(diff, None, "{name}: {kind}");
}
