use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Club, ClubUser, Role, User, UserRole};

/// Site admins make one of a club's players an admin of that club.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((club, member)): Params<(i64, i64)>,
) -> laravel::Result<NoContent> {
    Club::find(club).await?.or_abort(404)?;
    laravel::abort_unless(user.is_admin().await?, 403)?;

    User::find_active(member).await?.or_abort(404)?;

    let in_club = ClubUser::query()
        .filter(ClubUser::club_id.eq(club) & ClubUser::user_id.eq(member))
        .exists()
        .await?;

    if !in_club {
        invalid!(user_id => "Choose a player from this club.");
    }

    let held = UserRole::query()
        .filter(
            UserRole::role_id.eq(Role::CLUB_ADMIN)
                & UserRole::club_id.eq(club)
                & UserRole::user_id.eq(member)
                & UserRole::deleted_at.is_null(),
        )
        .exists()
        .await?;

    if !held {
        create!(UserRole {
            user_id: member,
            role_id: Role::CLUB_ADMIN,
            club_id: club
        })
        .await?;
    }

    Ok(NoContent)
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((club, member)): Params<(i64, i64)>,
) -> laravel::Result<NoContent> {
    laravel::abort_unless(user.is_admin().await?, 403)?;

    if member == user.id {
        invalid!(user_id => "You cannot remove yourself as a club admin.");
    }

    let removed = UserRole::query()
        .filter(
            UserRole::role_id.eq(Role::CLUB_ADMIN)
                & UserRole::club_id.eq(club)
                & UserRole::user_id.eq(member)
                & UserRole::deleted_at.is_null(),
        )
        .update()
        .deleted_at(laravel::now().timestamp())
        .await?;
    laravel::abort_unless(removed > 0, 404)?;

    Ok(NoContent)
}
