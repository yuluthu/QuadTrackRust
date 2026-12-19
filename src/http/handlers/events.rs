use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

pub async fn show(Params(event): Params<i64>) -> Page {
    inertia::render("events/show", props! { eventId => event })
}
