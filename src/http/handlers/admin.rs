use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    laravel::abort_unless(user.is_admin().await?, 403)?;

    Ok(inertia::render("admin/index", props! {}))
}
