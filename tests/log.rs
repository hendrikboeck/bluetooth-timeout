//! Tests of the filter of the log.

// -- LOCAL IMPORTS

use super::*;

#[test]
fn without_a_filter_the_level_is_info() {
    for text in [None, Some("")] {
        let filter = parse_filter(text).unwrap();
        assert!(filter.would_enable("bluetooth_timeout", &Level::INFO));
        assert!(!filter.would_enable("bluetooth_timeout", &Level::DEBUG));
    }
}

#[test]
fn a_filter_can_name_a_level_or_a_target() {
    let everything = parse_filter(Some("debug")).unwrap();
    assert!(everything.would_enable("zbus", &Level::DEBUG));

    let one = parse_filter(Some("bluetooth_timeout=debug")).unwrap();
    assert!(one.would_enable("bluetooth_timeout::watcher", &Level::DEBUG));
    assert!(!one.would_enable("zbus", &Level::ERROR));
}

#[test]
fn a_filter_that_is_not_valid_is_an_error() {
    assert!(parse_filter(Some("bluetooth_timeout=loud")).is_err());
}
