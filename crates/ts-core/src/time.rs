pub fn iso(ms: f64) -> String {
    let ms = ms.max(0.0) as i64;
    let (days, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil(days);
    let s = rest / 1000;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", s / 3600, s / 60 % 60, s % 60, rest % 1000)
}

pub fn from_iso(s: &str) -> Option<f64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[10] != b'T' || !s.ends_with('Z') {
        return None;
    }
    let ms = if b[19] == b'.' { n(20, 23)? } else { 0 };
    let days = days(n(0, 4)?, n(5, 7)?, n(8, 10)?);
    Some((((days * 24 + n(11, 13)?) * 60 + n(14, 16)?) * 60 + n(17, 19)?) as f64 * 1000.0 + ms as f64)
}

pub fn day(ms: f64, offset_min: f64) -> i64 {
    let x = (ms + offset_min * 60_000.0) / 86_400_000.0;
    if !x.is_finite() {
        return if x.is_sign_negative() {
            i64::MIN
        } else if x.is_sign_positive() {
            i64::MAX - 719_468
        } else {
            0
        };
    }
    (x.floor() as i64).min(i64::MAX - 719_468)
}

pub fn day_label(ms: f64, offset_min: f64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, m, d) = civil(day(ms, offset_min));
    format!("{d} {}", MONTHS[(m - 1) as usize])
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

const SHORTEST_FRAME_MS: f64 = 7.2;

pub fn too_soon(last_frame: f64, this_frame: f64) -> bool {
    (0.0..SHORTEST_FRAME_MS).contains(&(this_frame - last_frame))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_moves_evenly_at_60_to_120_frames_a_second() {
        for (screen, want) in [(60, 60.0), (75, 75.0), (90, 90.0), (120, 120.0), (144, 72.0), (165, 82.5), (240, 120.0), (360, 120.0)] {
            let (mut last, mut gaps) = (f64::NEG_INFINITY, vec![]);
            for n in 0..screen * 2 {
                let now = f64::from(n) * 1000.0 / f64::from(screen);
                if !too_soon(last, now) {
                    gaps.push(now - last);
                    last = now;
                }
            }
            let gaps = &gaps[1..];
            assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 0.001), "{screen}: uneven");
            assert!((1000.0 / gaps[0] - want).abs() < 0.01, "{screen}");
        }
    }

    #[test]
    fn days_in_words() {
        assert_eq!(day_label(0.0, 0.0), "1 Jan");
        assert_eq!(day_label(from_iso("2026-12-17T20:00:00.000Z").unwrap(), 0.0), "17 Dec");
        assert_eq!(day_label(from_iso("2026-12-17T20:00:00.000Z").unwrap(), 480.0), "18 Dec");
    }

    #[test]
    fn iso_round_trip() {
        assert_eq!(iso(0.0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(951_782_400_000.0), "2000-02-29T00:00:00.000Z");
        for ms in [1.0, 1_797_494_400_123.0, 4_102_444_799_999.0] {
            assert_eq!(from_iso(&iso(ms)), Some(ms));
        }
        assert_eq!(from_iso("yesterday"), None);
    }

    #[test]
    fn local_day() {
        let t = from_iso("2026-12-17T17:30:00.000Z").unwrap();
        assert_eq!(day(t, 0.0) + 1, day(t, 480.0));
    }

    #[test]
    fn extreme_times_do_not_panic() {
        for ms in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN, -1.0] {
            let _ = day(ms, 0.0);
            assert!(!day_label(ms, 480.0).is_empty());
            let _ = iso(ms);
        }
    }
}
