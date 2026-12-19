pub mod admin;
pub mod admin_users;
pub mod board;
pub mod card_releases;
pub mod club_admins;
pub mod club_members;
pub mod clubs;
pub mod deleted_records;
pub mod event_admins;
pub mod event_logos;
pub mod event_officials;
pub mod event_rosters;
pub mod event_stats;
pub mod event_teams;
pub mod events;
pub mod game_clocks;
pub mod game_events;
pub mod game_officials;
pub mod games;
pub mod role_restores;
pub mod roster_restores;
pub mod team_restores;
pub mod teams;
pub mod timekeepers;
pub mod user_restores;
pub mod user_roles;

use crate::models::User;

async fn is_admin(user: Option<&User>) -> laravel::Result<bool> {
    match user {
        Some(user) => user.is_admin().await,
        None => Ok(false),
    }
}

async fn can_manage_events(user: Option<&User>, event: Option<i64>) -> laravel::Result<bool> {
    match user {
        Some(user) => user.can_manage_events(event).await,
        None => Ok(false),
    }
}

async fn can_manage_club(user: Option<&User>, club: i64) -> laravel::Result<bool> {
    match user {
        Some(user) => user.can_manage_club(club).await,
        None => Ok(false),
    }
}

/// A numeric route parameter, or a 404 when it's missing or not a number.
fn route_id(request: &laravel::prelude::Request, name: &str) -> laravel::Result<i64> {
    use laravel::prelude::*;

    request.route(name).and_then(|id| id.parse().ok()).or_abort(404)
}
