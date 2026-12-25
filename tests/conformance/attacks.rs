use rmgr_analysis::drawing::{can_angle_attack, get_attack_info};
use serde_json::Value;

use crate::support::{check_table, json};

#[test]
fn attack_tables() {
    let info = |state: i64, row: i64| get_attack_info(state as u16, u8::try_from(row).ok());
    check_table("attacks", "getAttackInfo", |n, row| json(info(n, row)));
    check_table("attacks", "canAngleAttack", |n, row| {
        match (info(n, row), u8::try_from(row)) {
            (Some(attack), Ok(character)) => Value::Bool(can_angle_attack(character, &attack)),
            _ => Value::Null,
        }
    });
}
