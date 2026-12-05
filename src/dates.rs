//! A moment, as seconds since 1970 in UTC, turned into the calendar a
//! file format wants it in: an EPUB's modified date, a document's
//! created date, the time on each file in a zip.

/// A date and time in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civil {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Civil {
    /// The calendar date and time of `seconds` after the start of 1970.
    /// A moment before 1970 is taken as 1970 itself: nothing storypnt
    /// writes is older.
    pub fn of(seconds: i64) -> Civil {
        let seconds = seconds.max(0);
        let days = seconds / 86_400;
        let rest = seconds % 86_400;
        let (year, month, day) = from_days(days);
        Civil {
            year,
            month,
            day,
            hour: (rest / 3_600) as u32,
            minute: (rest % 3_600 / 60) as u32,
            second: (rest % 60) as u32,
        }
    }

    /// "2026-12-05T14:03:09Z", as EPUB's `dcterms:modified` and Word's
    /// `dcterms:created` have it.
    pub fn iso(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    /// "2026-12-05".
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// The year, month and day `days` days after 1 January 1970: the
/// proleptic Gregorian calendar, counted in eras of 400 years, each of
/// which repeats exactly.
fn from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // Months counted from March, so February, with its leap day, is last.
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_from_march + 2) / 5 + 1) as u32;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_read_as_its_date_and_time() {
        assert_eq!(Civil::of(0).iso(), "1970-01-01T00:00:00Z");
        // 2026-12-05 14:03:09 UTC.
        assert_eq!(Civil::of(1_796_479_389).iso(), "2026-12-05T14:03:09Z");
        // A leap day, and the last moment of a leap year.
        assert_eq!(Civil::of(951_782_400).date(), "2000-02-29");
        assert_eq!(Civil::of(1_735_689_599).iso(), "2024-12-31T23:59:59Z");
        assert_eq!(Civil::of(-5).iso(), "1970-01-01T00:00:00Z");
    }
}
