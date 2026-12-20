//! Lightweight seasonal and weather cycle for RustCraft.
//! A full in-game year lasts 16 game days; each season lasts four days.

use glam::{Vec3, vec3};

const SEASON_SECONDS: f32 = 480.0 * 4.0;
const WEATHER_MIN_SECONDS: f32 = 75.0;
const WEATHER_MAX_SECONDS: f32 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn label(self) -> &'static str {
        match self {
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
            Self::Winter => "Winter",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    Clear,
    Rain,
    Snow,
}

impl Weather {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
        }
    }
}

pub struct SeasonCycle {
    clock: f32,
    weather_clock: f32,
    weather_duration: f32,
    weather: Weather,
    weather_roll: u32,
}

impl Default for SeasonCycle {
    fn default() -> Self {
        Self {
            clock: 0.0,
            weather_clock: 0.0,
            weather_duration: 95.0,
            weather: Weather::Clear,
            weather_roll: 0xA341_316C,
        }
    }
}

impl SeasonCycle {
    pub fn tick(&mut self, dt: f32) {
        self.clock += dt.max(0.0);
        self.weather_clock += dt.max(0.0);
        if self.weather_clock >= self.weather_duration {
            self.weather_clock = 0.0;
            self.roll_weather();
        }
    }

    pub fn season(&self) -> Season {
        match ((self.clock / SEASON_SECONDS).floor() as u32) % 4 {
            0 => Season::Spring,
            1 => Season::Summer,
            2 => Season::Autumn,
            _ => Season::Winter,
        }
    }

    pub fn weather(&self) -> Weather {
        self.weather
    }

    pub fn season_day(&self) -> u32 {
        ((self.clock % SEASON_SECONDS) / 480.0).floor() as u32 + 1
    }

    pub fn sky_tint(&self) -> Vec3 {
        match self.season() {
            Season::Spring => vec3(1.00, 1.02, 0.98),
            Season::Summer => vec3(1.04, 1.03, 0.96),
            Season::Autumn => vec3(1.08, 0.91, 0.78),
            Season::Winter => vec3(0.84, 0.91, 1.08),
        }
    }

    pub fn weather_tint(&self) -> Vec3 {
        match self.weather {
            Weather::Clear => Vec3::ONE,
            Weather::Rain => vec3(0.76, 0.82, 0.91),
            Weather::Snow => vec3(0.88, 0.93, 1.00),
        }
    }

    pub fn crop_growth_multiplier(&self) -> f32 {
        let seasonal = match self.season() {
            Season::Spring => 1.15,
            Season::Summer => 1.0,
            Season::Autumn => 0.85,
            Season::Winter => 0.55,
        };
        let weather = match self.weather {
            Weather::Clear => 1.0,
            Weather::Rain => 1.15,
            Weather::Snow => 0.65,
        };
        seasonal * weather
    }

    fn roll_weather(&mut self) {
        self.weather_roll ^= self.weather_roll << 13;
        self.weather_roll ^= self.weather_roll >> 17;
        self.weather_roll ^= self.weather_roll << 5;
        let roll = self.weather_roll % 100;
        let season = self.season();

        self.weather = match season {
            Season::Spring => if roll < 42 { Weather::Clear } else if roll < 88 { Weather::Rain } else { Weather::Snow },
            Season::Summer => if roll < 72 { Weather::Clear } else { Weather::Rain },
            Season::Autumn => if roll < 48 { Weather::Clear } else if roll < 94 { Weather::Rain } else { Weather::Snow },
            Season::Winter => if roll < 48 { Weather::Clear } else if roll < 72 { Weather::Rain } else { Weather::Snow },
        };
        let spread = (self.weather_roll % 1000) as f32 / 1000.0;
        self.weather_duration = WEATHER_MIN_SECONDS + spread * (WEATHER_MAX_SECONDS - WEATHER_MIN_SECONDS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasons_rotate_every_four_game_days() {
        let mut cycle = SeasonCycle::default();
        assert_eq!(cycle.season(), Season::Spring);
        cycle.tick(SEASON_SECONDS);
        assert_eq!(cycle.season(), Season::Summer);
        cycle.tick(SEASON_SECONDS);
        assert_eq!(cycle.season(), Season::Autumn);
        cycle.tick(SEASON_SECONDS * 2.0);
        assert_eq!(cycle.season(), Season::Spring);
    }

    #[test]
    fn crop_growth_changes_with_season_and_weather() {
        let mut cycle = SeasonCycle::default();
        let spring_rate = cycle.crop_growth_multiplier();
        cycle.tick(SEASON_SECONDS * 3.0);
        assert_eq!(cycle.season(), Season::Winter);
        assert!(cycle.crop_growth_multiplier() < spring_rate);
    }

    #[test]
    fn weather_duration_is_bounded_and_weather_is_valid() {
        let mut cycle = SeasonCycle::default();
        for _ in 0..20 {
            cycle.tick(WEATHER_MAX_SECONDS);
            assert!(cycle.weather_duration >= WEATHER_MIN_SECONDS);
            assert!(cycle.weather_duration <= WEATHER_MAX_SECONDS);
            assert!(matches!(cycle.weather(), Weather::Clear | Weather::Rain | Weather::Snow));
        }
    }
}
