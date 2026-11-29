use chrono::{DateTime, Local};

/// Turns a stored RFC 3339 timestamp into the label the list shows.
///
/// Today's messages show the clock time, yesterday's show "Yesterday", and
/// anything older shows a short date — the same three shapes the UI already
/// uses.
pub fn label(received_at: &str) -> String {
    let Ok(parsed) = DateTime::parse_from_rfc3339(received_at) else {
        return received_at.to_string();
    };

    let now = Local::now();
    let moment = parsed.with_timezone(&Local);
    let date = moment.date_naive();

    if date == now.date_naive() {
        return moment.format("%-I:%M %p").to_string();
    }

    if Some(date) == now.date_naive().pred_opt() {
        return "Yesterday".to_string();
    }

    moment.format("%b %-d").to_string()
}
