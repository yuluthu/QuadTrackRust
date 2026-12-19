use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

pub async fn show(Params((event, game)): Params<(i64, i64)>) -> Page {
    inertia::render("events/game", props! { eventId => event, gameId => game })
}
