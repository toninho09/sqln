//! The waits for an event of a channel.

use std::time::{Duration, Instant};

use tokio::sync::mpsc::Receiver;

/// Returns the next event. It panics when the deadline passes. One deadline can limit
/// a sequence of events.
#[track_caller]
pub fn next_event<T>(events: &mut Receiver<T>, deadline: Instant) -> T {
    loop {
        assert!(Instant::now() < deadline, "no event arrived");
        if let Ok(event) = events.try_recv() {
            return event;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Reads events until `wanted` returns a value, and returns that value. The wait drops
/// the other events.
#[track_caller]
pub fn wait_event<T, R>(
    events: &mut Receiver<T>,
    deadline: Instant,
    mut wanted: impl FnMut(T) -> Option<R>,
) -> R {
    loop {
        if let Some(found) = wanted(next_event(events, deadline)) {
            return found;
        }
    }
}
