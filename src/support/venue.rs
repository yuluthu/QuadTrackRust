use laravel::time::ZonedDateTime;
use laravel::time::civil::{Date, DateTime};

/// Fixtures are entered, stored and shown in UK wall-clock time.
pub const TIMEZONE: &str = "Europe/London";

pub fn now() -> laravel::Result<ZonedDateTime> {
    Ok(laravel::now().in_tz(TIMEZONE)?)
}

/// The wall-clock time at the venue, to compare with games' start times.
pub fn clock() -> laravel::Result<DateTime> {
    Ok(now()?.datetime())
}

/// Whether the date is today or later at the venue.
pub fn is_today_or_later(date: Date) -> laravel::Result<bool> {
    Ok(date >= now()?.date())
}
