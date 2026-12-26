# `rmgr-analysis`

Game analysis for Smash 64 replays. It takes a `Replay` from the
[`rmgr`](https://github.com/hopskipnfall/rmgr-rs) crate and works out what happened in the match:
openings, combos, edge guards, ledge traps, stocks, DI, Z-cancels, every attack thrown, and each
player's stats. It has no drawing, colours, display text or storage.

This is the Rust version of
[`@hopskipnfall/rmgr-analysis`](https://github.com/hopskipnfall/rmgr-analysis-ts), and gives the same
results. That README describes every kind of event and what each part of the analysis needs.

> This is an unofficial, fan-made project and is not affiliated with, endorsed by, or sponsored by
> Nintendo. "Super Smash Bros." and other referenced trademarks are the property of their respective
> owners.

> **Early version.** Names and results can still change between releases.

## Calling it

```rust,no_run
use rmgr_analysis::{analyze_match, AnalyzeOptions, Game, PlayEvent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let replay = rmgr::parse_replay(&std::fs::read("match.rmgr")?)?;
    let game = Game::new(&replay);
    let analysis = analyze_match(&game, &AnalyzeOptions::default());

    for event in &analysis.events {
        if let PlayEvent::Combo(combo) = event {
            println!("port {} hit {} times", combo.attacker_port, combo.hit_count);
        }
    }
    Ok(())
}
```

Make one `Game` per replay and pass it to everything. It recounts combos the way Smash Remix does,
whichever game was played, and remembers the results that several parts build on.

Replays from before `smash64` `familyVersion` 7 do not say who holds Link's bomb, and record a held
one at an offset from the hand, not at a place on the stage. `Game` works out the holder and sets
`holder_port`. An app drawing a replay calls `assign_item_holders` once and draws held items with
`drawing::get_held_item_placement`.

The library is meant to make every decision about the game, so that apps need not. If an app has to
know what an action state means or where the stage ends to get an answer, that answer belongs here.

A part that does not apply to a match, such as edge guards on a stage of another shape, is left out,
and `analysis.supported` says why. `ANALYSIS_VERSION` goes up whenever the same replay would give
different results; save it with them to know when they are out of date.

### Only some parts

```rust
use rmgr_analysis::{AnalysisPart, AnalyzeOptions};

let options = AnalyzeOptions::only([AnalysisPart::Combos, AnalysisPart::StockLosses]);
let only_the_match = AnalyzeOptions::only([]); // who, where, the rules: almost free
```

### Modules

| Module      | For                                                          |
| ----------- | ------------------------------------------------------------ |
| crate root  | Matches, many matches (`combine_stats`), positions, stages   |
| `detectors` | Running one detector by itself                               |
| `drawing`   | Shapes, sizes and boundaries for apps that draw replays      |
| `recovery`  | The reachability model on its own, for testing it            |

## JSON

With the `serde` feature every result can be written and read. The JSON is the same as the
TypeScript library's, so either can read what the other saved.

```bash
cargo run --release --features serde --example analyze -- match.rmgr
```

## Tests

```bash
cargo test --all-features
```

`fixtures/analyses` holds the TypeScript library's analysis of every replay in `fixtures/replays`, and
`fixtures/cases` holds calls recorded from its own tests, with their results. The Rust version has
to reproduce them all. A change to what the analysis finds belongs in both libraries, and the
fixtures are then recorded again.

## License

Apache-2.0. See [LICENSE](https://github.com/hopskipnfall/rmgr-analysis-rs/blob/master/LICENSE).
