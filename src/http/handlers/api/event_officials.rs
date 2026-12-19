use std::collections::HashMap;

use laravel::db;
use laravel::prelude::*;
use serde_json::{Value, json};

use super::game_officials::{clubs_of, teams_at, tests_of};
use crate::models::{Event, User};

/// Everyone who could officiate at an event, for its admins to plan with.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Params(event): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Event::find(event).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_events(Some(event)).await?, 403)?;

    let tests_of = tests_of().await?;
    let (team_of, club_of) = (teams_at(event).await?, clubs_of().await?);

    let scheduled: HashMap<i64, i64> = db::query!(
        "SELECT game_officials.user_id, COUNT(*) FROM game_officials
        JOIN games ON games.id = game_officials.game_id
        WHERE games.event_id = {event}
        GROUP BY game_officials.user_id"
    )
    .select_as::<(i64, i64)>()
    .await?
    .into_iter()
    .collect();

    let tests = db::query!("SELECT id, name FROM referee_tests ORDER BY id")
        .select_as::<(i64, String)>()
        .await?;
    let people = db::query!("SELECT id, name FROM users WHERE deleted_at IS NULL ORDER BY name")
        .select_as::<(i64, String)>()
        .await?;

    Ok(Json(json!({
        "tests": tests.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
        "people": people.into_iter().map(|(id, name)| json!({
            "id": id,
            "name": name,
            "team": team_of.get(&id),
            "club": club_of.get(&id),
            "tests": tests_of.get(&id).cloned().unwrap_or_default(),
            "scheduled": scheduled.get(&id).copied().unwrap_or(0),
        })).collect::<Vec<_>>(),
    })))
}
