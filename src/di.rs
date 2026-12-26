//! Directional influence: the stick inputs that move a fighter during the hitlag of a hit.

use std::f64::consts::PI;

use rmgr::{
    get_seated_ports, is_capture_state, is_crouch_state, is_electric_hit_state, is_prone_state,
    ActionStateId, Frame, PortIndex, Replay, StateFrame,
};

use crate::controller_input::{analysis_input, AnalysisInput, AnalysisInputStatus};
use crate::js::{atan2, hypot, round};
use crate::match_format::{rom_region, RomRegion};

/// An axis inside this distance of centre is in its own dead band.
pub const DI_DEADZONE_STICK: f64 = 30.0;

/// The smallest stick magnitude that activates DI.
pub const DI_MIN_MAGNITUDE: f64 = 53.0;

/// The engine clamps each stick axis to this.
pub const DI_STICK_MAX: f64 = 80.0;

/// Whose rules apply to a match.
pub type GameRegionVersion = RomRegion;

/// World units moved per point of stick, by each DI input.
#[must_use]
pub const fn di_stick_displacement_factor(version: GameRegionVersion) -> f64 {
    match version {
        RomRegion::U => 2.1,
        RomRegion::J => 1.5,
    }
}

/// What the victim was doing when hit, as far as hitlag cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum HitlagTargetState {
    #[default]
    Standing,
    Airborne,
    Crouching,
    Laying,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default, rename_all = "camelCase"))]
pub struct HitlagOptions {
    pub version: GameRegionVersion,
    pub is_electric: bool,
    pub target_state: HitlagTargetState,
}

impl Default for HitlagOptions {
    fn default() -> Self {
        Self {
            version: RomRegion::U,
            is_electric: false,
            target_state: HitlagTargetState::Standing,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum DiCardinalDirection {
    Neutral,
    Up,
    Down,
    Left,
    Right,
    UpLeft,
    UpRight,
    DownLeft,
    DownRight,
}

/// A direction relative to the opponent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum DiRelativeDirection {
    Neutral,
    Away,
    In,
    Up,
    Down,
    UpAway,
    UpIn,
    DownAway,
    DownIn,
}

/// Why the input the game applied to the victim is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum DiInputUnavailable {
    /// A CPU whose AI output is not recorded.
    Cpu,
    /// A Remix D-pad setting that the derivation cannot model.
    Dpad,
}

/// The stick on one frame of hitlag.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct DiSingleStickInput {
    pub frame_index: usize,
    pub hitlag_frame: u32,
    pub stick_x: i8,
    pub stick_y: i8,
    pub magnitude: f64,
    pub is_activation: bool,
    pub displacement_x: f64,
    pub displacement_y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DiPosition {
    pub x: f64,
    pub y: f64,
}

/// How far the victim actually moved during hitlag.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct DiDisplacement {
    pub dx: f64,
    pub dy: f64,
    pub distance: f64,
    pub angle_rad: f64,
    pub angle_deg: f64,
}

/// The sum of the clamped stick on activation frames, in world units.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DiTheoreticalDisplacement {
    pub dx: f64,
    pub dy: f64,
    pub distance: f64,
}

/// The DI of one hit.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct HitDiResult {
    pub id: String,
    pub hit_frame_index: usize,
    pub hit_frame_number: i32,
    pub victim_port: PortIndex,
    pub attacker_port: Option<PortIndex>,
    pub damage_dealt: u32,
    pub start_damage: u32,
    pub end_damage: u32,
    pub di_window_frames: u32,
    pub end_hitlag_frame_index: usize,
    pub is_electric: bool,
    /// The number of DI activations during hitlag.
    pub input_count: u32,
    /// When set, `inputs` is empty and `input_count` is 0, which means "unknown", not "no DI".
    pub input_unavailable: Option<DiInputUnavailable>,
    pub inputs: Vec<DiSingleStickInput>,
    pub start_pos: DiPosition,
    /// The position on leaving hitlag, before knockback starts.
    pub end_pos: DiPosition,
    pub displacement: DiDisplacement,
    pub theoretical_displacement: DiTheoreticalDisplacement,
    pub cardinal: DiCardinalDirection,
    pub relative: DiRelativeDirection,
    /// 0-100, the actual DI against the theoretical maximum.
    pub efficiency: u32,
}

/// Hitlag frames by the game's formulas. The U version adds 5 and the J version 4.
#[must_use]
pub fn calculate_hitlag_frames(damage: f64, options: HitlagOptions) -> u32 {
    let dmg = damage.trunc().max(0.0);
    if dmg <= 0.0 {
        return 0;
    }
    let bonus = match options.version {
        RomRegion::J => 4.0,
        RomRegion::U => 5.0,
    };
    let electric = |base: f64| {
        if options.is_electric {
            (base * 1.5).floor()
        } else {
            base
        }
    };
    let frames = match options.target_state {
        HitlagTargetState::Laying => electric(((dmg / 2.0).ceil() / 3.0).floor() + bonus),
        HitlagTargetState::Crouching => {
            let base = (dmg / 3.0).floor();
            if options.is_electric {
                // Rounded down to an even number.
                ((base + bonus) / 2.0).floor() * 2.0
            } else {
                ((base * 2.0 + bonus * 2.0) / 3.0).floor()
            }
        }
        HitlagTargetState::Standing | HitlagTargetState::Airborne => {
            electric((dmg / 3.0).floor() + bonus)
        }
    };
    frames as u32
}

/// [`calculate_hitlag_frames`] for a standing hit in the U version.
#[must_use]
pub fn calculate_di_frames(damage: f64, is_electric: bool) -> u32 {
    calculate_hitlag_frames(
        damage,
        HitlagOptions {
            is_electric,
            ..HitlagOptions::default()
        },
    )
}

/// One axis leaving its dead band, or crossing from one side of it to the other.
fn check_axis_activation(prev: f64, curr: f64) -> bool {
    let left_band = prev.abs() <= DI_DEADZONE_STICK && curr.abs() > DI_DEADZONE_STICK;
    left_band
        || (prev < -DI_DEADZONE_STICK && curr > DI_DEADZONE_STICK)
        || (prev > DI_DEADZONE_STICK && curr < -DI_DEADZONE_STICK)
}

/// Whether a stick input activates DI after the previous one.
#[must_use]
pub fn check_di_activation(prev_x: f64, prev_y: f64, curr_x: f64, curr_y: f64) -> bool {
    if hypot(curr_x, curr_y) < DI_MIN_MAGNITUDE {
        return false;
    }
    // The axes have independent bands, so one can activate while the other is held out.
    check_axis_activation(prev_x, curr_x) || check_axis_activation(prev_y, curr_y)
}

/// The nearest of eight directions, with +Y up. Movement shorter than `min_dist` is neutral.
#[must_use]
pub fn classify_di_cardinal(dx: f64, dy: f64, min_dist: f64) -> DiCardinalDirection {
    use DiCardinalDirection as D;

    if hypot(dx, dy) < min_dist {
        return D::Neutral;
    }
    let deg = (atan2(dy, dx) * 180.0) / PI;
    let norm = (deg + 360.0) % 360.0;
    match norm {
        n if !(22.5..337.5).contains(&n) => D::Right,
        n if (22.5..67.5).contains(&n) => D::UpRight,
        n if (67.5..112.5).contains(&n) => D::Up,
        n if (112.5..157.5).contains(&n) => D::UpLeft,
        n if (157.5..202.5).contains(&n) => D::Left,
        n if (202.5..247.5).contains(&n) => D::DownLeft,
        n if (247.5..292.5).contains(&n) => D::Down,
        _ => D::DownRight,
    }
}

/// The DI direction relative to the attacker's position.
#[must_use]
pub fn classify_di_relative(
    dx: f64,
    dy: f64,
    victim_x: f64,
    attacker_x: Option<f64>,
    min_dist: f64,
) -> DiRelativeDirection {
    use DiRelativeDirection as D;

    if hypot(dx, dy) < min_dist {
        return D::Neutral;
    }
    let Some(attacker_x) = attacker_x else {
        return match classify_di_cardinal(dx, dy, min_dist) {
            DiCardinalDirection::Up => D::Up,
            DiCardinalDirection::Down => D::Down,
            _ => D::Neutral,
        };
    };

    let attacker_on_right = attacker_x > victim_x;
    let moved_right = dx > 4.0;
    let moved_left = dx < -4.0;
    let moved_up = dy > 12.0;
    let moved_down = dy < -12.0;
    let moved_away = (attacker_on_right && moved_left) || (!attacker_on_right && moved_right);
    let moved_in = (attacker_on_right && moved_right) || (!attacker_on_right && moved_left);

    match (moved_up, moved_down) {
        (true, _) if moved_away => D::UpAway,
        (true, _) if moved_in => D::UpIn,
        (_, true) if moved_away => D::DownAway,
        (_, true) if moved_in => D::DownIn,
        (true, _) => D::Up,
        (_, true) => D::Down,
        _ if moved_away => D::Away,
        _ if moved_in => D::In,
        _ => D::Neutral,
    }
}

/// Throws and grabs cannot be DI'd.
fn is_capture_or_throw_state(id: u16) -> bool {
    id == ActionStateId::THROW_F || id == ActionStateId::THROW_B || is_capture_state(id)
}

#[derive(Clone, Copy)]
enum RuleSetting {
    Hitlag,
    Di,
}

/// The ROM's region, or Remix's setting for the rule. Remix is built on the U game.
fn rule_version(replay: &Replay, setting: RuleSetting) -> GameRegionVersion {
    if let Some(native) = rom_region(replay) {
        return native;
    }
    let value = replay
        .match_settings
        .as_ref()
        .and_then(|s| s.gameplay_settings.as_ref())
        .map(|g| match setting {
            RuleSetting::Hitlag => g.hitlag,
            RuleSetting::Di => g.di,
        });
    if value == Some(1) {
        RomRegion::J
    } else {
        RomRegion::U
    }
}

fn state_of(frame: &Frame, port: PortIndex) -> Option<&StateFrame> {
    frame.port(port)?.state.as_ref()
}

fn input_of(replay: &Replay, frame: &Frame, port: PortIndex) -> AnalysisInput {
    analysis_input(replay, frame.port(port).map(|p| &p.input))
}

fn position(state: &StateFrame) -> DiPosition {
    DiPosition {
        x: f64::from(state.position_x),
        y: f64::from(state.position_y),
    }
}

/// The DI of the hit that damaged `victim_port` on `hit_frame_index`, or `None` if there is no
/// hit there that can be DI'd.
#[must_use]
pub fn calculate_hit_di(
    replay: &Replay,
    hit_frame_index: usize,
    victim_port: PortIndex,
    attacker_port: Option<PortIndex>,
) -> Option<HitDiResult> {
    let start_frame = replay.frames.get(hit_frame_index)?;
    let prev_frame = replay.frames.get(hit_frame_index.checked_sub(1)?)?;
    let start = state_of(start_frame, victim_port)?;
    let prev = state_of(prev_frame, victim_port)?;

    let damage_dealt = start.damage_percent.saturating_sub(prev.damage_percent);
    if damage_dealt == 0 {
        return None;
    }

    let attacker = attacker_port.and_then(|port| state_of(start_frame, port));
    if is_capture_or_throw_state(prev.action_state_id)
        || is_capture_or_throw_state(start.action_state_id)
        || attacker.is_some_and(|a| is_capture_or_throw_state(a.action_state_id))
    {
        return None;
    }

    let is_electric = is_electric_hit_state(start.action_state_id);
    let target_state = if is_prone_state(prev.action_state_id) {
        HitlagTargetState::Laying
    } else if is_crouch_state(prev.action_state_id) {
        HitlagTargetState::Crouching
    } else {
        HitlagTargetState::Standing
    };
    let expected_hitlag = calculate_hitlag_frames(
        f64::from(damage_dealt),
        HitlagOptions {
            version: rule_version(replay, RuleSetting::Hitlag),
            is_electric,
            target_state,
        },
    );
    if expected_hitlag == 0 {
        return None;
    }

    // The window ends where the knockback velocity starts.
    let mut end_index = hit_frame_index;
    for k in 1..=expected_hitlag as usize + 4 {
        let index = hit_frame_index + k;
        let Some(state) = replay
            .frames
            .get(index)
            .and_then(|f| state_of(f, victim_port))
        else {
            break;
        };
        if state.velocity_x != 0.0 || state.velocity_y != 0.0 {
            end_index = index - 1;
            break;
        }
        end_index = index;
    }
    let di_window = end_index - hit_frame_index + 1;

    let start_pos = position(start);

    // DI is what the game applied, whatever the display shows.
    let input_unavailable = match input_of(replay, start_frame, victim_port).status {
        AnalysisInputStatus::Cpu => Some(DiInputUnavailable::Cpu),
        AnalysisInputStatus::Unavailable => Some(DiInputUnavailable::Dpad),
        AnalysisInputStatus::Ok => None,
    };
    let prev_input = input_of(replay, prev_frame, victim_port);
    let mut last_x = f64::from(prev_input.stick_x);
    let mut last_y = f64::from(prev_input.stick_y);
    let mut last_pos = start_pos;

    let units_per_stick = di_stick_displacement_factor(rule_version(replay, RuleSetting::Di));
    let mut theoretical_dx = 0.0;
    let mut theoretical_dy = 0.0;
    let mut input_count = 0u32;
    let mut inputs = Vec::new();

    let window = if input_unavailable.is_some() {
        0
    } else {
        di_window
    };
    let frames = replay.frames.iter().enumerate().skip(hit_frame_index);
    for (hitlag_frame, (frame_index, frame)) in (0u32..).zip(frames.take(window)) {
        let input = input_of(replay, frame, victim_port);
        let x = f64::from(input.stick_x);
        let y = f64::from(input.stick_y);

        let is_activation = check_di_activation(last_x, last_y, x, y);
        if is_activation {
            input_count += 1;
            theoretical_dx += x.clamp(-DI_STICK_MAX, DI_STICK_MAX) * units_per_stick;
            theoretical_dy += y.clamp(-DI_STICK_MAX, DI_STICK_MAX) * units_per_stick;
        }

        let pos = state_of(frame, victim_port).map_or(last_pos, position);
        inputs.push(DiSingleStickInput {
            frame_index,
            hitlag_frame,
            stick_x: input.stick_x,
            stick_y: input.stick_y,
            magnitude: hypot(x, y),
            is_activation,
            displacement_x: pos.x - last_pos.x,
            displacement_y: pos.y - last_pos.y,
        });
        last_pos = pos;
        last_x = x;
        last_y = y;
    }

    let mut dx = 0.0;
    let mut dy = 0.0;
    if input_count > 0 {
        let end = replay
            .frames
            .get(end_index)
            .and_then(|f| state_of(f, victim_port));
        if let Some(end) = end {
            let end = position(end);
            dx = end.x - start_pos.x;
            dy = end.y - start_pos.y;
        }
    }

    let distance = hypot(dx, dy);
    let angle_rad = atan2(dy, dx);

    // Where the movement was constrained (a grounded fighter DIing into the floor), the stick
    // gives the direction.
    let (effective_dx, effective_dy) = if distance < 8.0 && input_count > 0 {
        (theoretical_dx, theoretical_dy)
    } else {
        (dx, dy)
    };
    let cardinal = classify_di_cardinal(effective_dx, effective_dy, 8.0);
    let relative = classify_di_relative(
        effective_dx,
        effective_dy,
        start_pos.x,
        attacker.map(|a| f64::from(a.position_x)),
        8.0,
    );

    // At most about one activation every two frames, each moving a full stick's distance.
    let max_activations = ((di_window / 2) + 1) as f64;
    let efficiency = round(
        (f64::from(input_count) / max_activations) * 70.0
            + f64::min(
                30.0,
                (distance / (max_activations * DI_STICK_MAX * units_per_stick)) * 30.0,
            ),
    )
    .min(100.0) as u32;

    Some(HitDiResult {
        id: format!("di-{victim_port}-{hit_frame_index}"),
        hit_frame_index,
        hit_frame_number: start_frame.frame,
        victim_port,
        attacker_port,
        damage_dealt,
        start_damage: prev.damage_percent,
        end_damage: start.damage_percent,
        di_window_frames: di_window as u32,
        end_hitlag_frame_index: end_index,
        is_electric,
        input_count,
        input_unavailable,
        inputs,
        start_pos,
        end_pos: DiPosition {
            x: start_pos.x + dx,
            y: start_pos.y + dy,
        },
        displacement: DiDisplacement {
            dx,
            dy,
            distance,
            angle_rad,
            angle_deg: (angle_rad * 180.0) / PI,
        },
        theoretical_displacement: DiTheoreticalDisplacement {
            dx: theoretical_dx,
            dy: theoretical_dy,
            distance: hypot(theoretical_dx, theoretical_dy),
        },
        cardinal,
        relative,
        efficiency,
    })
}

/// The DI of every hit in the replay that could be DI'd. Returns nothing unless the match is 1v1:
/// the frames do not say who attacked.
#[must_use]
pub fn extract_all_hits_with_di(replay: &Replay) -> Vec<HitDiResult> {
    let mut results = Vec::new();
    let seated = get_seated_ports(replay);
    if seated.len() != 2 {
        return results;
    }

    // Per victim, so that trades and hits on other ports are still caught during one's hitlag.
    let mut next_eligible = [1; rmgr::PORT_COUNT];

    for (f, pair) in (1..).zip(replay.frames.windows(2)) {
        for &victim in &seated {
            if f < next_eligible[usize::from(victim)] {
                continue;
            }
            let (Some(prev), Some(curr)) = (state_of(&pair[0], victim), state_of(&pair[1], victim))
            else {
                continue;
            };
            if curr.damage_percent <= prev.damage_percent {
                continue;
            }
            let attacker = seated.iter().copied().find(|&p| p != victim);
            if let Some(hit) = calculate_hit_di(replay, f, victim, attacker) {
                next_eligible[usize::from(victim)] = f + hit.di_window_frames.max(1) as usize;
                results.push(hit);
            }
        }
    }
    results
}
