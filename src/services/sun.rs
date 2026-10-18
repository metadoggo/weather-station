use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaylightPhase {
    Day,                  // Sun >= 0° -> 100%
    CivilTwilight,        // -6° <= Sun < 0° -> 80%
    NauticalTwilight,     // -12° <= Sun < -6° -> 60%
    AstronomicalTwilight, // -18° <= Sun < -12° -> 40%
    Night,                // Sun < -18° -> 17%
}

impl DaylightPhase {
    pub fn target_brightness_pct(&self) -> u8 {
        match self {
            DaylightPhase::Day => 100,
            DaylightPhase::CivilTwilight => 80,
            DaylightPhase::NauticalTwilight => 60,
            DaylightPhase::AstronomicalTwilight => 40,
            DaylightPhase::Night => 17,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            DaylightPhase::Day => "Day",
            DaylightPhase::CivilTwilight => "Civil Twilight",
            DaylightPhase::NauticalTwilight => "Nautical Twilight",
            DaylightPhase::AstronomicalTwilight => "Astronomical Twilight",
            DaylightPhase::Night => "Night",
        }
    }
}

/// Computes the solar elevation angle in degrees for a given latitude, longitude, and Unix epoch seconds.
/// Standard NOAA Solar Calculation equations based on Jean Meeus' Astronomical Algorithms.
pub fn calculate_solar_elevation(lat_deg: f64, lon_deg: f64, epoch_sec: i64) -> f64 {
    let rad = |deg: f64| deg * (PI / 180.0);
    let deg = |r: f64| r * (180.0 / PI);

    // Julian centuries since J2000.0
    let jd = 2440587.5 + (epoch_sec as f64) / 86400.0;
    let t = (jd - 2451545.0) / 36525.0;

    // Geometric mean longitude and anomaly of the Sun
    let l0 = (280.46646 + t * (36000.76983 + t * 0.0003032)).rem_euclid(360.0);
    let m = (357.52911 + t * (35999.05029 - 0.0001537 * t)).rem_euclid(360.0);
    let e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);

    // Equation of center
    let m_rad = rad(m);
    let c = m_rad.sin() * (1.914602 - t * (0.004817 + 0.000014 * t))
        + (2.0 * m_rad).sin() * (0.019993 - 0.000101 * t)
        + (3.0 * m_rad).sin() * 0.000289;
    let sun_lon = l0 + c;

    // Obliquity of the ecliptic
    let eps = 23.439291 - 0.0130042 * t;

    // Declination
    let sin_dec = rad(eps).sin() * rad(sun_lon).sin();
    let cos_dec = (1.0 - sin_dec * sin_dec).max(0.0).sqrt();

    // Equation of time in minutes
    let y = (rad(eps) / 2.0).tan().powi(2);
    let l0_rad = rad(l0);
    let eq_time = 4.0
        * deg(y * (2.0 * l0_rad).sin() - 2.0 * e * m_rad.sin()
            + 4.0 * e * y * m_rad.sin() * (2.0 * l0_rad).cos()
            - 0.5 * (y * y) * (4.0 * l0_rad).sin()
            - 1.25 * (e * e) * (2.0 * m_rad).sin());

    // True solar time in minutes
    let day_sec = (epoch_sec.rem_euclid(86400)) as f64;
    let solar_time_min = day_sec / 60.0 + 4.0 * lon_deg + eq_time;

    // Solar hour angle in degrees
    let hour_angle_deg = (solar_time_min / 4.0) - 180.0;

    // Solar elevation angle
    let sin_elev =
        rad(lat_deg).sin() * sin_dec + rad(lat_deg).cos() * cos_dec * rad(hour_angle_deg).cos();
    deg(sin_elev.clamp(-1.0, 1.0).asin())
}

/// Evaluates the current daylight phase and brightness based on solar elevation angle:
/// - >= 0°: Day (100% full brightness)
/// - -6°..0°: Civil twilight (80%)
/// - -12°..-6°: Nautical twilight (60%)
/// - -18°..-12°: Astronomical twilight (40%)
/// - < -18°: Night (17% min brightness)
pub fn get_daylight_phase(lat_deg: f64, lon_deg: f64, epoch_sec: i64) -> (DaylightPhase, f64) {
    let elev = calculate_solar_elevation(lat_deg, lon_deg, epoch_sec);
    let phase = if elev >= 0.0 {
        DaylightPhase::Day
    } else if elev >= -6.0 {
        DaylightPhase::CivilTwilight
    } else if elev >= -12.0 {
        DaylightPhase::NauticalTwilight
    } else if elev >= -18.0 {
        DaylightPhase::AstronomicalTwilight
    } else {
        DaylightPhase::Night
    };
    (phase, elev)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_daylight_phase_brightness() {
        assert_eq!(DaylightPhase::Day.target_brightness_pct(), 100);
        assert_eq!(DaylightPhase::CivilTwilight.target_brightness_pct(), 80);
        assert_eq!(DaylightPhase::NauticalTwilight.target_brightness_pct(), 60);
        assert_eq!(
            DaylightPhase::AstronomicalTwilight.target_brightness_pct(),
            40
        );
        assert_eq!(DaylightPhase::Night.target_brightness_pct(), 17);
    }

    #[test]
    fn test_london_solar_elevation() {
        let london_lat = 51.5074;
        let london_lon = -0.1278;

        // 2026-10-15 12:00:00 UTC (Noon in London) -> Sun is high up (>25°)
        let noon_epoch = 1792065600; // approx midday
        let (phase_noon, elev_noon) = get_daylight_phase(london_lat, london_lon, noon_epoch);
        assert_eq!(phase_noon, DaylightPhase::Day);
        assert!(elev_noon > 0.0);

        // 2026-10-15 00:00:00 UTC (Midnight in London) -> Sun is deep below horizon (<-30°)
        let midnight_epoch = 1792022400;
        let (phase_midnight, elev_midnight) =
            get_daylight_phase(london_lat, london_lon, midnight_epoch);
        assert_eq!(phase_midnight, DaylightPhase::Night);
        assert!(elev_midnight < -18.0);
    }
}
