use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

pub async fn index(Params(club): Params<i64>) -> Page {
    inertia::render("clubs/teams", props! { clubId => club })
}
