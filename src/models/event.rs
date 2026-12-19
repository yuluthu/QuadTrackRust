use std::collections::HashMap;

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

#[model]
pub struct Event {
    pub id: i64,
    pub name: String,
    pub logo: Option<String>,
    pub event_type: i32,
    pub date_start: Date,
    pub date_end: Date,
    #[default]
    pub pitches: i32,
    #[default]
    pub timeouts: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Event {
    pub async fn latest_first() -> laravel::Result<Vec<Self>> {
        Self::query()
            .order_by(Self::date_start.desc())
            .order_by(Self::name)
            .get()
            .await
    }
}

/// A team signed up to an event.
#[model]
pub struct EventTeam {
    pub id: i64,
    pub event_id: i64,
    pub team_id: i64,
    #[default]
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl EventTeam {
    /// The teams signed up to the event by name, with their clubs. Deleted teams too, as finished events keep them.
    pub async fn signed_up(event: i64) -> laravel::Result<Vec<SignedUpTeam>> {
        db::query!(
            "SELECT teams.id, teams.name, teams.club_id, clubs.name AS club_name, clubs.logo AS club_logo,
                event_teams.active
            FROM event_teams
            JOIN teams ON teams.id = event_teams.team_id
            LEFT JOIN clubs ON clubs.id = teams.club_id
            WHERE event_teams.event_id = {event}
            ORDER BY teams.name"
        )
        .select_as()
        .await
    }

    /// The club of a team signed up to the event, if it is.
    pub async fn club_of(event: i64, team: i64) -> laravel::Result<Option<i64>> {
        db::query!(
            "SELECT teams.club_id FROM event_teams
            JOIN teams ON teams.id = event_teams.team_id
            WHERE event_teams.event_id = {event} AND teams.id = {team}
            LIMIT 1"
        )
        .select_one_as()
        .await
    }
}

#[derive(db::FromRow)]
pub struct SignedUpTeam {
    pub id: i64,
    pub name: String,
    pub club_id: i64,
    pub club_name: Option<String>,
    pub club_logo: Option<String>,
    pub active: bool,
}

/// A player on a team's roster for an event; a player is on one roster per event.
#[model]
pub struct EventRoster {
    pub id: i64,
    pub event_id: i64,
    pub team_id: i64,
    pub user_id: i64,
    pub shirt_number: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    // Set when the player is taken off the roster, which hides the row...
    pub deleted_at: Option<Timestamp>,
}

impl EventRoster {
    /// Everyone on a roster at the event, by name.
    pub async fn players(event: i64) -> laravel::Result<Vec<RosteredPlayer>> {
        db::query!(
            "SELECT users.id, users.name, event_rosters.team_id, event_rosters.shirt_number FROM event_rosters
            JOIN users ON users.id = event_rosters.user_id
            WHERE event_rosters.event_id = {event} AND event_rosters.deleted_at IS NULL
            ORDER BY users.name"
        )
        .select_as()
        .await
    }

    /// Each player's team name at the event.
    pub async fn team_names(event: i64) -> laravel::Result<HashMap<i64, String>> {
        Ok(db::query!(
            "SELECT event_rosters.user_id, teams.name FROM event_rosters
            JOIN teams ON teams.id = event_rosters.team_id
            WHERE event_rosters.event_id = {event} AND event_rosters.deleted_at IS NULL"
        )
        .select_as::<(i64, String)>()
        .await?
        .into_iter()
        .collect())
    }

    /// The roster places of these teams at the event.
    pub async fn of_teams(event: i64, teams: &[i64]) -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::event_id.eq(event) & Self::team_id.is_in(teams) & Self::deleted_at.is_null())
            .get()
            .await
    }

    /// The user's roster places at these events.
    pub async fn of_user(user: i64, events: &[i64]) -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::user_id.eq(user) & Self::event_id.is_in(events) & Self::deleted_at.is_null())
            .get()
            .await
    }

    /// The user's place on the team's roster at the event.
    pub async fn place(event: i64, team: i64, user: i64) -> laravel::Result<Option<Self>> {
        Self::query()
            .filter(
                Self::event_id.eq(event) & Self::team_id.eq(team) & Self::user_id.eq(user) & Self::deleted_at.is_null(),
            )
            .first()
            .await
    }

    /// The place on the team's roster at the event with that shirt number.
    pub async fn wearing(event: i64, team: i64, shirt_number: i32) -> laravel::Result<Option<Self>> {
        Self::query()
            .filter(
                Self::event_id.eq(event)
                    & Self::team_id.eq(team)
                    & Self::shirt_number.eq(shirt_number)
                    & Self::deleted_at.is_null(),
            )
            .first()
            .await
    }

    /// Roster places lost by people who are still here, latest first.
    pub async fn deleted() -> laravel::Result<Vec<DeletedPlace>> {
        db::query!(
            "SELECT event_rosters.id, users.name, teams.name AS team_name, events.name AS event_name,
                event_rosters.shirt_number, event_rosters.deleted_at
            FROM event_rosters
            JOIN users ON users.id = event_rosters.user_id
            LEFT JOIN teams ON teams.id = event_rosters.team_id
            LEFT JOIN events ON events.id = event_rosters.event_id
            WHERE event_rosters.deleted_at IS NOT NULL AND users.deleted_at IS NULL
            ORDER BY event_rosters.deleted_at DESC, event_rosters.id DESC"
        )
        .select_as()
        .await
    }
}

#[derive(Serialize, db::FromRow)]
pub struct RosteredPlayer {
    pub id: i64,
    pub name: String,
    pub team_id: i64,
    pub shirt_number: Option<i32>,
}

#[derive(Serialize, db::FromRow)]
pub struct DeletedPlace {
    id: i64,
    name: String,
    team_name: Option<String>,
    event_name: Option<String>,
    shirt_number: Option<i32>,
    deleted_at: Timestamp,
}
