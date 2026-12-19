use std::collections::HashMap;

use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{ClubUser, Event, EventRoster, Role, User, UserRole};

#[laravel::input]
#[validate(authenticated)]
pub struct NewEventAdmin {
    #[validate(required, exists(User::id, filter = User::deleted_at.is_null()))]
    user_id: i64,
}

/// Site admins and global event admins make someone an admin of this event only.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(event): Params<i64>,
    Valid(input): Valid<NewEventAdmin>,
) -> laravel::Result<NoContent> {
    Event::find(event).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_events(None).await?, 403)?;

    let held = UserRole::query()
        .filter(
            UserRole::user_id.eq(input.user_id)
                & UserRole::role_id.eq(Role::EVENT_ADMIN)
                & UserRole::club_id.is_null()
                & UserRole::event_id.eq(event)
                & UserRole::deleted_at.is_null(),
        )
        .exists()
        .await?;

    if !held {
        create!(UserRole {
            user_id: input.user_id,
            role_id: Role::EVENT_ADMIN,
            event_id: event
        })
        .await?;
    }

    Ok(NoContent)
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((event, admin)): Params<(i64, i64)>,
) -> laravel::Result<NoContent> {
    laravel::abort_unless(user.can_manage_events(None).await?, 403)?;

    if admin == user.id {
        invalid!(user_id => "You cannot remove yourself as an event admin.");
    }

    let removed = UserRole::query()
        .filter(
            UserRole::role_id.eq(Role::EVENT_ADMIN)
                & UserRole::event_id.eq(event)
                & UserRole::user_id.eq(admin)
                & UserRole::deleted_at.is_null(),
        )
        .update()
        .deleted_at(laravel::now().timestamp())
        .await?;
    laravel::abort_unless(removed > 0, 404)?;

    Ok(NoContent)
}

/// Admins of this event only, not the global event admins, with their team here if they're on a roster.
pub(super) async fn admins_for(event: i64) -> laravel::Result<Vec<Value>> {
    let global = global_roles().await?;

    Ok(UserRole::event_admins(event)
        .await?
        .into_iter()
        .map(|(id, name, team)| json!({ "id": id, "name": name, "team": team, "global_role": global.get(&id) }))
        .collect())
}

/// Everyone who could be made an admin of this event, the likeliest first: on its rosters, then admins of other events.
pub(super) async fn choices(event: i64) -> laravel::Result<Vec<Value>> {
    let team_of = EventRoster::team_names(event).await?;
    let club_of = ClubUser::clubs_by_user().await?;
    let global = global_roles().await?;

    let (here, elsewhere): (Vec<_>, Vec<_>) = UserRole::single_event_roles()
        .await?
        .into_iter()
        .partition(|role| role.event_id == Some(event));
    let admins: Vec<i64> = here.into_iter().map(|role| role.user_id).collect();
    let past_admins: Vec<i64> = elsewhere.into_iter().map(|role| role.user_id).collect();

    let mut people = User::names().await?;
    people.retain(|(id, _)| !admins.contains(id));

    let rank = |id: &i64| {
        if team_of.contains_key(id) {
            0
        } else if past_admins.contains(id) {
            1
        } else {
            2
        }
    };
    // Stable, so names stay in order within each group...
    people.sort_by_key(|(id, _)| rank(id));

    Ok(people
        .into_iter()
        .map(|(id, name)| {
            json!({
                "id": id,
                "name": name,
                "team": team_of.get(&id),
                "club": club_of.get(&id).map(|(_, club)| club),
                "past_admin": past_admins.contains(&id),
                "global_role": global.get(&id),
            })
        })
        .collect())
}

/// A label for each user who runs every event; site admin wins over global event admin.
async fn global_roles() -> laravel::Result<HashMap<i64, &'static str>> {
    // Site admin rows come last, so they overwrite...
    Ok(UserRole::global_event_roles()
        .await?
        .into_iter()
        .map(|role| {
            (
                role.user_id,
                if role.role_id == Role::SITE_ADMIN {
                    "Site admin"
                } else {
                    "Global event admin"
                },
            )
        })
        .collect())
}
