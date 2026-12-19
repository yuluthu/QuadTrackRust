use laravel::http::UploadedFile;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Event, User};
use crate::support::logo;

#[laravel::input]
#[validate(authenticated)]
pub struct NewLogo {
    #[validate(required, mimes("jpg", "jpeg", "png", "webp", "gif"), max_kilobytes(2048))]
    logo: UploadedFile,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(event): Params<i64>,
    Valid(input): Valid<NewLogo>,
) -> laravel::Result<Json<Value>> {
    let mut record = Event::find(event).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_events(Some(event)).await?, 403)?;

    let logo = logo::replace(Some(input.logo), "events", record.logo.clone()).await?;
    update!(record { logo }).await?;

    Ok(Json(json!({ "logo": logo::url(record.logo.as_deref()) })))
}
