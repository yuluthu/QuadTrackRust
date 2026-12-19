use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::models::{Team, User};

/// Puts a deleted team back in its club. It isn't signed up again to the events it was taken out of.
pub async fn store(Authenticated(me): Authenticated<User>, Params(team): Params<i64>) -> laravel::Result<NoContent> {
    laravel::abort_unless(me.is_admin().await?, 403)?;

    let mut record = Team::query()
        .filter(Team::id.eq(team) & Team::deleted_at.is_not_null())
        .first()
        .await?
        .or_abort(404)?;

    let name_taken = Team::query()
        .filter(Team::name.eq(&record.name) & Team::deleted_at.is_null())
        .exists()
        .await?;

    if name_taken {
        invalid!(restore => "Another team has that name now, so rename that one first.");
    }

    update!(record {
        deleted_at: None::<Timestamp>
    })
    .await?;

    Ok(NoContent)
}
