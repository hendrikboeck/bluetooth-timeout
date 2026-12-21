//! Tests of the settings.

// -- LOCAL IMPORTS

use super::*;

/// The times of warnings, in seconds, for a timeout.
fn warnings(times: &[u64], timeout: u64) -> Vec<u64> {
    let times: Vec<Duration> = times.iter().copied().map(Duration::from_secs).collect();
    WarningTimes::from(times)
        .within(Duration::from_secs(timeout))
        .map(|time| time.as_secs())
        .collect()
}

#[test]
fn warnings_come_in_order_and_once() {
    assert_eq!(warnings(&[10, 60, 30, 10], 300), [60, 30, 10]);
}

#[test]
fn warnings_longer_than_the_timeout_are_left_out() {
    assert_eq!(warnings(&[300, 60, 10], 60), [60, 10]);
}
