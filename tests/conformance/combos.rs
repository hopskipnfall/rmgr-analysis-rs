use rmgr_analysis::detectors::{
    compute_combo_escape_gaps, compute_combos, compute_kill_combos, compute_roll_escape_gaps,
    count_attacks, join_combos_across_gaps, Combo, ComboEscapeGap, COMBO_GAP_MAX_FRAMES,
};
use rmgr_analysis::Game;
use serde_json::{json, Value};

use crate::support::{check_calls, check_events, fixture, fixture_names, from_json, json};

#[test]
fn combos() {
    // Not public: see the unit tests of the module.
    let skipped = ["isActionableInComboGap", "itemVanished"];
    check_calls("combos", &skipped, |call| {
        let gap = |arg| call.opt_int(arg).map_or(COMBO_GAP_MAX_FRAMES, |n| n as u32);
        Some(match call.name.as_str() {
            "computeKillCombos" => json(compute_kill_combos(&Game::new(call.replay(0)))),
            "computeCombos" => {
                let min_hits = call.opt_int(1).map_or(1, |n| n as u32);
                json(compute_combos(&Game::new(call.replay(0)), min_hits))
            }
            "joinCombosAcrossGaps" => {
                let combos: Vec<Combo> = from_json(&call.args[0]);
                json(join_combos_across_gaps(&combos, gap(1)))
            }
            "computeComboEscapeGaps" => json(compute_combo_escape_gaps(
                &Game::new(call.replay(0)),
                gap(1),
            )),
            "computeRollEscapeGaps" => {
                let existing: Option<Vec<ComboEscapeGap>> = call.arg(2).map(from_json);
                json(compute_roll_escape_gaps(
                    &Game::new(call.replay(0)),
                    gap(1),
                    existing.as_deref(),
                ))
            }
            "countAttacks" => json(count_attacks(
                &Game::new(call.replay(0)),
                call.int(1) as u8,
                call.int(2) as u8,
                call.int(3).max(0) as usize,
                call.int(4) as usize,
            )),
            _ => return None,
        })
    });
}

#[test]
fn combo_events() {
    for name in fixture_names() {
        let replay = fixture(&name);
        let game = Game::new(&replay);
        let events = compute_combos(&game, 1)
            .into_iter()
            .map(|c| {
                let attacks = count_attacks(
                    &game,
                    c.attacker_port,
                    c.victim_port,
                    c.start_frame_index,
                    c.combo_end_frame_index,
                );
                json!({
                    "kind": "combo",
                    "startFrameIndex": c.start_frame_index,
                    "endFrameIndex": c.end_frame_index,
                    "comboEndFrameIndex": c.combo_end_frame_index,
                    "attackerPort": c.attacker_port,
                    "victimPort": c.victim_port,
                    "hitCount": c.hit_count,
                    "attackCount": attacks,
                    "startDamage": c.start_damage,
                    "endDamage": c.end_damage,
                    "damageDealt": c.damage_dealt,
                    "killed": c.killed,
                })
            })
            .collect();
        check_events(&name, "combo", events);
    }
}

#[test]
fn combo_gap_events() {
    for name in fixture_names() {
        let replay = fixture(&name);
        let game = Game::new(&replay);
        let combo = compute_combo_escape_gaps(&game, COMBO_GAP_MAX_FRAMES);
        let roll = compute_roll_escape_gaps(&game, COMBO_GAP_MAX_FRAMES, Some(&combo));
        let play = |source: &'static str| {
            move |gap: &ComboEscapeGap| -> Value {
                json!({
                    "kind": "combo-gap",
                    "startFrameIndex": gap.gap_start_frame_index,
                    "endFrameIndex": gap.gap_end_frame_index,
                    "attackerPort": gap.attacker_port,
                    "victimPort": gap.victim_port,
                    "source": source,
                    "actionableFrameIndices": gap.actionable_frame_indices,
                    "actionableFrameCount": gap.actionable_frame_count,
                    "anchorWorldX": gap.anchor_world_x,
                    "anchorWorldY": gap.anchor_world_y,
                    "anchorFacingRight": gap.anchor_facing_right,
                })
            }
        };
        let mut events: Vec<Value> = combo
            .iter()
            .map(play("combo"))
            .chain(roll.iter().map(play("roll")))
            .collect();
        // The analysis orders all its events by their start.
        events.sort_by_key(|event| event["startFrameIndex"].as_u64());
        check_events(&name, "combo-gap", events);
    }
}
