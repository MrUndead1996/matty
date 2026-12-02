//! Mattermost 11's `date` and `datetime` dialog fields: a calendar, or a
//! calendar and a time, kept between the element's `min_date` and
//! `max_date`. Submitted as the web app does: `2026-12-02` for a date, and
//! the picked local time in UTC as `2026-12-02T14:30:00Z` for a datetime.

use gpui_kit::{App, AppContext as _, Context, Entity};
use jiff::{Span, Timestamp, Zoned, civil::Date, tz::TimeZone};
use matty_api::models::DialogElement;

use super::InteractiveDialogView;
use crate::settings::ClockFormat;
use crate::ui::{
    calendar::{CalendarDate, CalendarState},
    date_time_picker::{CalendarTime, DateTimeState, HourCycle},
};

/// The day `text` names, counted from `today`: `today`, `tomorrow`,
/// `yesterday`, `+3d`, `-1w`, `+2m`, or a date such as `2026-12-02` (a
/// datetime's date part counts too).
pub fn resolve(text: &str, today: Date) -> Option<Date> {
    let text = text.trim().to_lowercase();
    match text.as_str() {
        "" => return None,
        "today" => return Some(today),
        "tomorrow" => return today.tomorrow().ok(),
        "yesterday" => return today.yesterday().ok(),
        _ => {}
    }
    if let Some(unit) = text.chars().last().filter(|unit| "dwm".contains(*unit))
        && let Some(count) = text
            .strip_suffix(unit)
            .filter(|count| count.starts_with(['+', '-']) && count.len() <= 5)
            .and_then(|count| count.parse::<i64>().ok())
    {
        let span = match unit {
            'd' => Span::new().try_days(count),
            'w' => Span::new().try_weeks(count),
            _ => Span::new().try_months(count),
        };
        return span.ok().and_then(|span| today.checked_add(span).ok());
    }
    text.get(..10)?.parse().ok()
}

/// A `date` field's calendar: today, the limits, and the default picked.
pub fn date_state(
    element: &DialogElement,
    now: &Zoned,
    cx: &mut Context<InteractiveDialogView>,
) -> Entity<CalendarState> {
    let today = now.date();
    let (min, max) = limits(element, today);
    let picked = resolve(&element.default, today).map(calendar_date);
    let state = cx.new(|cx| {
        let mut state = CalendarState::new(cx);
        state.set_today(calendar_date(today), cx);
        state.set_limits(min, max, cx);
        state.set_selected(picked, cx);
        state
    });
    cx.observe(&state, |_, _, cx| cx.notify()).detach();
    state
}

/// A `datetime` field's picker: the user's clock, the limits, and the
/// default (a time such as `2026-12-02T14:30:00Z`, or a day) picked.
pub fn datetime_state(
    element: &DialogElement,
    now: &Zoned,
    clock: ClockFormat,
    cx: &mut Context<InteractiveDialogView>,
) -> Entity<DateTimeState> {
    let today = now.date();
    let (min, max) = limits(element, today);
    let picked = element
        .default
        .trim()
        .parse::<Timestamp>()
        .ok()
        .map(|at| at.to_zoned(now.time_zone().clone()))
        .map(|at| (Some(at.date()), at.hour() as u8, at.minute() as u8))
        .or_else(|| resolve(&element.default, today).map(|date| (Some(date), 9, 0)));
    let state = cx.new(DateTimeState::new);
    state.update(cx, |state, cx| {
        state.calendar().clone().update(cx, |calendar, cx| {
            calendar.set_today(calendar_date(today), cx)
        });
        state.set_hour_cycle(
            match clock {
                ClockFormat::TwelveHour => HourCycle::H12,
                ClockFormat::TwentyFourHour => HourCycle::H23,
            },
            cx,
        );
        state.set_limits(
            min.map(|date| (date, time(0, 0))),
            max.map(|date| (date, time(23, 59))),
            cx,
        );
        if let Some((date, hour, minute)) = picked {
            state.set_value(date.map(calendar_date), time(hour, minute), cx);
        }
    });
    cx.observe(&state, |_, _, cx| cx.notify()).detach();
    state
}

/// The picked date as `2026-12-02`, or empty.
pub fn date_text(state: &Entity<CalendarState>, cx: &App) -> String {
    state.read(cx).selected().map(iso).unwrap_or_default()
}

/// The picked local time in UTC as `2026-12-02T14:30:00Z`, or empty.
pub fn datetime_text(state: &Entity<DateTimeState>, zone: &TimeZone, cx: &App) -> String {
    let state = state.read(cx);
    state
        .date(cx)
        .and_then(|date| utc_text(date, state.time(), zone))
        .unwrap_or_default()
}

fn utc_text(date: CalendarDate, time: CalendarTime, zone: &TimeZone) -> Option<String> {
    let date = jiff_date(date)?;
    let local = date.at(time.hour() as i8, time.minute() as i8, 0, 0);
    let at = local.to_zoned(zone.clone()).ok()?;
    Some(at.timestamp().strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
}

fn limits(element: &DialogElement, today: Date) -> (Option<CalendarDate>, Option<CalendarDate>) {
    (
        resolve(&element.min_date, today).map(calendar_date),
        resolve(&element.max_date, today).map(calendar_date),
    )
}

fn iso(date: CalendarDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

fn calendar_date(date: Date) -> CalendarDate {
    CalendarDate::new(date.year() as i32, date.month() as u8, date.day() as u8)
        .unwrap_or_else(|| CalendarDate::from_days(0))
}

fn jiff_date(date: CalendarDate) -> Option<Date> {
    Date::new(
        i16::try_from(date.year()).ok()?,
        date.month() as i8,
        date.day() as i8,
    )
    .ok()
}

fn time(hour: u8, minute: u8) -> CalendarTime {
    CalendarTime::new(hour, minute).unwrap_or_else(|| CalendarTime::new(0, 0).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn days_read_like_the_web_app() {
        let today = day("2026-12-02");
        let read = |text: &str| resolve(text, today);
        assert_eq!(read("today"), Some(today));
        assert_eq!(read(" Tomorrow "), Some(day("2026-12-03")));
        assert_eq!(read("yesterday"), Some(day("2026-12-01")));
        assert_eq!(read("+3d"), Some(day("2026-12-05")));
        assert_eq!(read("-1w"), Some(day("2026-11-25")));
        assert_eq!(read("+2m"), Some(day("2027-02-02")));
        assert_eq!(read("2027-01-15"), Some(day("2027-01-15")));
        assert_eq!(read("2027-01-15T10:00:00Z"), Some(day("2027-01-15")));
        assert_eq!(read(""), None);
        assert_eq!(read("3d"), None);
        assert_eq!(read("+99999d"), None);
        assert_eq!(read("soon"), None);
    }

    #[test]
    fn a_datetime_goes_in_utc() {
        let zone = TimeZone::get("Asia/Kolkata").unwrap();
        let date = CalendarDate::new(2026, 12, 2).unwrap();
        assert_eq!(
            utc_text(date, time(14, 30), &zone).as_deref(),
            Some("2026-12-02T09:00:00Z")
        );
        assert_eq!(iso(date), "2026-12-02");
    }
}
