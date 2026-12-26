//! Calendar-aware seasonal theme detection and runtime state for Corevia Client.
//!
//! Supports 8 distinct seasonal and holiday subthemes (`Christmas`, `NewYear`,
//! `Winter`, `Valentine`, `Spring`, `Summer`, `Autumn`, `Halloween`) plus
//! `None` (default). Users can leave the mode on `Auto` (calendar-driven),
//! disable it (`Off`), or pin any specific season from Settings -> Appearance.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Active visual season applied to the fox mascot and ambient window overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Season {
    None = 0,
    Christmas = 1,
    NewYear = 2,
    Winter = 3,
    Valentine = 4,
    Spring = 5,
    Summer = 6,
    Autumn = 7,
    Halloween = 8,
    Easter = 9,
    WomensDay = 10,
    VictoryDay = 11,
    KnowledgeDay = 12,
}

impl Season {
    /// All 12 calendar-bound seasonal and holiday subthemes in chronological display order.
    pub const ALL: [Season; 12] = [
        Season::Christmas,
        Season::NewYear,
        Season::Winter,
        Season::Valentine,
        Season::WomensDay,
        Season::Spring,
        Season::Easter,
        Season::VictoryDay,
        Season::Summer,
        Season::KnowledgeDay,
        Season::Autumn,
        Season::Halloween,
    ];

    /// Stable lowercase identifier used in `settings.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            Season::None => "off",
            Season::Christmas => "christmas",
            Season::NewYear => "newyear",
            Season::Winter => "winter",
            Season::Valentine => "valentine",
            Season::WomensDay => "womens_day",
            Season::Spring => "spring",
            Season::Easter => "easter",
            Season::VictoryDay => "victory_day",
            Season::Summer => "summer",
            Season::KnowledgeDay => "knowledge_day",
            Season::Autumn => "autumn",
            Season::Halloween => "halloween",
        }
    }

    /// Localization key in `crates/i18n/src/lib.rs`.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Season::None => "season.off",
            Season::Christmas => "season.christmas",
            Season::NewYear => "season.newyear",
            Season::Winter => "season.winter",
            Season::Valentine => "season.valentine",
            Season::WomensDay => "season.womens_day",
            Season::Spring => "season.spring",
            Season::Easter => "season.easter",
            Season::VictoryDay => "season.victory_day",
            Season::Summer => "season.summer",
            Season::KnowledgeDay => "season.knowledge_day",
            Season::Autumn => "season.autumn",
            Season::Halloween => "season.halloween",
        }
    }

    /// Signature RGB accent hex for the seasonal toggle icon and highlights.
    pub fn accent_hex(self) -> u32 {
        match self {
            Season::None => 0xd97757,
            Season::Christmas => 0xfbbf24,
            Season::NewYear => 0xfde047,
            Season::Winter => 0x7ec8e3,
            Season::Valentine => 0xfb7185,
            Season::WomensDay => 0xf472b6,
            Season::Spring => 0x34d399,
            Season::Easter => 0xa78bfa,
            Season::VictoryDay => 0xf59e0b,
            Season::Summer => 0xf59e0b,
            Season::KnowledgeDay => 0xd97706,
            Season::Autumn => 0xea580c,
            Season::Halloween => 0xa855f7,
        }
    }

    /// Subtle frost/glow border tint hex applied to cards and panels when active.
    pub fn rim_hex(self) -> Option<u32> {
        match self {
            Season::None => None,
            Season::Christmas => Some(0xfde68a),
            Season::NewYear => Some(0xc4b5fd),
            Season::Winter => Some(0xbae6fd),
            Season::Valentine => Some(0xfda4af),
            Season::WomensDay => Some(0xfde047),
            Season::Spring => Some(0xfbcfe8),
            Season::Easter => Some(0xddd6fe),
            Season::VictoryDay => Some(0xfca5a5),
            Season::Summer => Some(0xfde047),
            Season::KnowledgeDay => Some(0x93c5fd),
            Season::Autumn => Some(0xfdba74),
            Season::Halloween => Some(0xc084fc),
        }
    }

    /// Dual ambient mist gradient colors `(top_left, top_right)` for the window backdrop.
    pub fn backdrop_tint_hexes(self) -> Option<(u32, u32)> {
        match self {
            Season::None => None,
            Season::Christmas => Some((0xdc2626, 0x16a34a)),
            Season::NewYear => Some((0xfbbf24, 0x6366f1)),
            Season::Winter => Some((0x38bdf8, 0x818cf8)),
            Season::Valentine => Some((0xf43f5e, 0xec4899)),
            Season::WomensDay => Some((0xf472b6, 0xfacc15)),
            Season::Spring => Some((0xf472b6, 0x34d399)),
            Season::Easter => Some((0xa78bfa, 0x34d399)),
            Season::VictoryDay => Some((0xdc2626, 0xf59e0b)),
            Season::Summer => Some((0xf59e0b, 0x14b8a6)),
            Season::KnowledgeDay => Some((0x2563eb, 0xd97706)),
            Season::Autumn => Some((0xd97706, 0xb91c1c)),
            Season::Halloween => Some((0x7c3aed, 0xf97316)),
        }
    }

    /// Parses a stored season code (case-insensitive).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(Season::None),
            "christmas" => Some(Season::Christmas),
            "newyear" | "new_year" => Some(Season::NewYear),
            "winter" => Some(Season::Winter),
            "valentine" => Some(Season::Valentine),
            "womens_day" | "march8" => Some(Season::WomensDay),
            "spring" => Some(Season::Spring),
            "easter" => Some(Season::Easter),
            "victory_day" | "may9" => Some(Season::VictoryDay),
            "summer" => Some(Season::Summer),
            "knowledge_day" | "sept1" => Some(Season::KnowledgeDay),
            "autumn" | "fall" => Some(Season::Autumn),
            "halloween" => Some(Season::Halloween),
            _ => None,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Season::Christmas,
            2 => Season::NewYear,
            3 => Season::Winter,
            4 => Season::Valentine,
            5 => Season::Spring,
            6 => Season::Summer,
            7 => Season::Autumn,
            8 => Season::Halloween,
            9 => Season::Easter,
            10 => Season::WomensDay,
            11 => Season::VictoryDay,
            12 => Season::KnowledgeDay,
            _ => Season::None,
        }
    }
}

/// User preference stored in `settings.json` under `seasonalTheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonMode {
    /// Automatically selects the active season from the current calendar date.
    Auto,
    /// Disables all seasonal mascot outfits and ambient particles.
    Off,
    /// Forces a specific season year-round.
    Fixed(Season),
}

impl SeasonMode {
    /// Parses a persisted `seasonalTheme` string (`"auto"`, `"off"`, or a season slug).
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => SeasonMode::Auto,
            "off" | "none" => SeasonMode::Off,
            other => Season::parse(other)
                .filter(|s| *s != Season::None)
                .map(SeasonMode::Fixed)
                .unwrap_or(SeasonMode::Auto),
        }
    }

    /// Returns the persisted string representation for `settings.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            SeasonMode::Auto => "auto",
            SeasonMode::Off => "off",
            SeasonMode::Fixed(s) => s.as_str(),
        }
    }

    /// Resolves this mode into the concrete active `Season`.
    pub fn resolve(self) -> Season {
        match self {
            SeasonMode::Auto => current_calendar_season(),
            SeasonMode::Off => Season::None,
            SeasonMode::Fixed(s) => s,
        }
    }
}

/// Computes Orthodox Easter `(month, day)` in the Gregorian calendar for `year` (Meeus Julian algorithm).
fn orthodox_easter_date(year: i32) -> (u32, u32) {
    let a = year % 4;
    let b = year % 7;
    let c = year % 19;
    let d = (19 * c + 15) % 30;
    let e = (2 * a + 4 * b - d + 34) % 7;
    let julian_month = (d + e + 114) / 31;
    let julian_day = ((d + e + 114) % 31) + 1;
    // Gregorian offset for 1900..=2099 is +13 days
    let mut month = julian_month as u32;
    let mut day = (julian_day + 13) as u32;
    let days_in_m = if month == 3 { 31 } else { 30 };
    if day > days_in_m {
        day -= days_in_m;
        month += 1;
    }
    (month, day)
}

/// Pure calendar-date mapping used by `current_calendar_season()` and unit tests.
pub fn detect_calendar_season_for_date_in_year(year: i32, month: u32, day: u32) -> Season {
    if (month == 12 && day >= 31) || (month == 1 && day <= 3) {
        return Season::NewYear;
    }
    if (month == 12 && day >= 15) || (month == 1 && (6..=7).contains(&day)) {
        return Season::Christmas;
    }
    if month == 2 && (10..=16).contains(&day) {
        return Season::Valentine;
    }
    if month == 3 && (6..=9).contains(&day) {
        return Season::WomensDay;
    }
    let (em, ed) = orthodox_easter_date(year);
    let to_doy = |m: u32, d: u32| -> i32 {
        match m {
            3 => 59 + d as i32,
            4 => 90 + d as i32,
            5 => 120 + d as i32,
            _ => -100,
        }
    };
    if (to_doy(month, day) - to_doy(em, ed)).abs() <= 2 {
        return Season::Easter;
    }
    if month == 5 && (7..=10).contains(&day) {
        return Season::VictoryDay;
    }
    if (month == 8 && day >= 30) || (month == 9 && day <= 3) {
        return Season::KnowledgeDay;
    }
    if matches!(month, 12 | 1 | 2) {
        return Season::Winter;
    }
    if matches!(month, 3..=5) {
        return Season::Spring;
    }
    if matches!(month, 6..=8) {
        return Season::Summer;
    }
    if (month == 10 && day >= 24) || (month == 11 && day <= 2) {
        return Season::Halloween;
    }
    Season::Autumn
}

/// Pure calendar-date mapping used by unit tests (defaults to year 2026).
pub fn detect_calendar_season_for_date(month: u32, day: u32) -> Season {
    detect_calendar_season_for_date_in_year(2026, month, day)
}

/// Computes `(year, month, day)` from Unix seconds using Howard Hinnant's civil-from-days algorithm.
fn civil_ymd_from_unix_secs(secs: i64) -> (i32, u32, u32) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32, d as u32)
}

/// Returns the seasonal theme for today's calendar date.
pub fn current_calendar_season() -> Season {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (year, month, day) = civil_ymd_from_unix_secs(secs);
    detect_calendar_season_for_date_in_year(year, month, day)
}

static ACTIVE_SEASON: AtomicU8 = AtomicU8::new(0);

/// Sets the active runtime `Season` rendered by `FoxMascot` and `SeasonOverlay`.
pub fn set_active_season(season: Season) {
    ACTIVE_SEASON.store(season as u8, Ordering::Relaxed);
}

/// Returns the active runtime `Season`.
pub fn active_season() -> Season {
    Season::from_u8(ACTIVE_SEASON.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_seasons_match_expected_windows() {
        assert_eq!(detect_calendar_season_for_date(12, 23), Season::Christmas);
        assert_eq!(detect_calendar_season_for_date(12, 31), Season::NewYear);
        assert_eq!(detect_calendar_season_for_date(1, 2), Season::NewYear);
        assert_eq!(detect_calendar_season_for_date(1, 15), Season::Winter);
        assert_eq!(detect_calendar_season_for_date(2, 14), Season::Valentine);
        assert_eq!(detect_calendar_season_for_date(3, 8), Season::WomensDay);
        assert_eq!(detect_calendar_season_for_date(4, 12), Season::Easter);
        assert_eq!(detect_calendar_season_for_date(4, 20), Season::Spring);
        assert_eq!(detect_calendar_season_for_date(5, 9), Season::VictoryDay);
        assert_eq!(detect_calendar_season_for_date(7, 20), Season::Summer);
        assert_eq!(detect_calendar_season_for_date(9, 1), Season::KnowledgeDay);
        assert_eq!(detect_calendar_season_for_date(9, 15), Season::Autumn);
        assert_eq!(detect_calendar_season_for_date(10, 31), Season::Halloween);
        assert_eq!(detect_calendar_season_for_date(11, 10), Season::Autumn);
    }

    #[test]
    fn season_mode_roundtrip() {
        assert_eq!(SeasonMode::parse("auto"), SeasonMode::Auto);
        assert_eq!(SeasonMode::parse("off"), SeasonMode::Off);
        for s in Season::ALL {
            let mode = SeasonMode::Fixed(s);
            assert_eq!(SeasonMode::parse(mode.as_str()), mode);
        }
    }
}
