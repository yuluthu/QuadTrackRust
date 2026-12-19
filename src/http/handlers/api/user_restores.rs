use laravel::db;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use super::roster_restores;
use crate::models::{EventRoster, User, UserRole};

/// Brings back a deleted user with the roles and roster places they lost by being deleted, not any taken away before.
/// A place that has since been filled stays hidden.
pub async fn store(Authenticated(me): Authenticated<User>, Params(user): Params<i64>) -> laravel::Result<NoContent> {
    laravel::abort_unless(me.is_admin().await?, 403)?;

    let mut record = User::find(user).await?.or_abort(404)?;
    let deleted_at = record.deleted_at.or_abort(404)?;

    db::transaction(async |_| {
        update!(record {
            deleted_at: None::<Timestamp>
        })
        .await?;
        // Deleting a user stamps all three tables with the same time...
        UserRole::query()
            .filter(UserRole::user_id.eq(user) & UserRole::deleted_at.eq(deleted_at))
            .update()
            .deleted_at(None::<Timestamp>)
            .await?;

        for mut place in EventRoster::query()
            .filter(EventRoster::user_id.eq(user) & EventRoster::deleted_at.eq(deleted_at))
            .get()
            .await?
        {
            if roster_restores::obstacle(&place).await?.is_none() {
                update!(place {
                    deleted_at: None::<Timestamp>
                })
                .await?;
            }
        }

        Ok(())
    })
    .await?;

    Ok(NoContent)
}
