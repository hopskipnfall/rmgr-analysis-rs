//! Single detectors, for running one by itself.

pub use crate::controller_input::{
    analysis_input, is_applied_input_derivable, is_cpu_port, raw_coverage, select_displayed_input,
    AnalysisInput, AnalysisInputStatus, DisplayedInput, InputNote, InputViewMode, RawCoverage,
    APPLIED_STICK_MAX, RAW_STICK_MAX,
};
pub use crate::match_format::{
    format_for, recorded_rules, replay_format, rom_region, MatchFormat, RomRegion, Rules,
};
