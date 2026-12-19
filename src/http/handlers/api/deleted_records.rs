use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::User;

/// Hidden users, teams, roster places and roles for site admins to restore, latest first. A deleted user's own places and
/// roles are left out: they come back with the user.
pub async fn index(Authenticated(me): Authenticated<User>) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(me.is_admin().await?, 403)?;

    let users = db::query!(
        "SELECT users.id, users.name, clubs.name, users.deleted_at FROM users
        LEFT JOIN club_user ON club_user.user_id = users.id
        LEFT JOIN clubs ON clubs.id = club_user.club_id
        WHERE users.deleted_at IS NOT NULL
        ORDER BY users.deleted_at DESC, users.id DESC"
    )
    .select_as::<(i64, String, Option<String>, Timestamp)>()
    .await?;

    let teams = db::query!(
        "SELECT teams.id, teams.name, clubs.name, teams.deleted_at FROM teams
        LEFT JOIN clubs ON clubs.id = teams.club_id
        WHERE teams.deleted_at IS NOT NULL
        ORDER BY teams.deleted_at DESC, teams.id DESC"
    )
    .select_as::<(i64, String, Option<String>, Timestamp)>()
    .await?;

    let rosters = db::query!(
        "SELECT event_rosters.id, users.name, teams.name, events.name, event_rosters.shirt_number,
            event_rosters.deleted_at
        FROM event_rosters
        JOIN users ON users.id = event_rosters.user_id
        LEFT JOIN teams ON teams.id = event_rosters.team_id
        LEFT JOIN events ON events.id = event_rosters.event_id
        WHERE event_rosters.deleted_at IS NOT NULL AND users.deleted_at IS NULL
        ORDER BY event_rosters.deleted_at DESC, event_rosters.id DESC"
    )
    .select_as::<(i64, String, Option<String>, Option<String>, Option<i32>, Timestamp)>()
    .await?;

    let roles = db::query!(
        "SELECT user_roles.id, users.name, roles.name, COALESCE(clubs.name, events.name), user_roles.deleted_at
        FROM user_roles
        JOIN users ON users.id = user_roles.user_id
        JOIN roles ON roles.id = user_roles.role_id
        LEFT JOIN clubs ON clubs.id = user_roles.club_id
        LEFT JOIN events ON events.id = user_roles.event_id
        WHERE user_roles.deleted_at IS NOT NULL AND users.deleted_at IS NULL
        ORDER BY user_roles.deleted_at DESC, user_roles.id DESC"
    )
    .select_as::<(i64, String, String, Option<String>, Timestamp)>()
    .await?;

    Ok(Json(json!({
        "users": users.into_iter().map(|(id, name, club_name, deleted_at)| json!({
            "id": id, "name": name, "club_name": club_name, "deleted_at": deleted_at,
        })).collect::<Vec<_>>(),
        "teams": teams.into_iter().map(|(id, name, club_name, deleted_at)| json!({
            "id": id, "name": name, "club_name": club_name, "deleted_at": deleted_at,
        })).collect::<Vec<_>>(),
        "rosters": rosters.into_iter().map(|(id, name, team_name, event_name, shirt_number, deleted_at)| json!({
            "id": id, "name": name, "team_name": team_name, "event_name": event_name,
            "shirt_number": shirt_number, "deleted_at": deleted_at,
        })).collect::<Vec<_>>(),
        // The scope is the club or event the role was for; null means everywhere...
        "roles": roles.into_iter().map(|(id, name, role, scope, deleted_at)| json!({
            "id": id, "name": name, "role": role, "scope": scope, "deleted_at": deleted_at,
        })).collect::<Vec<_>>(),
    })))
}
