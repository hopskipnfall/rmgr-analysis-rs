//! Prints the analysis of each replay as a line of JSON:
//! `cargo run --release --features serde --example analyze -- game.rmgr ...`

use std::error::Error;
use std::{env, fs};

use rmgr_analysis::{analyze_match, AnalyzeOptions, Game};

fn main() -> Result<(), Box<dyn Error>> {
    for path in env::args().skip(1) {
        let replay = rmgr::parse_replay(&fs::read(path)?)?;
        let analysis = analyze_match(&Game::new(&replay), &AnalyzeOptions::default());
        println!("{}", serde_json::to_string(&analysis)?);
    }
    Ok(())
}
