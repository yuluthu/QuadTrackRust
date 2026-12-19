use std::collections::HashMap;

use laravel::auth::Auth;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::{Event, EventRoster, Game, GameOfficial, Position, Team, UpcomingGame, User};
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

#[derive(Serialize)]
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
    let teams = Team::with_club_logo().await?;
    // A guest's own games are nobody's...
    let games = Game::upcoming(cutoff, roster.then(|| user.unwrap_or(0))).await?;

    let game_ids: Vec<i64> = games.iter().map(|game| game.id).collect();
    let goals = scores::for_games(&game_ids, None).await?;

    // In the order their first game comes up...
    let mut event_ids: Vec<i64> = Vec::new();
    for game in &games {
        if !event_ids.contains(&game.event_id) {
            event_ids.push(game.event_id);
        }
    }

    let names: HashMap<i64, String> = Event::find_many(event_ids.clone())
        .await?
        .into_iter()
        .map(|event| (event.id, event.name))
        .collect();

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
    games: &[UpcomingGame],
    user: i64,
    team_names: &HashMap<i64, String>,
) -> laravel::Result<HashMap<i64, String>> {
    if games.is_empty() {
        return Ok(HashMap::new());
    }

    let event_ids: Vec<i64> = games.iter().map(|game| game.event_id).collect();
    let game_ids: Vec<i64> = games.iter().map(|game| game.id).collect();

    let team_at: HashMap<i64, i64> = EventRoster::of_user(user, &event_ids)
        .await?
        .into_iter()
        .map(|place| (place.event_id, place.team_id))
        .collect();

    let positions: HashMap<i64, i32> = GameOfficial::of_games(&game_ids)
        .await?
        .into_iter()
        .filter(|official| official.user_id == user)
        .map(|official| (official.game_id, official.position))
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
