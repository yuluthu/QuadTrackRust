use std::collections::HashMap;

use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Club, Event, Game, Role, Team, User, UserRole};

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(user.is_admin().await?, 403)?;

    let mut admin_names = UserRole::club_admin_names().await?;

    Ok(Json(json!({
        "counts": {
            "users": User::query().filter(User::deleted_at.is_null()).count().await?,
            "clubs": Club::query().count().await?,
            "teams": Team::query().filter(Team::deleted_at.is_null()).count().await?,
            "events": Event::query().count().await?,
            "games": Game::query().count().await?,
        },
        "users": people(None).await?,
        "clubs": Club::by_name().await?.into_iter().map(|club| json!({
            "id": club.id, "name": club.name, "admin_names": admin_names.remove(&club.id).unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "events": Event::latest_first().await?.into_iter().map(|event| json!({
            "id": event.id, "name": event.name, "date_start": event.date_start, "date_end": event.date_end,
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

    Ok(User::with_club_name(id)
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
