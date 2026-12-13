// SPDX-License-Identifier: MIT
//! The moment a game was saved: seconds since 1970 (UTC), in the file as ISO 8601
//! (`2026-12-13T01:36:38Z`).

/// The year, month, day, hour, minute and second (UTC) of `unix`.
pub fn civil(unix: i64) -> [i32; 6] {
    let (days, secs) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    // Years that begin in March, in eras of 400: the leap day is a year's last.
    let z = days + 719_468;
    let (era, day) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    [
        year + era * 400 + i64::from(month <= 2),
        month,
        of_year - (153 * m + 2) / 5 + 1,
        secs / 3_600,
        secs / 60 % 60,
        secs % 60,
    ]
    .map(|n| n as i32)
}

pub fn iso(unix: i64) -> String {
    let [y, mo, d, h, mi, s] = civil(unix);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// A moment written as [`iso`] does (parts of a second are dropped); `None` for anything else.
pub fn parse(text: &str) -> Option<i64> {
    let t = text.strip_suffix('Z')?;
    let (whole, part) = t.split_once('.').unwrap_or((t, "0"));
    let shape = whole.len() == 19
        && whole.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            10 => b == b'T',
            13 | 16 => b == b':',
            _ => b.is_ascii_digit(),
        });
    if !shape || part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |a: usize, b: usize| whole[a..b].parse::<i64>().ok();
    let (y, mo, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, s) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&mo) || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    let y0 = y - i64::from(mo <= 2);
    let (era, year) = (y0.div_euclid(400), y0.rem_euclid(400));
    let of_year = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + year * 365 + year / 4 - year / 100 + of_year - 719_468;
    let unix = days * 86_400 + h * 3_600 + mi * 60 + s;
    // A day its month does not have comes out as another one.
    (civil(unix)[..3] == [y, mo, d].map(|n| n as i32)).then_some(unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_go_back_and_forth() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_797_125_798), "2026-12-13T01:36:38Z");
        assert_eq!(parse("2026-12-13T01:36:38Z"), Some(1_797_125_798));
        assert_eq!(parse("2026-12-13T01:36:38.250Z"), Some(1_797_125_798));
        // Every day of 400 years and a bit, at some time of it.
        for day in 0..150_000 {
            let t = day * 86_400 + day * 7_919 % 86_400;
            assert_eq!(parse(&iso(t)), Some(t), "{}", iso(t));
        }
        for wrong in [
            "",
            "2026-12-13",
            "2026-12-13T01:36:38",
            "2026-12-13T01:36:38+01:00",
            "2026-13-01T00:00:00Z",
            "2026-02-29T00:00:00Z",
            "2026-12-13T24:00:00Z",
            "2026-12-13 01:36:38Z",
            "2026-12-13T01:36:38.Z",
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
