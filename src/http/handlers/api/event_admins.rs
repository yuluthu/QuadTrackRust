use std::collections::HashMap;

use laravel::db;
use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{Event, Role, User, UserRole};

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
    let role = Role::EVENT_ADMIN;

    Ok(db::query!(
        "SELECT users.id, users.name, teams.name FROM user_roles
        JOIN users ON users.id = user_roles.user_id
        LEFT JOIN event_rosters ON event_rosters.user_id = user_roles.user_id AND event_rosters.event_id = {event}
            AND event_rosters.deleted_at IS NULL
        LEFT JOIN teams ON teams.id = event_rosters.team_id
        WHERE user_roles.role_id = {role} AND user_roles.event_id = {event} AND user_roles.deleted_at IS NULL
        ORDER BY users.name"
    )
    .select_as::<(i64, String, Option<String>)>()
    .await?
    .into_iter()
    .map(|(id, name, team)| json!({ "id": id, "name": name, "team": team, "global_role": global.get(&id) }))
    .collect())
}

/// Everyone who could be made an admin of this event, the likeliest first: on its rosters, then admins of other events.
pub(super) async fn choices(event: i64) -> laravel::Result<Vec<Value>> {
    let role = Role::EVENT_ADMIN;

    // A player is on one team's roster per event...
    let team_of: HashMap<i64, String> = db::query!(
        "SELECT event_rosters.user_id, teams.name FROM event_rosters
        JOIN teams ON teams.id = event_rosters.team_id
        WHERE event_rosters.event_id = {event} AND event_rosters.deleted_at IS NULL"
    )
    .select_as::<(i64, String)>()
    .await?
    .into_iter()
    .collect();

    let past_admins: Vec<i64> = db::query!(
        "SELECT user_id FROM user_roles
        WHERE role_id = {role} AND event_id IS NOT NULL AND event_id <> {event} AND deleted_at IS NULL"
    )
    .select_as::<i64>()
    .await?;

    // A user belongs to one club at most...
    let club_of: HashMap<i64, String> =
        db::query!("SELECT club_user.user_id, clubs.name FROM club_user JOIN clubs ON clubs.id = club_user.club_id")
            .select_as::<(i64, String)>()
            .await?
            .into_iter()
            .collect();

    let global = global_roles().await?;

    let mut people = db::query!(
        "SELECT id, name FROM users
        WHERE deleted_at IS NULL
            AND id NOT IN (SELECT user_id FROM user_roles WHERE role_id = {role} AND event_id = {event} AND deleted_at IS NULL)
        ORDER BY name"
    )
    .select_as::<(i64, String)>()
    .await?;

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
                "club": club_of.get(&id),
                "past_admin": past_admins.contains(&id),
                "global_role": global.get(&id),
            })
        })
        .collect())
}

/// A label for each user who runs every event; site admin wins over global event admin.
async fn global_roles() -> laravel::Result<HashMap<i64, &'static str>> {
    let (site_admin, event_admin) = (Role::SITE_ADMIN, Role::EVENT_ADMIN);

    // Site admin rows come last, so they overwrite...
    Ok(db::query!(
        "SELECT user_id, role_id FROM user_roles
        WHERE role_id IN ({site_admin}, {event_admin}) AND club_id IS NULL AND event_id IS NULL AND deleted_at IS NULL
        ORDER BY role_id DESC"
    )
    .select_as::<(i64, i64)>()
    .await?
    .into_iter()
    .map(|(user, role)| {
        (
            user,
            if role == site_admin {
                "Site admin"
            } else {
                "Global event admin"
            },
        )
    })
    .collect())
}
