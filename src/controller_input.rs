//! Which controller input a port's pad shows, and which one the game applied.

use rmgr::{
    derive_processed_input, get_remix_css_debug_menu_value, input_kind, ControllerInput,
    InputFrame, InputKind, PortIndex, RemixCssDebugMenuItem, Replay, SlotType,
};

/// Which controller-input representation the pad display shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum InputViewMode {
    /// What the pad sent (the recorded value on `family_version` 6+).
    Raw,
    /// The input the game applied to the fighter, derived from raw.
    Applied,
}

/// Why the displayed value is not exactly what the mode name promises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum InputNote {
    /// Raw mode, but the file only holds the game's processed input for this frame.
    ProcessedSource,
    /// Applied mode, but the derivation is not valid for this port (Remix D-pad settings).
    AppliedUnavailable,
    /// Applied mode on a control-locked frame (countdown and frame 0), so the input is zero.
    ControlsLocked,
}

/// What a pad display shows for one port on one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct DisplayedInput {
    #[cfg_attr(
        feature = "serde",
        serde(
            default,
            with = "camel_case_input",
            skip_serializing_if = "Option::is_none"
        )
    )]
    pub input: Option<InputFrame>,
    pub note: Option<InputNote>,
    /// True for a CPU port showing a recorded pad (not the AI's output).
    pub cpu_pad_only: bool,
    /// Largest stick magnitude on an axis for this value: [`RAW_STICK_MAX`] or
    /// [`APPLIED_STICK_MAX`].
    pub stick_max: u8,
}

/// The parser's `InputFrame` with the field names of the TypeScript one.
#[cfg(feature = "serde")]
mod camel_case_input {
    use rmgr::{InputFrame, PortIndex};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(remote = "InputFrame", rename_all = "camelCase")]
    struct Fields {
        frame: i32,
        port: PortIndex,
        buttons: u16,
        stick_x: i8,
        stick_y: i8,
    }

    #[derive(Serialize, Deserialize)]
    struct Wrapper(#[serde(with = "Fields")] InputFrame);

    pub(super) fn serialize<S: Serializer>(
        input: &Option<InputFrame>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        input.map(Wrapper).serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<InputFrame>, D::Error> {
        Ok(Option::<Wrapper>::deserialize(deserializer)?.map(|w| w.0))
    }
}

pub const RAW_STICK_MAX: u8 = 128;
pub const APPLIED_STICK_MAX: u8 = 80;

/// How much of a replay's input is recorded raw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum RawCoverage {
    /// Every frame (`family_version` 6+, core-only files).
    Full,
    /// Only the pre-match frames (`family_version` 4-5).
    Partial,
    /// Nothing (`family_version` 3 and below).
    None,
}

#[must_use]
pub fn raw_coverage(replay: &Replay) -> RawCoverage {
    if input_kind(replay, 1) == InputKind::Raw {
        RawCoverage::Full
    } else if input_kind(replay, 0) == InputKind::Raw {
        RawCoverage::Partial
    } else {
        RawCoverage::None
    }
}

/// True when the game's input for this port can be derived from the raw one: Remix `DpadControl`
/// and `DpadFunctions` must both be 0 (always true on vanilla and 19XXTE, where the settings are
/// absent). Unknown settings count as 0.
#[must_use]
pub fn is_applied_input_derivable(replay: &Replay, port: PortIndex) -> bool {
    let is_off = |item| {
        replay
            .remix_settings
            .as_ref()
            .and_then(|remix| get_remix_css_debug_menu_value(remix, item, port))
            .unwrap_or(0)
            == 0
    };
    is_off(RemixCssDebugMenuItem::DPAD_CONTROL) && is_off(RemixCssDebugMenuItem::DPAD_FUNCTIONS)
}

/// True for a CPU port, whose pad is not what drives its fighter.
#[must_use]
pub fn is_cpu_port(replay: &Replay, port: PortIndex) -> bool {
    replay.match_start.slot_type.get(usize::from(port)) == Some(&SlotType::Cpu)
}

/// Picks the input representation to show for one port on one frame. `recorded` is the
/// `InputFrame` stored in the replay for that frame.
#[must_use]
pub fn select_displayed_input(
    replay: &Replay,
    recorded: Option<&InputFrame>,
    mode: InputViewMode,
) -> DisplayedInput {
    let Some(&recorded) = recorded else {
        return DisplayedInput {
            input: None,
            note: None,
            cpu_pad_only: false,
            stick_max: APPLIED_STICK_MAX,
        };
    };
    let kind = input_kind(replay, recorded.frame);
    // A processed CPU frame holds the AI's output, so only raw frames lack it.
    let cpu_pad_only = kind == InputKind::Raw && is_cpu_port(replay, recorded.port);
    let shown = |input, note, stick_max| DisplayedInput {
        input: Some(input),
        note,
        cpu_pad_only,
        stick_max,
    };
    if mode == InputViewMode::Raw {
        let note = (kind == InputKind::Processed).then_some(InputNote::ProcessedSource);
        let stick_max = if kind == InputKind::Raw {
            RAW_STICK_MAX
        } else {
            APPLIED_STICK_MAX
        };
        return shown(recorded, note, stick_max);
    }
    if kind == InputKind::Processed {
        return shown(recorded, None, APPLIED_STICK_MAX);
    }
    if recorded.frame <= 0 {
        // The countdown and frame 0 are control-locked: the fighter's input is zero.
        let locked = InputFrame {
            buttons: 0,
            stick_x: 0,
            stick_y: 0,
            ..recorded
        };
        return shown(locked, Some(InputNote::ControlsLocked), APPLIED_STICK_MAX);
    }
    if !is_applied_input_derivable(replay, recorded.port) {
        return shown(recorded, Some(InputNote::AppliedUnavailable), RAW_STICK_MAX);
    }
    let settings = replay.match_settings.as_ref();
    let derived = derive_processed_input(
        ControllerInput::from(recorded),
        settings.and_then(|s| s.backup_error_flags).unwrap_or(0),
    );
    let applied = InputFrame {
        buttons: derived.buttons,
        stick_x: derived.stick_x,
        stick_y: derived.stick_y,
        ..recorded
    };
    shown(applied, None, APPLIED_STICK_MAX)
}

/// Whether a port's game-applied input can be used for analysis, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum AnalysisInputStatus {
    Ok,
    Cpu,
    Unavailable,
}

/// The stick the game applied to a fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct AnalysisInput {
    pub stick_x: i8,
    pub stick_y: i8,
    pub status: AnalysisInputStatus,
}

/// The input the game applied to a fighter, for analysis that models what the game did (DI, attack
/// angling). `status` is [`Cpu`](AnalysisInputStatus::Cpu) when only a CPU's pad was recorded and
/// [`Unavailable`](AnalysisInputStatus::Unavailable) when Remix D-pad settings make the derivation
/// invalid; in both cases the stick is the recorded value and should not be trusted.
#[must_use]
pub fn analysis_input(replay: &Replay, recorded: Option<&InputFrame>) -> AnalysisInput {
    let shown = select_displayed_input(replay, recorded, InputViewMode::Applied);
    let status = if shown.cpu_pad_only {
        AnalysisInputStatus::Cpu
    } else if shown.note == Some(InputNote::AppliedUnavailable) {
        AnalysisInputStatus::Unavailable
    } else {
        AnalysisInputStatus::Ok
    };
    AnalysisInput {
        stick_x: shown.input.map_or(0, |i| i.stick_x),
        stick_y: shown.input.map_or(0, |i| i.stick_y),
        status,
    }
}
