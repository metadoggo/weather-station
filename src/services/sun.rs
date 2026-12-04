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
            DaylightPhase::CivilTwilight => 70,
            DaylightPhase::NauticalTwilight => 40,
            DaylightPhase::AstronomicalTwilight => 15,
            DaylightPhase::Night => 1,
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

/// Calculates (sunrise_utc_minutes, sunset_utc_minutes) relative to UTC midnight for a given epoch.
/// Standard NOAA Solar Calculation equations.
pub fn calculate_sunrise_sunset(lat_deg: f64, lon_deg: f64, epoch_sec: i64) -> Option<(f64, f64)> {
    let rad = |deg: f64| deg * (PI / 180.0);
    let deg = |r: f64| r * (180.0 / PI);

    let jd = 2440587.5 + (epoch_sec as f64) / 86400.0;
    let t = (jd - 2451545.0) / 36525.0;

    let l0 = (280.46646 + t * (36000.76983 + t * 0.0003032)).rem_euclid(360.0);
    let m = (357.52911 + t * (35999.05029 - 0.0001537 * t)).rem_euclid(360.0);
    let e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);

    let m_rad = rad(m);
    let c = m_rad.sin() * (1.914602 - t * (0.004817 + 0.000014 * t))
        + (2.0 * m_rad).sin() * (0.019993 - 0.000101 * t)
        + (3.0 * m_rad).sin() * 0.000289;
    let sun_lon = l0 + c;

    let eps = 23.439291 - 0.0130042 * t;

    let sin_dec = rad(eps).sin() * rad(sun_lon).sin();
    let cos_dec = (1.0 - sin_dec * sin_dec).max(0.0).sqrt();

    let y = (rad(eps) / 2.0).tan().powi(2);
    let l0_rad = rad(l0);
    let eq_time = 4.0
        * deg(y * (2.0 * l0_rad).sin() - 2.0 * e * m_rad.sin()
            + 4.0 * e * y * m_rad.sin() * (2.0 * l0_rad).cos()
            - 0.5 * (y * y) * (4.0 * l0_rad).sin()
            - 1.25 * (e * e) * (2.0 * m_rad).sin());

    // Solar noon in UTC minutes from UTC midnight
    let solar_noon_utc_min = 720.0 - 4.0 * lon_deg - eq_time;

    // Zenith angle for sunrise/sunset (90°50' = 90.8333°)
    let zenith_rad = rad(90.8333);
    let cos_ha = (zenith_rad.cos() - rad(lat_deg).sin() * sin_dec) / (rad(lat_deg).cos() * cos_dec);

    if cos_ha > 1.0 || cos_ha < -1.0 {
        // Polar night (no rise) or midnight sun (no set)
        return None;
    }

    let ha_deg = deg(cos_ha.acos());
    let ha_min = ha_deg * 4.0;

    let sunrise_utc_min = solar_noon_utc_min - ha_min;
    let sunset_utc_min = solar_noon_utc_min + ha_min;

    Some((sunrise_utc_min, sunset_utc_min))
}

fn format_sun_event_time(event_epoch: i64, now_epoch: i64, utc_offset_seconds: i32) -> String {
    let remaining_secs = event_epoch - now_epoch;
    if remaining_secs > 0 && remaining_secs < 3600 {
        let mins = ((remaining_secs + 59) / 60).clamp(1, 59);
        return format!("{} min", mins);
    }
    let local_sec = (event_epoch + utc_offset_seconds as i64).rem_euclid(86400);
    format!("{:02}:{:02}", local_sec / 3600, (local_sec % 3600) / 60)
}

/// Finds the next upcoming sun event (sunrise or sunset):
/// - If current time < today's sunrise: returns (true, today's sunrise "HH:MM" or "N min" if < 1h)
/// - If current time < today's sunset: returns (false, today's sunset "HH:MM" or "N min" if < 1h)
/// - Otherwise: returns (true, tomorrow's sunrise "HH:MM" or "N min" if < 1h)
pub fn get_next_sun_event(
    lat_deg: f64,
    lon_deg: f64,
    epoch_sec: i64,
    utc_offset_seconds: i32,
) -> (bool, String) {
    if epoch_sec < 1700000000 {
        return (true, "06:00".to_string());
    }

    let local_epoch = epoch_sec + utc_offset_seconds as i64;
    // `local_day_start` is numerically the epoch of UTC midnight on the *local* calendar date.
    // `calculate_sunrise_sunset` returns minutes from UTC midnight of that date, so this is the
    // correct base (subtracting the UTC offset here would shift every event by -offset).
    let local_day_start = local_epoch - local_epoch.rem_euclid(86400);
    let utc_day_start = local_day_start;

    // Evaluate today's sun events at solar midday
    let noon_today = utc_day_start + 43200;
    if let Some((rise_min, set_min)) = calculate_sunrise_sunset(lat_deg, lon_deg, noon_today) {
        let rise_epoch = utc_day_start + (rise_min * 60.0).round() as i64;
        let set_epoch = utc_day_start + (set_min * 60.0).round() as i64;

        if epoch_sec < rise_epoch {
            // Next event is today's sunrise
            return (
                true,
                format_sun_event_time(rise_epoch, epoch_sec, utc_offset_seconds),
            );
        } else if epoch_sec < set_epoch {
            // Next event is today's sunset
            return (
                false,
                format_sun_event_time(set_epoch, epoch_sec, utc_offset_seconds),
            );
        }
    }

    // Otherwise, next event is tomorrow's sunrise
    let utc_day_start_tom = utc_day_start + 86400;
    let noon_tom = utc_day_start_tom + 43200;
    if let Some((rise_min_tom, _)) = calculate_sunrise_sunset(lat_deg, lon_deg, noon_tom) {
        let rise_epoch_tom = utc_day_start_tom + (rise_min_tom * 60.0).round() as i64;
        return (
            true,
            format_sun_event_time(rise_epoch_tom, epoch_sec, utc_offset_seconds),
        );
    }

    // Default fallback if polar zone
    (true, "06:00".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_daylight_phase_brightness() {
        assert_eq!(DaylightPhase::Day.target_brightness_pct(), 100);
        assert_eq!(DaylightPhase::CivilTwilight.target_brightness_pct(), 70);
        assert_eq!(DaylightPhase::NauticalTwilight.target_brightness_pct(), 40);
        assert_eq!(
            DaylightPhase::AstronomicalTwilight.target_brightness_pct(),
            15
        );
        assert_eq!(DaylightPhase::Night.target_brightness_pct(), 1);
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

    #[test]
    fn test_next_sun_event_transition() {
        let london_lat = 51.5074;
        let london_lon = -0.1278;
        let utc_offset = 3600; // BST (+1h)

        // 2026-10-20 05:00 BST -> before sunrise -> next is sunrise
        let pre_dawn = 1792468800;
        let (is_sunrise_early, _) =
            get_next_sun_event(london_lat, london_lon, pre_dawn, utc_offset);
        assert!(is_sunrise_early);

        // 2026-10-20 12:00 BST -> midday -> next is sunset
        let midday = 1792494000;
        let (is_sunrise_mid, _) = get_next_sun_event(london_lat, london_lon, midday, utc_offset);
        assert!(!is_sunrise_mid);

        // 2026-10-20 20:00 BST -> evening after sunset -> next is tomorrow's sunrise
        let evening = 1792522800;
        let (is_sunrise_eve, _) = get_next_sun_event(london_lat, london_lon, evening, utc_offset);
        assert!(is_sunrise_eve);
    }

    #[test]
    fn test_next_sun_event_within_one_hour_shows_minutes() {
        let london_lat = 51.5074;
        let london_lon = -0.1278;
        let utc_offset = 3600; // BST (+1h)

        // Compute exact sunset on 2026-10-20 BST (midday = 1792494000)
        let midday = 1792494000i64;
        let local_epoch = midday + utc_offset as i64;
        let utc_day_start = local_epoch - local_epoch.rem_euclid(86400);
        let (_, set_min) =
            calculate_sunrise_sunset(london_lat, london_lon, utc_day_start + 43200).unwrap();
        let set_epoch = utc_day_start + (set_min * 60.0).round() as i64;

        // 49 minutes before sunset -> "49 min"
        let (is_sunrise_49m, label_49m) =
            get_next_sun_event(london_lat, london_lon, set_epoch - 49 * 60, utc_offset);
        assert!(!is_sunrise_49m);
        assert_eq!(label_49m, "49 min");

        // 90 minutes before sunset -> "HH:MM"
        let (is_sunrise_90m, label_90m) =
            get_next_sun_event(london_lat, london_lon, set_epoch - 90 * 60, utc_offset);
        assert!(!is_sunrise_90m);
        assert!(label_90m.contains(':'));
    }

    #[test]
    fn test_sunset_time_is_local_not_shifted_by_offset() {
        // London 2026-10-20 12:00 BST: sunset is ~17:57 BST (16:57 UTC).
        let (_, label) = get_next_sun_event(51.5074, -0.1278, 1792494000, 3600);
        assert!(
            label.starts_with("17:"),
            "expected ~17:5x BST, got {}",
            label
        );

        // Same instant viewed with UTC offset 0 should show ~16:5x.
        let (_, label_utc) = get_next_sun_event(51.5074, -0.1278, 1792494000, 0);
        assert!(
            label_utc.starts_with("16:"),
            "expected ~16:5x UTC, got {}",
            label_utc
        );
    }
}
