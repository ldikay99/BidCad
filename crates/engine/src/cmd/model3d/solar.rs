//! Where the sun is: the position of the sun in the sky from a date, a time and a place on
//! Earth, worked out offline with the usual low-precision formulas (within about 0.02 degrees
//! from 1950 to 2050, ignoring the bending of light near the horizon).

/// Azimuth clockwise from north and altitude above the horizon, radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    pub azimuth: f64,
    pub altitude: f64,
}

/// Days since noon UTC on 1 January 2000.
fn days(year: i32, month: u32, day: u32, hours: f64) -> f64 {
    let (y, m) = if month <= 2 { (i64::from(year) - 1, i64::from(month) + 12) } else { (i64::from(year), i64::from(month)) };
    let century = y.div_euclid(100);
    let leap = 2 - century + century.div_euclid(4);
    let whole = (365.25 * (y + 4716) as f64).floor() + (30.6001 * (m + 1) as f64).floor();
    whole + f64::from(day) + leap as f64 - 1524.5 + hours / 24.0 - 2_451_545.0
}

/// The sun at a UTC time (`hours` may run past midnight) and a place (degrees, north and east
/// positive).
pub fn sun(year: i32, month: u32, day: u32, hours: f64, latitude: f64, longitude: f64) -> Sun {
    let n = days(year, month, day, hours);
    let g = (357.528 + 0.985_600_3 * n).to_radians();
    let q = 280.460 + 0.985_647_4 * n;
    let l = (q + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let e = (23.439 - 0.000_000_4 * n).to_radians();
    let (right, declination) = ((e.cos() * l.sin()).atan2(l.cos()), (e.sin() * l.sin()).asin());
    let sidereal = 280.460_618_37 + 360.985_647_366_29 * n + longitude;
    let hour = sidereal.to_radians() - right;
    let lat = latitude.to_radians();
    let altitude = (lat.sin() * declination.sin() + lat.cos() * declination.cos() * hour.cos()).clamp(-1.0, 1.0).asin();
    let azimuth = (-declination.cos() * hour.sin()).atan2(lat.cos() * declination.sin() - lat.sin() * declination.cos() * hour.cos());
    Sun { azimuth: bidcad_geom::norm_angle(azimuth), altitude }
}

/// `2026-06-21` as year, month and day.
pub fn date(t: &str) -> Option<(i32, u32, u32)> {
    let mut it = t.trim().split(['-', '/']);
    let (y, m, d) = (it.next()?.parse::<i32>().ok()?, it.next()?.parse::<u32>().ok()?, it.next()?.parse::<u32>().ok()?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (it.next().is_none() && (1800..=2200).contains(&y) && (1..=last).contains(&d)).then_some((y, m, d))
}

/// `14:30` or `9` as hours.
pub fn time(t: &str) -> Option<f64> {
    let mut it = t.trim().split(':');
    let h = it.next()?.trim().parse::<f64>().ok()?;
    let m = it.next().map_or(Some(0.0), |m| m.trim().parse::<f64>().ok())?;
    let s = it.next().map_or(Some(0.0), |s| s.trim().parse::<f64>().ok())?;
    let whole = |v: f64, top: f64| (0.0..top).contains(&v);
    (it.next().is_none() && (0.0..=24.0).contains(&h) && whole(m, 60.0) && whole(s, 60.0)).then(|| h + m / 60.0 + s / 3600.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(s: Sun, azimuth: f64, altitude: f64) {
        assert!(
            (s.azimuth.to_degrees() - azimuth).abs() < 0.3 && (s.altitude.to_degrees() - altitude).abs() < 0.3,
            "{:?} {:?}",
            s.azimuth.to_degrees(),
            s.altitude.to_degrees()
        );
    }

    #[test]
    fn known_places_and_days() {
        // A published worked example: 17 October 2003, 12:30:30 at UTC-7, 39.742476 N 105.1786 W.
        near(sun(2003, 10, 17, 12.0 + 30.5 / 60.0 + 7.0, 39.742_476, -105.1786), 194.34, 39.88);
        // The equator at noon on an equinox: overhead. The pole at midsummer: 23.4 degrees up.
        assert!(sun(2024, 3, 20, 12.12, 0.0, 0.0).altitude.to_degrees() > 89.0);
        near(Sun { azimuth: 0.0, ..sun(2024, 6, 20, 12.0, 90.0, 0.0) }, 0.0, 23.44);
        // Midsummer noon in the southern tropics: the sun stands in the north.
        let s = sun(2024, 6, 21, 12.0 + 58.44 / 15.0, -34.6, -58.44);
        assert!(s.azimuth.to_degrees() < 2.0 || s.azimuth.to_degrees() > 358.0, "{s:?}");
        // Morning in the east, evening in the west, night below the horizon.
        assert!(sun(2024, 6, 21, 7.0, 51.5, 0.0).azimuth.to_degrees() < 120.0);
        assert!(sun(2024, 6, 21, 18.0, 51.5, 0.0).azimuth.to_degrees() > 240.0);
        assert!(sun(2024, 6, 21, 0.0, 51.5, 0.0).altitude < 0.0);
    }

    #[test]
    fn dates_and_times() {
        assert_eq!(date("2024-02-29"), Some((2024, 2, 29)));
        for bad in ["2023-02-29", "2024-13-01", "2024-1", "x", "2024-1-1-1", "99999-1-1", ""] {
            assert_eq!(date(bad), None, "{bad}");
        }
        assert_eq!((time("14:30"), time("9"), time("0:0:36")), (Some(14.5), Some(9.0), Some(0.01)));
        for bad in ["25:00", "12:60", "-1", "a", "1:2:3:4", "nan", "inf"] {
            assert_eq!(time(bad), None, "{bad}");
        }
    }
}
