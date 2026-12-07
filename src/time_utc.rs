//! UTC timestamps at whole seconds. Leap seconds are not represented.

use crate::error::{Result, invalid};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    format_seconds(seconds)
}

pub fn format_seconds(mut seconds: u64) -> String {
    let days = seconds / 86_400;
    seconds %= 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    let second = seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub fn parse(value: &str) -> Result<u64> {
    if value.len() != 20 || !value.ends_with('Z') {
        return Err(invalid("time", "Timestamps must be UTC whole seconds."));
    }
    let year: i64 = value[0..4]
        .parse()
        .map_err(|_| invalid("time", "Timestamp year is invalid."))?;
    let month: u32 = value[5..7]
        .parse()
        .map_err(|_| invalid("time", "Timestamp month is invalid."))?;
    let day: u32 = value[8..10]
        .parse()
        .map_err(|_| invalid("time", "Timestamp day is invalid."))?;
    let hour: u32 = value[11..13]
        .parse()
        .map_err(|_| invalid("time", "Timestamp hour is invalid."))?;
    let minute: u32 = value[14..16]
        .parse()
        .map_err(|_| invalid("time", "Timestamp minute is invalid."))?;
    let second: u32 = value[17..19]
        .parse()
        .map_err(|_| invalid("time", "Timestamp second is invalid."))?;
    if &value[4..5] != "-"
        || &value[7..8] != "-"
        || &value[10..11] != "T"
        || &value[13..14] != ":"
        || &value[16..17] != ":"
    {
        return Err(invalid("time", "Timestamp separators are invalid."));
    }
    if !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 || year < 1970 {
        return Err(invalid("time", "Timestamp fields are out of range."));
    }
    let max_day = days_in_month(year, month);
    if day == 0 || day > max_day {
        return Err(invalid(
            "time",
            "Timestamp day is not a real calendar date.",
        ));
    }
    let days = days_from_civil(year, month, day);
    Ok(days as u64 * 86_400 + hour as u64 * 3_600 + minute as u64 * 60 + second as u64)
}

pub fn plus_days(stamp: &str, days: i64) -> Result<String> {
    let seconds = parse(stamp)? as i64 + days * 86_400;
    if seconds < 0 {
        return Err(invalid(
            "time",
            "Timestamp arithmetic left the supported range.",
        ));
    }
    Ok(format_seconds(seconds as u64))
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let doy =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) as u64 + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe as i64) - 719_468
}
