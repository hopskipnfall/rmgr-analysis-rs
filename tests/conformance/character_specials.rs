use rmgr_analysis::drawing::*;
use serde_json::Value;

use crate::support::{check_table, fixture, json, table_names};

#[test]
fn character_tables() {
    let table = |name: &str, lookup: fn(u8) -> bool| {
        check_table("characterSpecials", name, |n, _| {
            Value::Bool(lookup(n as u8))
        });
    };
    table("isMarioLike", is_mario_like);
    table("isLuigiLike", is_luigi_like);
    table("isDonkeyKongLike", is_donkey_kong_like);
    table("isSamusLike", is_samus_like);
    table("isLinkLike", is_link_like);
    table("isNessLike", is_ness_like);
    table("isLucasCharacter", is_lucas_character);
    table("isBowserCharacter", is_bowser_character);
    table("isFoxLike", is_fox_like);
    table("isFalconCharacter", is_falcon_character);
    table("isYoshiCharacter", rmgr::is_yoshi_character);
    table("isKirbyCharacter", rmgr::is_kirby_character);
    table("isJigglypuffCharacter", rmgr::is_jigglypuff_character);
    table("isPikachuCharacter", rmgr::is_pikachu_character);
}

#[test]
fn special_type_tables() {
    check_table("characterSpecials", "getFoxSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_fox_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getFalconSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_falcon_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getPikachuSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_pikachu_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getYoshiSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_yoshi_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getDKSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_dk_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getNessSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_ness_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getMarioSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_mario_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getSamusSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_samus_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getLinkSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_link_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getKirbySpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_kirby_special_type(c, n as u16)),
        )
    });
    check_table("characterSpecials", "getJigglypuffSpecialType", |n, row| {
        json(
            u8::try_from(row)
                .ok()
                .and_then(|c| get_jigglypuff_special_type(c, n as u16)),
        )
    });
}

#[test]
fn fox_flight_angles() {
    let tables = table_names("characterSpecials", "getFoxFlightAngle");
    assert!(!tables.is_empty());
    for name in tables {
        let (port, replay_name) = name
            .split_once(':')
            .and_then(|(_, rest)| rest.split_once('@'))
            .unwrap();
        let port: u8 = port.parse().unwrap();
        let replay = fixture(replay_name);
        check_table("characterSpecials", &name, |n, _| {
            let index = n as usize;
            let post = replay.frames[index]
                .port(port)
                .and_then(|p| p.state.as_ref());
            json(post.and_then(|post| get_fox_flight_angle(&replay, index, port, post)))
        });
    }
}
