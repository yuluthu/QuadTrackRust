pub mod clock;
pub mod logo;
pub mod scores;
pub mod venue;

use std::sync::LazyLock;

/// The towns a club may give as its location.
pub fn uk_places() -> &'static [String] {
    static PLACES: LazyLock<Vec<String>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../resources/data/uk-places.json"))
            .expect("uk-places.json is a list of names")
    });

    &PLACES
}
