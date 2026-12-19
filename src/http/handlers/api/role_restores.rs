use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::models::{ClubUser, User, UserRole};

/// Gives back a role that was taken away.
pub async fn store(Authenticated(me): Authenticated<User>, Params(role): Params<i64>) -> laravel::Result<NoContent> {
    laravel::abort_unless(me.is_admin().await?, 403)?;

    let mut record = UserRole::query()
        .filter(UserRole::id.eq(role) & UserRole::deleted_at.is_not_null())
        .first()
        .await?
        .or_abort(404)?;

    let Some(user) = User::find_active(record.user_id).await? else {
        invalid!(restore => "That user has been deleted, so restore them first.");
    };

    if user.has_role(record.role_id, record.club_id, record.event_id).await? {
        invalid!(restore => "They already have that role again.");
    }

    if let Some(club) = record.club_id
        && !ClubUser::query()
            .filter(ClubUser::club_id.eq(club) & ClubUser::user_id.eq(user.id))
            .exists()
            .await?
    {
        invalid!(restore => "They have left that club.");
    }

    update!(record {
        deleted_at: None::<Timestamp>
    })
    .await?;

    Ok(NoContent)
}
