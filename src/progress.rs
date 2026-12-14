use std::cell::RefCell;
use std::env;
use std::sync::atomic::{AtomicU8, Ordering};

static LAST_PERCENT: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static SPANS: RefCell<Vec<(u8, u8)>> = const { RefCell::new(Vec::new()) };
}

/// Prints a machine-readable progress event for the graphical client.
///
/// Progress is deliberately limited to interactive GUI jobs. Normal CLI output
/// and scheduled reports stay clean and compatible with existing consumers.
pub fn report(percent: u8, stage: &str) {
    if !enabled() {
        return;
    }
    let stage = stage
        .replace(['\n', '\r'], " ")
        .replace(':', " ·")
        .trim()
        .to_owned();
    let requested = SPANS.with(|spans| {
        let (start, end) = spans.borrow().last().copied().unwrap_or((0, 100));
        map_percent(percent, start, end)
    });
    let mut shown = LAST_PERCENT.load(Ordering::Relaxed);
    while shown < requested {
        match LAST_PERCENT.compare_exchange_weak(
            shown,
            requested,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => {
                shown = requested;
                break;
            }
            Err(actual) => shown = actual,
        }
    }
    eprintln!("@systemcare:progress:{shown}:{stage}");
}

/// Maps progress reported inside `operation` to the specified part of the
/// current progress span. Spans can be nested; each starts and ends on a scale
/// from 0 to 100 relative to its parent.
pub fn with_span<T>(start: u8, end: u8, operation: impl FnOnce() -> T) -> T {
    SPANS.with(|spans| {
        let mut spans = spans.borrow_mut();
        let (parent_start, parent_end) = spans.last().copied().unwrap_or((0, 100));
        spans.push((
            map_percent(start, parent_start, parent_end),
            map_percent(end, parent_start, parent_end),
        ));
    });
    let result = operation();
    SPANS.with(|spans| {
        spans.borrow_mut().pop();
    });
    result
}

fn map_percent(percent: u8, start: u8, end: u8) -> u8 {
    let percent = u16::from(percent.min(100));
    let start = u16::from(start.min(100));
    let end = u16::from(end.min(100).max(start as u8));
    (start + (end - start) * percent / 100) as u8
}

fn enabled() -> bool {
    env::var_os("SYSTEMCARE_GUI_JOB").is_some() || env::var_os("SYSTEMCARE_PROGRESS").is_some()
}

#[cfg(test)]
mod tests {
    use super::map_percent;

    #[test]
    fn maps_progress_into_span_without_overflow() {
        assert_eq!(map_percent(0, 5, 95), 5);
        assert_eq!(map_percent(50, 5, 95), 50);
        assert_eq!(map_percent(100, 5, 95), 95);
        assert_eq!(map_percent(100, 95, 95), 95);
    }

    #[test]
    fn clamps_span_and_percent_boundaries() {
        assert_eq!(map_percent(255, 0, 255), 100);
        assert_eq!(map_percent(25, 80, 20), 80);
    }
}
