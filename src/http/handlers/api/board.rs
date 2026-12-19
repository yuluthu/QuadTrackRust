use std::collections::HashMap;

use laravel::auth::Auth;
use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::DateTime;
use serde::Serialize;

use crate::models::{GameEvent, Position, User};
use crate::support::clock::Clock;
use crate::support::{logo, scores, venue};

#[laravel::query]
pub struct BoardFilters {
    #[default]
    roster: bool,
}

pub async fn show(auth: Auth<User>, Query(filters): Query<BoardFilters>) -> laravel::Result<Json<Board>> {
    let user = auth.id().await?;

    Ok(Json(payload(filters.roster, user).await))
}

/// The next games from every event, soonest first; the page groups them by event.
#[derive(Serialize)]
pub struct Board {
    events: Vec<BoardEvent>,
    polled_at: String,
    teams: Vec<BoardTeam>,
    fixtures: Vec<Fixture>,
}

#[derive(Serialize, db::FromRow)]
struct BoardEvent {
    id: i64,
    name: String,
}

#[derive(Serialize)]
struct BoardTeam {
    id: i64,
    name: String,
    logo: Option<String>,
}

#[derive(Serialize)]
struct Fixture {
    game_id: i64,
    event_id: i64,
    group: &'static str,
    team_a_id: i64,
    team_b_id: i64,
    team_a_score: i64,
    team_b_score: i64,
    flag_catch_team_id: Option<i64>,
    when: String,
    pitch: i32,
    live: bool,
    clock: Option<Clock>,
    role: Option<String>,
}

#[derive(db::FromRow)]
struct BoardGame {
    id: i64,
    event_id: i64,
    team_a_id: i64,
    team_b_id: i64,
    start_time: DateTime,
    pitch: i32,
    started: bool,
    clock_elapsed: i64,
    clock_run_ms: i64,
    clock_started_ms: Option<i64>,
    flag_catch_team_id: Option<i64>,
}

/// With `roster`, only the user's own games: their team plays (they're on its roster at
/// that game's event), or they're scheduled to officiate.
pub async fn payload(roster: bool, user: Option<i64>) -> Board {
    match build(roster, user).await {
        Ok(board) => board,
        Err(error) => {
            // The home page still renders, with an empty board, when the database is unreachable...
            laravel::report(error);

            Board {
                events: vec![],
                polled_at: polled_at(),
                teams: vec![],
                fixtures: vec![],
            }
        }
    }
}

async fn build(roster: bool, user: Option<i64>) -> laravel::Result<Board> {
    let now = venue::clock()?;
    let cutoff = now.checked_sub(3.hours())?;
    let user_id = user.unwrap_or(0);
    let flag_catch = GameEvent::FLAG_CATCH;

    // Deleted teams too: a game they played can still be on the board...
    let teams = db::query!(
        "SELECT teams.id, teams.name, clubs.logo FROM teams
        LEFT JOIN clubs ON clubs.id = teams.club_id
        ORDER BY teams.name"
    )
    .select_as::<(i64, String, Option<String>)>()
    .await?;

    let games = db::query!(
        "SELECT games.id, games.event_id, games.team_a_id, games.team_b_id, games.start_time, games.pitch,
            games.started_at IS NOT NULL AS started, games.clock_elapsed, games.clock_run_ms, games.clock_started_ms,
            (SELECT team_id FROM game_events
                WHERE game_id = games.id AND type_id = {flag_catch} AND reverted = 0 ORDER BY id LIMIT 1) AS flag_catch_team_id
        FROM games
        WHERE games.start_time >= {cutoff}
            AND (NOT {roster}
                OR EXISTS (SELECT 1 FROM event_rosters
                    WHERE event_rosters.event_id = games.event_id AND event_rosters.user_id = {user_id}
                        AND event_rosters.team_id IN (games.team_a_id, games.team_b_id) AND event_rosters.deleted_at IS NULL)
                OR EXISTS (SELECT 1 FROM game_officials
                    WHERE game_officials.game_id = games.id AND game_officials.user_id = {user_id}))
        ORDER BY games.start_time, games.id
        LIMIT 8"
    )
    .select_as::<BoardGame>()
    .await?;

    let game_ids: Vec<i64> = games.iter().map(|game| game.id).collect();
    let goals = scores::for_games(&game_ids, None).await?;

    // In the order their first game comes up...
    let mut event_ids: Vec<i64> = Vec::new();
    for game in &games {
        if !event_ids.contains(&game.event_id) {
            event_ids.push(game.event_id);
        }
    }

    let names: HashMap<i64, String> = if event_ids.is_empty() {
        HashMap::new()
    } else {
        db::query!("SELECT id, name FROM events WHERE id IN ({...event_ids})")
            .select_as::<BoardEvent>()
            .await?
            .into_iter()
            .map(|event| (event.id, event.name))
            .collect()
    };

    let team_names: HashMap<i64, String> = teams.iter().map(|(id, name, _)| (*id, name.clone())).collect();
    let roles = match user {
        Some(user) if roster => roles(&games, user, &team_names).await?,
        _ => HashMap::new(),
    };

    Ok(Board {
        events: event_ids
            .iter()
            .map(|id| BoardEvent {
                id: *id,
                name: names.get(id).cloned().unwrap_or_else(|| "Event".into()),
            })
            .collect(),
        polled_at: polled_at(),
        teams: teams
            .into_iter()
            .map(|(id, name, club_logo)| BoardTeam {
                id,
                name,
                logo: logo::url(club_logo.as_deref()),
            })
            .collect(),
        fixtures: games
            .iter()
            .map(|game| {
                let points = goals.get(&game.id);
                let score = |team: i64| points.and_then(|points| points.get(&team)).copied().unwrap_or(0);

                Fixture {
                    game_id: game.id,
                    event_id: game.event_id,
                    group: "Fixture",
                    team_a_id: game.team_a_id,
                    team_b_id: game.team_b_id,
                    team_a_score: score(game.team_a_id),
                    team_b_score: score(game.team_b_id),
                    flag_catch_team_id: game.flag_catch_team_id,
                    when: game.start_time.strftime("%a %-d %b · %H:%M").to_string(),
                    pitch: game.pitch,
                    live: game.start_time <= now,
                    clock: game
                        .started
                        .then(|| Clock::of(game.clock_elapsed, game.clock_run_ms, game.clock_started_ms)),
                    role: roles.get(&game.id).cloned(),
                }
            })
            .collect(),
    })
}

/// What the user does in each game: "Playing for Harriers", or their officials position.
async fn roles(
    games: &[BoardGame],
    user: i64,
    team_names: &HashMap<i64, String>,
) -> laravel::Result<HashMap<i64, String>> {
    if games.is_empty() {
        return Ok(HashMap::new());
    }

    let event_ids: Vec<i64> = games.iter().map(|game| game.event_id).collect();
    let game_ids: Vec<i64> = games.iter().map(|game| game.id).collect();

    let team_at: HashMap<i64, i64> = db::query!(
        "SELECT event_id, team_id FROM event_rosters
        WHERE user_id = {user} AND event_id IN ({...event_ids}) AND deleted_at IS NULL"
    )
    .select_as::<(i64, i64)>()
    .await?
    .into_iter()
    .collect();

    let positions: HashMap<i64, i32> = db::query!(
        "SELECT game_id, position FROM game_officials WHERE user_id = {user} AND game_id IN ({...game_ids})"
    )
    .select_as::<(i64, i32)>()
    .await?
    .into_iter()
    .collect();

    let mut roles = HashMap::new();

    for game in games {
        let mut parts = Vec::new();

        if let Some(team) = team_at.get(&game.event_id)
            && [game.team_a_id, game.team_b_id].contains(team)
        {
            parts.push(format!(
                "Playing for {}",
                team_names.get(team).map_or("", String::as_str)
            ));
        }

        if let Some(position) = positions.get(&game.id).and_then(|id| Position::find(*id)) {
            parts.push(position.label.to_owned());
        }

        if !parts.is_empty() {
            roles.insert(game.id, parts.join(" · "));
        }
    }

    Ok(roles)
}

fn polled_at() -> String {
    venue::now().map_or_else(
        |_| laravel::now().timestamp().to_string(),
        |now| now.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
    )
}
