use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;

use crate::error::{invalid, Result};

pub const DEFAULT_TZ: &str = "Europe/Paris";

/// The user's time zone, from `PANTRIUM_TZ` (IANA name, default Europe/Paris).
/// "Today" must not depend on the host clock's zone: LXC containers often run in UTC.
pub fn tz_from_env() -> Result<Tz> {
    let name = std::env::var("PANTRIUM_TZ").unwrap_or_else(|_| DEFAULT_TZ.into());
    match name.parse() {
        Ok(tz) => Ok(tz),
        Err(_) => invalid(format!("unknown time zone in PANTRIUM_TZ: {name}")),
    }
}

pub fn today(tz: Tz) -> NaiveDate {
    Utc::now().with_timezone(&tz).date_naive()
}
