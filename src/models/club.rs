use std::collections::HashMap;

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Serialize;

#[model]
pub struct Club {
    pub id: i64,
    pub name: String,
    pub logo: Option<String>,
    pub club_type: i32,
    pub location: Option<String>,
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Club {
    pub async fn by_name() -> laravel::Result<Vec<Self>> {
        Self::query().order_by(Self::name).get().await
    }

    /// Every club by name, with how many teams and players it has.
    pub async fn with_counts() -> laravel::Result<Vec<ClubCounts>> {
        db::query!(
            "SELECT clubs.id, clubs.name, clubs.logo, clubs.club_type, clubs.active,
                (SELECT COUNT(*) FROM teams WHERE teams.club_id = clubs.id AND teams.deleted_at IS NULL) AS teams_count,
                (SELECT COUNT(*) FROM club_user JOIN users ON users.id = club_user.user_id
                    WHERE club_user.club_id = clubs.id AND users.deleted_at IS NULL) AS players_count
            FROM clubs ORDER BY clubs.name"
        )
        .select_as()
        .await
    }
}

#[derive(db::FromRow)]
pub struct ClubCounts {
    pub id: i64,
    pub name: String,
    pub logo: Option<String>,
    pub club_type: i32,
    pub active: bool,
    pub teams_count: i64,
    pub players_count: i64,
}

/// A player's membership of a club; a player belongs to at most one.
#[model(table = "club_user")]
pub struct ClubUser {
    pub id: i64,
    pub club_id: i64,
    pub user_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl ClubUser {
    /// The players of these clubs by name: the club, then the player's id and name.
    pub async fn members_of(clubs: &[i64]) -> laravel::Result<Vec<(i64, i64, String)>> {
        if clubs.is_empty() {
            return Ok(vec![]);
        }

        db::query!(
            "SELECT club_user.club_id, users.id, users.name FROM club_user
            JOIN users ON users.id = club_user.user_id
            WHERE club_user.club_id IN ({...clubs}) AND users.deleted_at IS NULL
            ORDER BY users.name"
        )
        .select_as()
        .await
    }

    /// The id and name of each player's club.
    pub async fn clubs_by_user() -> laravel::Result<HashMap<i64, (i64, String)>> {
        Ok(db::query!(
            "SELECT club_user.user_id, clubs.id, clubs.name FROM club_user
            JOIN clubs ON clubs.id = club_user.club_id"
        )
        .select_as::<(i64, i64, String)>()
        .await?
        .into_iter()
        .map(|(user, id, name)| (user, (id, name)))
        .collect())
    }
}

#[model]
pub struct Team {
    pub id: i64,
    pub name: String,
    pub shorthand_name: Option<String>,
    pub club_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    // Set when the team is deleted, which hides it everywhere but the events it finished...
    pub deleted_at: Option<Timestamp>,
}

impl Team {
    /// The team, unless it's been deleted.
    pub async fn find_active(id: i64) -> laravel::Result<Option<Self>> {
        Self::query()
            .filter(Self::id.eq(id) & Self::deleted_at.is_null())
            .first()
            .await
    }

    pub async fn by_name() -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::deleted_at.is_null())
            .order_by(Self::name)
            .get()
            .await
    }

    /// The teams of these clubs, by name.
    pub async fn in_clubs(clubs: &[i64]) -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::club_id.is_in(clubs) & Self::deleted_at.is_null())
            .order_by(Self::name)
            .get()
            .await
    }

    /// Every team's id, name and club logo, by name. Deleted teams too, as games they played still show them.
    pub async fn with_club_logo() -> laravel::Result<Vec<(i64, String, Option<String>)>> {
        db::query!(
            "SELECT teams.id, teams.name, clubs.logo FROM teams
            LEFT JOIN clubs ON clubs.id = teams.club_id
            ORDER BY teams.name"
        )
        .select_as()
        .await
    }

    /// The id, name and club name of each team that isn't signed up to the event, by name.
    pub async fn not_signed_up(event: i64) -> laravel::Result<Vec<(i64, String, Option<String>)>> {
        db::query!(
            "SELECT teams.id, teams.name, clubs.name FROM teams
            LEFT JOIN clubs ON clubs.id = teams.club_id
            WHERE teams.deleted_at IS NULL
                AND teams.id NOT IN (SELECT team_id FROM event_teams WHERE event_id = {event})
            ORDER BY teams.name"
        )
        .select_as()
        .await
    }

    /// Deleted teams, latest first.
    pub async fn deleted() -> laravel::Result<Vec<DeletedTeam>> {
        db::query!(
            "SELECT teams.id, teams.name, clubs.name AS club_name, teams.deleted_at FROM teams
            LEFT JOIN clubs ON clubs.id = teams.club_id
            WHERE teams.deleted_at IS NOT NULL
            ORDER BY teams.deleted_at DESC, teams.id DESC"
        )
        .select_as()
        .await
    }
}

#[derive(Serialize, db::FromRow)]
pub struct DeletedTeam {
    id: i64,
    name: String,
    club_name: Option<String>,
    deleted_at: Timestamp,
}
