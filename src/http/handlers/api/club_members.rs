use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Club, ClubUser, Role, User, UserRole};

#[laravel::input]
#[validate(authenticated)]
pub struct NewMember {
    #[validate(
        required,
        exists(User::id, filter = User::deleted_at.is_null()),
        unique(ClubUser::user_id).message("That player is already associated with a club.")
    )]
    user_id: i64,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(club): Params<i64>,
    Valid(input): Valid<NewMember>,
) -> laravel::Result<NoContent> {
    Club::find(club).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_club(club).await?, 403)?;

    create!(ClubUser {
        club_id: club,
        user_id: input.user_id
    })
    .await?;

    Ok(NoContent)
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((club, member)): Params<(i64, i64)>,
) -> laravel::Result<NoContent> {
    Club::find(club).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_club(club).await?, 403)?;

    // Leaving the club would take their club admin role with it...
    if member == user.id && user.has_role(Role::CLUB_ADMIN, Some(club), None).await? {
        invalid!(user_id => "You cannot remove yourself from a club you are an admin of.");
    }

    let removed = ClubUser::query()
        .filter(ClubUser::club_id.eq(club) & ClubUser::user_id.eq(member))
        .delete()
        .await?;
    laravel::abort_unless(removed > 0, 404)?;

    UserRole::query()
        .filter(
            UserRole::role_id.eq(Role::CLUB_ADMIN)
                & UserRole::club_id.eq(club)
                & UserRole::user_id.eq(member)
                & UserRole::deleted_at.is_null(),
        )
        .update()
        .deleted_at(laravel::now().timestamp())
        .await?;

    Ok(NoContent)
}
