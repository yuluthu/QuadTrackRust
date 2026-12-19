use std::collections::HashMap;

use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::models::{Club, Event, Game, Role, Team, User, UserRole};

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(user.is_admin().await?, 403)?;

    let club_admin = Role::CLUB_ADMIN;
    let mut admin_names: HashMap<i64, Vec<String>> = HashMap::new();

    for (club, name) in db::query!(
        "SELECT user_roles.club_id, users.name FROM user_roles
        JOIN users ON users.id = user_roles.user_id
        WHERE user_roles.role_id = {club_admin} AND user_roles.club_id IS NOT NULL AND user_roles.deleted_at IS NULL
        ORDER BY users.name"
    )
    .select_as::<(i64, String)>()
    .await?
    {
        admin_names.entry(club).or_default().push(name);
    }

    let clubs = db::query!("SELECT id, name FROM clubs ORDER BY name")
        .select_as::<(i64, String)>()
        .await?;
    let events = db::query!("SELECT id, name, date_start, date_end FROM events ORDER BY date_start DESC, name")
        .select_as::<(i64, String, Date, Date)>()
        .await?;

    Ok(Json(json!({
        "counts": {
            "users": User::query().filter(User::deleted_at.is_null()).count().await?,
            "clubs": Club::query().count().await?,
            "teams": Team::query().filter(Team::deleted_at.is_null()).count().await?,
            "events": Event::query().count().await?,
            "games": Game::query().count().await?,
        },
        "users": people(None).await?,
        "clubs": clubs.into_iter().map(|(id, name)| json!({
            "id": id, "name": name, "admin_names": admin_names.remove(&id).unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "events": events.into_iter().map(|(id, name, date_start, date_end)| json!({
            "id": id, "name": name, "date_start": date_start, "date_end": date_end,
        })).collect::<Vec<_>>(),
    })))
}

/// Everyone, or just `id`, with their site-wide roles and club.
pub(super) async fn people(id: Option<i64>) -> laravel::Result<Vec<Value>> {
    let mut global: HashMap<i64, Vec<i64>> = HashMap::new();

    for role in UserRole::query()
        .filter(UserRole::club_id.is_null() & UserRole::event_id.is_null() & UserRole::deleted_at.is_null())
        .get()
        .await?
    {
        global.entry(role.user_id).or_default().push(role.role_id);
    }

    let holds = |user: i64, role: i64| global.get(&user).is_some_and(|roles| roles.contains(&role));

    Ok(db::query!(
        "SELECT users.id, users.name, clubs.name FROM users
        LEFT JOIN club_user ON club_user.user_id = users.id
        LEFT JOIN clubs ON clubs.id = club_user.club_id
        WHERE users.deleted_at IS NULL AND ({id} IS NULL OR users.id = {id})
        ORDER BY users.name"
    )
    .select_as::<(i64, String, Option<String>)>()
    .await?
    .into_iter()
    .map(|(user, name, club_name)| {
        json!({
            "id": user,
            "name": name,
            "is_admin": holds(user, Role::SITE_ADMIN),
            "is_event_admin": holds(user, Role::EVENT_ADMIN),
            "club_name": club_name,
        })
    })
    .collect())
}

pub(super) async fn person(id: i64) -> laravel::Result<Value> {
    people(Some(id)).await?.into_iter().next().or_abort(404)
}
