use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};

use super::api::board;
use crate::models::User;

pub async fn show(auth: Auth<User>) -> laravel::Result<Page> {
    let board = board::payload(false, auth.id().await?).await;

    Ok(inertia::render(
        "welcome",
        props! { canRegister => true, board => board },
    ))
}
