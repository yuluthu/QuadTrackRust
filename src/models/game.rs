use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::{Draft, Hooks, model};
use laravel::time::Timestamp;
use laravel::time::civil::DateTime;
use rand::Rng;

use crate::models::RefereeTest;

#[model(hooks)]
pub struct Game {
    pub id: i64,
    pub event_id: i64,
    pub team_a_id: i64,
    pub team_b_id: i64,
    pub start_time: DateTime,
    #[default]
    pub pitch: i32,
    pub started_at: Option<Timestamp>,
    #[default]
    pub clock_elapsed: i64,
    pub clock_started_ms: Option<i64>,
    #[default]
    pub clock_run_ms: i64,
    pub finished_at: Option<Timestamp>,
    pub timekeeper_code: String,
    pub timekeeper_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Game {
    /// Games starting within this many minutes of each other share a time slot.
    pub const CLASH_MINUTES: i64 = 50;

    pub fn new_timekeeper_code() -> String {
        // No 0/O or 1/I, so a code read off paper can't be misread...
        const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

        let mut rng = rand::rng();

        (0..6)
            .map(|_| LETTERS[rng.random_range(0..LETTERS.len())] as char)
            .collect()
    }

    /// What someone typed, as stored: spaces and dashes dropped, capitals.
    pub fn normalise_timekeeper_code(typed: &str) -> String {
        typed
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect::<String>()
            .to_uppercase()
    }

    pub async fn at_event(event: i64) -> laravel::Result<Vec<Self>> {
        Self::query().filter(Self::event_id.eq(event)).get().await
    }

    /// The highest pitch number in use at the event, if it has any games.
    pub async fn highest_pitch(event: i64) -> laravel::Result<Option<i32>> {
        Self::query().filter(Self::event_id.eq(event)).max(Self::pitch).await
    }

    /// The game, locked until the transaction ends.
    pub async fn lock(id: i64) -> laravel::Result<Option<Self>> {
        Self::query().filter(Self::id.eq(id)).lock_for_update().first().await
    }

    /// Games with their teams and clubs in start order, narrowed to an event, a game, or both.
    pub async fn listings(event: Option<i64>, game: Option<i64>) -> laravel::Result<Vec<GameListing>> {
        let flag_catch = GameEvent::FLAG_CATCH;

        db::query!(
            "SELECT games.id, games.start_time, games.pitch,
                games.started_at IS NOT NULL AS started, games.finished_at IS NOT NULL AS finished,
                games.clock_elapsed, games.clock_run_ms, games.clock_started_ms, games.timekeeper_code, games.timekeeper_id,
                team_a.id AS team_a_id, team_a.name AS team_a_name, club_a.name AS club_a_name, club_a.logo AS club_a_logo,
                team_a.shorthand_name AS team_a_shorthand,
                team_b.id AS team_b_id, team_b.name AS team_b_name, club_b.name AS club_b_name, club_b.logo AS club_b_logo,
                team_b.shorthand_name AS team_b_shorthand,
                (SELECT team_id FROM game_events
                    WHERE game_id = games.id AND type_id = {flag_catch} AND reverted = 0 ORDER BY id LIMIT 1) AS flag_catch_team_id
            FROM games
            JOIN teams AS team_a ON team_a.id = games.team_a_id
            JOIN teams AS team_b ON team_b.id = games.team_b_id
            LEFT JOIN clubs AS club_a ON club_a.id = team_a.club_id
            LEFT JOIN clubs AS club_b ON club_b.id = team_b.club_id
            WHERE ({event} IS NULL OR games.event_id = {event}) AND ({game} IS NULL OR games.id = {game})
            ORDER BY games.start_time, games.id"
        )
        .select_as()
        .await
    }

    /// The next games at any event starting from `from`, soonest first. With `user`, only those they play in (they're
    /// on a team's roster at that game's event) or are scheduled to officiate.
    pub async fn upcoming(from: DateTime, user: Option<i64>) -> laravel::Result<Vec<UpcomingGame>> {
        let flag_catch = GameEvent::FLAG_CATCH;

        db::query!(
            "SELECT games.id, games.event_id, games.team_a_id, games.team_b_id, games.start_time, games.pitch,
                games.started_at IS NOT NULL AS started, games.clock_elapsed, games.clock_run_ms, games.clock_started_ms,
                (SELECT team_id FROM game_events
                    WHERE game_id = games.id AND type_id = {flag_catch} AND reverted = 0 ORDER BY id LIMIT 1) AS flag_catch_team_id
            FROM games
            WHERE games.start_time >= {from}
                AND ({user} IS NULL
                    OR EXISTS (SELECT 1 FROM event_rosters
                        WHERE event_rosters.event_id = games.event_id AND event_rosters.user_id = {user}
                            AND event_rosters.team_id IN (games.team_a_id, games.team_b_id) AND event_rosters.deleted_at IS NULL)
                    OR EXISTS (SELECT 1 FROM game_officials
                        WHERE game_officials.game_id = games.id AND game_officials.user_id = {user}))
            ORDER BY games.start_time, games.id
            LIMIT 8"
        )
        .select_as()
        .await
    }

    /// The game with its teams, if it belongs to the event.
    pub async fn with_teams(event: i64, game: i64) -> laravel::Result<Option<GameWithTeams>> {
        db::query!(
            "SELECT games.id, games.event_id, games.start_time, games.pitch, games.team_a_id, games.team_b_id,
                team_a.name AS team_a_name, team_b.name AS team_b_name,
                team_a.club_id AS team_a_club_id, team_b.club_id AS team_b_club_id
            FROM games
            JOIN teams AS team_a ON team_a.id = games.team_a_id
            JOIN teams AS team_b ON team_b.id = games.team_b_id
            WHERE games.id = {game} AND games.event_id = {event}"
        )
        .select_one_as()
        .await
    }

    /// Games with their teams, at any event, starting between these times or at either of them.
    pub async fn starting_between(from: DateTime, to: DateTime) -> laravel::Result<Vec<GameWithTeams>> {
        db::query!(
            "SELECT games.id, games.event_id, games.start_time, games.pitch, games.team_a_id, games.team_b_id,
                team_a.name AS team_a_name, team_b.name AS team_b_name,
                team_a.club_id AS team_a_club_id, team_b.club_id AS team_b_club_id
            FROM games
            JOIN teams AS team_a ON team_a.id = games.team_a_id
            JOIN teams AS team_b ON team_b.id = games.team_b_id
            WHERE games.start_time BETWEEN {from} AND {to}"
        )
        .select_as()
        .await
    }
}

#[derive(db::FromRow)]
pub struct GameListing {
    pub id: i64,
    pub start_time: DateTime,
    pub pitch: i32,
    pub started: bool,
    pub finished: bool,
    pub clock_elapsed: i64,
    pub clock_run_ms: i64,
    pub clock_started_ms: Option<i64>,
    pub timekeeper_code: String,
    pub timekeeper_id: Option<i64>,
    pub team_a_id: i64,
    pub team_a_name: String,
    pub club_a_name: Option<String>,
    pub club_a_logo: Option<String>,
    pub team_a_shorthand: Option<String>,
    pub team_b_id: i64,
    pub team_b_name: String,
    pub club_b_name: Option<String>,
    pub club_b_logo: Option<String>,
    pub team_b_shorthand: Option<String>,
    pub flag_catch_team_id: Option<i64>,
}

#[derive(db::FromRow)]
pub struct UpcomingGame {
    pub id: i64,
    pub event_id: i64,
    pub team_a_id: i64,
    pub team_b_id: i64,
    pub start_time: DateTime,
    pub pitch: i32,
    pub started: bool,
    pub clock_elapsed: i64,
    pub clock_run_ms: i64,
    pub clock_started_ms: Option<i64>,
    pub flag_catch_team_id: Option<i64>,
}

#[derive(db::FromRow)]
pub struct GameWithTeams {
    pub id: i64,
    pub event_id: i64,
    pub start_time: DateTime,
    pub pitch: i32,
    pub team_a_id: i64,
    pub team_b_id: i64,
    pub team_a_name: String,
    pub team_b_name: String,
    pub team_a_club_id: i64,
    pub team_b_club_id: i64,
}

impl Hooks for Game {
    async fn creating(game: &mut Draft<Self>) -> laravel::Result<()> {
        if game.get(Game::timekeeper_code).is_none() {
            game.set(Game::timekeeper_code, Game::new_timekeeper_code());
        }

        Ok(())
    }
}

#[model]
pub struct GameEvent {
    pub id: i64,
    pub game_id: i64,
    pub team_id: i64,
    pub player_id: Option<i64>,
    pub shirt_number: Option<i32>,
    pub player_name: Option<String>,
    pub reason: Option<String>,
    pub type_id: i32,
    #[default]
    pub minute: i32,
    #[default]
    pub second: i32,
    #[default]
    pub run_second: i32,
    pub released_second: Option<i32>,
    #[default]
    pub reverted: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl GameEvent {
    pub const GOAL: i32 = 1;
    pub const YELLOW_CARD: i32 = 2;
    pub const RED_CARD: i32 = 3;
    pub const TIMEOUT: i32 = 4;
    pub const FLAG_CATCH: i32 = 5;
    pub const BLUE_CARD: i32 = 6;

    pub const CARDS: [i32; 3] = [Self::YELLOW_CARD, Self::RED_CARD, Self::BLUE_CARD];

    /// A game event that hasn't been removed, checked to belong to this event's game.
    pub async fn find_live(event: i64, game: i64, id: i64) -> laravel::Result<Option<Self>> {
        let game = Game::query()
            .filter(Game::id.eq(game) & Game::event_id.eq(event))
            .select_column(Game::id);

        Self::query()
            .filter(Self::id.eq(id) & Self::game_id.is_in(game) & Self::reverted.eq(false))
            .first()
            .await
    }

    /// The game's first flag catch that wasn't removed.
    pub async fn flag_catch(game: i64) -> laravel::Result<Option<Self>> {
        Self::query()
            .filter(Self::game_id.eq(game) & Self::type_id.eq(Self::FLAG_CATCH) & Self::reverted.eq(false))
            .order_by(Self::id)
            .first()
            .await
    }

    /// Each team's points in each of these games, from events that weren't removed: the game, the team, the points.
    /// With `up_to`, only events recorded up to and including that one count.
    pub async fn points(games: &[i64], up_to: Option<i64>) -> laravel::Result<Vec<(i64, i64, i64)>> {
        if games.is_empty() {
            return Ok(vec![]);
        }

        let (goal, flag_catch) = (Self::GOAL, Self::FLAG_CATCH);
        let up_to = up_to.unwrap_or(i64::MAX);

        db::query!(
            "SELECT game_id, team_id,
                CAST(SUM(CASE type_id WHEN {goal} THEN 1 WHEN {flag_catch} THEN 3 ELSE 0 END) AS SIGNED) AS points
            FROM game_events
            WHERE game_id IN ({...games}) AND type_id IN ({goal}, {flag_catch}) AND reverted = 0 AND id <= {up_to}
            GROUP BY game_id, team_id"
        )
        .select_as()
        .await
    }

    /// Goals and cards credited to a player in these games that weren't removed.
    pub async fn credited(games: &[i64]) -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(
                Self::game_id.is_in(games)
                    & Self::reverted.eq(false)
                    & Self::player_id.is_not_null()
                    & Self::type_id.is_in([Self::GOAL, Self::YELLOW_CARD, Self::RED_CARD, Self::BLUE_CARD]),
            )
            .order_by(Self::id)
            .get()
            .await
    }

    /// The game's events that weren't removed, or one event either way, in game-clock order with their names.
    pub async fn listings(game: Option<i64>, game_event: Option<i64>) -> laravel::Result<Vec<GameEventListing>> {
        db::query!(
            "SELECT game_events.id, game_events.type_id, game_events.team_id, teams.name AS team_name,
                game_events.player_id, users.name AS player_name, game_events.player_name AS entered_name,
                game_events.shirt_number, game_events.reason, game_events.released_second, game_events.run_second,
                game_events.minute, game_events.second, game_events.created_at
            FROM game_events
            JOIN teams ON teams.id = game_events.team_id
            LEFT JOIN users ON users.id = game_events.player_id AND users.deleted_at IS NULL
            WHERE ({game} IS NULL OR (game_events.game_id = {game} AND game_events.reverted = 0))
                AND ({game_event} IS NULL OR game_events.id = {game_event})
            ORDER BY game_events.minute, game_events.second, game_events.id"
        )
        .select_as()
        .await
    }
}

#[derive(db::FromRow)]
pub struct GameEventListing {
    pub id: i64,
    pub type_id: i32,
    pub team_id: i64,
    pub team_name: String,
    pub player_id: Option<i64>,
    pub player_name: Option<String>,
    pub entered_name: Option<String>,
    pub shirt_number: Option<i32>,
    pub reason: Option<String>,
    pub released_second: Option<i32>,
    pub run_second: i32,
    pub minute: i32,
    pub second: i32,
    pub created_at: Option<Timestamp>,
}

/// Someone scheduled to officiate a game, in one slot of a position.
#[model]
pub struct GameOfficial {
    pub id: i64,
    pub game_id: i64,
    pub user_id: i64,
    pub position: i32,
    pub slot: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl GameOfficial {
    /// Everyone scheduled to officiate any of these games.
    pub async fn of_games(games: &[i64]) -> laravel::Result<Vec<Self>> {
        Self::query().filter(Self::game_id.is_in(games)).get().await
    }

    /// Who is in each slot of the game: the position, the slot, and the person's id and name.
    pub async fn names(game: i64) -> laravel::Result<Vec<(i32, i32, i64, String)>> {
        db::query!(
            "SELECT game_officials.position, game_officials.slot, users.id, users.name FROM game_officials
            JOIN users ON users.id = game_officials.user_id
            WHERE game_officials.game_id = {game} AND users.deleted_at IS NULL"
        )
        .select_as()
        .await
    }

    /// How many games each official has at the event.
    pub async fn counts(event: i64) -> laravel::Result<HashMap<i64, i64>> {
        Ok(db::query!(
            "SELECT game_officials.user_id, COUNT(*) FROM game_officials
            JOIN games ON games.id = game_officials.game_id
            WHERE games.event_id = {event}
            GROUP BY game_officials.user_id"
        )
        .select_as::<(i64, i64)>()
        .await?
        .into_iter()
        .collect())
    }

    /// The users officiating another game at the event.
    pub async fn elsewhere(event: i64, game: i64) -> laravel::Result<HashSet<i64>> {
        let others = Game::query()
            .filter(Game::event_id.eq(event) & Game::id.ne(game))
            .select_column(Game::id);

        Ok(Self::query()
            .filter(Self::game_id.is_in(others))
            .pluck(Self::user_id)
            .await?
            .into_iter()
            .collect())
    }
}

/// An officials position: its label, how many people fill it, and the referee test they need.
pub struct Position {
    pub id: i32,
    pub label: &'static str,
    pub slots: i32,
    pub test: Option<i64>,
}

impl Position {
    pub const ALL: [Position; 6] = [
        Position {
            id: 1,
            label: "Head referee",
            slots: 1,
            test: Some(RefereeTest::HEAD_REFEREE),
        },
        Position {
            id: 2,
            label: "Flag referee",
            slots: 1,
            test: Some(RefereeTest::FLAG_REFEREE),
        },
        Position {
            id: 3,
            label: "Flag runner",
            slots: 1,
            test: Some(RefereeTest::FLAG_REFEREE),
        },
        Position {
            id: 4,
            label: "Assistant referee",
            slots: 3,
            test: Some(RefereeTest::ASSISTANT_REFEREE),
        },
        Position {
            id: 5,
            label: "Scorekeeper",
            slots: 2,
            test: None,
        },
        Position {
            id: 6,
            label: "Goal referee",
            slots: 2,
            test: None,
        },
    ];

    pub fn find(id: i32) -> Option<&'static Position> {
        Self::ALL.iter().find(|position| position.id == id)
    }
}
