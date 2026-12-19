use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{EventRoster, Team, User, UserRole};

/// Hidden users, teams, roster places and roles for site admins to restore, latest first. A deleted user's own places
/// and roles are left out: they come back with the user.
pub async fn index(Authenticated(me): Authenticated<User>) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(me.is_admin().await?, 403)?;

    Ok(Json(json!({
        "users": User::deleted().await?,
        "teams": Team::deleted().await?,
        "rosters": EventRoster::deleted().await?,
        "roles": UserRole::deleted().await?,
    })))
}
