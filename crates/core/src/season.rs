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
    Aurora = 10,
    Sakura = 11,
    Starlight = 12,
}

impl Season {
    /// All 12 active seasonal and atmospheric subthemes in display order.
    pub const ALL: [Season; 12] = [
        Season::Christmas,
        Season::NewYear,
        Season::Winter,
        Season::Valentine,
        Season::Spring,
        Season::Easter,
        Season::Summer,
        Season::Autumn,
        Season::Halloween,
        Season::Aurora,
        Season::Sakura,
        Season::Starlight,
    ];

    /// Stable lowercase identifier used in `settings.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            Season::None => "off",
            Season::Christmas => "christmas",
            Season::NewYear => "newyear",
            Season::Winter => "winter",
            Season::Valentine => "valentine",
            Season::Spring => "spring",
            Season::Summer => "summer",
            Season::Autumn => "autumn",
            Season::Halloween => "halloween",
            Season::Easter => "easter",
            Season::Aurora => "aurora",
            Season::Sakura => "sakura",
            Season::Starlight => "starlight",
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
            Season::Spring => "season.spring",
            Season::Summer => "season.summer",
            Season::Autumn => "season.autumn",
            Season::Halloween => "season.halloween",
            Season::Easter => "season.easter",
            Season::Aurora => "season.aurora",
            Season::Sakura => "season.sakura",
            Season::Starlight => "season.starlight",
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
            Season::Spring => 0xf472b6,
            Season::Summer => 0xf59e0b,
            Season::Autumn => 0xea580c,
            Season::Halloween => 0xa855f7,
            Season::Easter => 0xa78bfa,
            Season::Aurora => 0x2dd4bf,
            Season::Sakura => 0xf472b6,
            Season::Starlight => 0x60a5fa,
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
            Season::Spring => Some(0xfbcfe8),
            Season::Summer => Some(0xfde047),
            Season::Autumn => Some(0xfdba74),
            Season::Halloween => Some(0xc084fc),
            Season::Easter => Some(0xddd6fe),
            Season::Aurora => Some(0x99f6e4),
            Season::Sakura => Some(0xf9a8d4),
            Season::Starlight => Some(0xbfdbfe),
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
            Season::Spring => Some((0xf472b6, 0x34d399)),
            Season::Summer => Some((0xf59e0b, 0x14b8a6)),
            Season::Autumn => Some((0xd97706, 0xb91c1c)),
            Season::Halloween => Some((0x7c3aed, 0xf97316)),
            Season::Easter => Some((0xa78bfa, 0x34d399)),
            Season::Aurora => Some((0x14b8a6, 0x6366f1)),
            Season::Sakura => Some((0xec4899, 0x6366f1)),
            Season::Starlight => Some((0x3b82f6, 0x8b5cf6)),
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
            "spring" => Some(Season::Spring),
            "summer" => Some(Season::Summer),
            "autumn" | "fall" => Some(Season::Autumn),
            "halloween" => Some(Season::Halloween),
            "easter" => Some(Season::Easter),
            "aurora" => Some(Season::Aurora),
            "sakura" => Some(Season::Sakura),
            "starlight" => Some(Season::Starlight),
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
            10 => Season::Aurora,
            11 => Season::Sakura,
            12 => Season::Starlight,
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

/// Pure calendar-date mapping used by `current_calendar_season()` and unit tests.
pub fn detect_calendar_season_for_date(month: u32, day: u32) -> Season {
    if (month == 12 && day >= 31) || (month == 1 && day <= 3) {
        return Season::NewYear;
    }
    if month == 12 && day >= 15 {
        return Season::Christmas;
    }
    if month == 2 && (10..=16).contains(&day) {
        return Season::Valentine;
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

/// Computes `(month, day)` from Unix seconds using Howard Hinnant's civil-from-days algorithm.
fn civil_month_day_from_unix_secs(secs: i64) -> (u32, u32) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (m as u32, d as u32)
}

/// Returns the seasonal theme for today's calendar date.
pub fn current_calendar_season() -> Season {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (month, day) = civil_month_day_from_unix_secs(secs);
    detect_calendar_season_for_date(month, day)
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
        assert_eq!(detect_calendar_season_for_date(4, 10), Season::Spring);
        assert_eq!(detect_calendar_season_for_date(7, 20), Season::Summer);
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
