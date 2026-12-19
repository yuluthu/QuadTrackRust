use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use super::event_rosters::signed_up_club;
use crate::models::{ClubUser, EventRoster, User};

/// Puts a player back in a roster place they were taken out of.
pub async fn store(Authenticated(me): Authenticated<User>, Params(roster): Params<i64>) -> laravel::Result<NoContent> {
    laravel::abort_unless(me.is_admin().await?, 403)?;

    let mut place = EventRoster::query()
        .filter(EventRoster::id.eq(roster) & EventRoster::deleted_at.is_not_null())
        .first()
        .await?
        .or_abort(404)?;

    if let Some(obstacle) = obstacle(&place).await? {
        invalid!(restore => obstacle);
    }

    update!(place {
        deleted_at: None::<Timestamp>
    })
    .await?;

    Ok(NoContent)
}

/// Why a hidden roster place can't come back as it was, if it can't: the same rules as joining a roster.
pub(super) async fn obstacle(place: &EventRoster) -> laravel::Result<Option<String>> {
    if User::find_active(place.user_id).await?.is_none() {
        return Ok(Some("That player has been deleted, so restore them first.".into()));
    }

    let Some(club) = signed_up_club(place.event_id, place.team_id).await? else {
        return Ok(Some("That team is no longer at the event.".into()));
    };

    let in_club = ClubUser::query()
        .filter(ClubUser::club_id.eq(club) & ClubUser::user_id.eq(place.user_id))
        .exists()
        .await?;

    if !in_club {
        return Ok(Some("That player has left the team's club.".into()));
    }

    let current = || EventRoster::event_id.eq(place.event_id) & EventRoster::deleted_at.is_null();

    if EventRoster::query()
        .filter(current() & EventRoster::user_id.eq(place.user_id))
        .exists()
        .await?
    {
        return Ok(Some("That player is already on a roster for this event.".into()));
    }

    if let Some(number) = place.shirt_number
        && EventRoster::query()
            .filter(current() & EventRoster::team_id.eq(place.team_id) & EventRoster::shirt_number.eq(number))
            .exists()
            .await?
    {
        return Ok(Some(format!("Someone else on the team now has number {number}.")));
    }

    Ok(None)
}
