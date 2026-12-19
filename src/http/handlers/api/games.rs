use std::collections::HashMap;

use laravel::auth::Auth;
use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::SignedDuration;
use laravel::time::civil::DateTime;
use laravel::validation::{Rule, Rules, ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_events, game_events, route_id};
use crate::models::{Event, EventTeam, Game, GameEvent, User};
use crate::support::clock::Clock;
use crate::support::{logo, scores, venue};

#[laravel::input]
pub struct GameDetails {
    #[validate(required, different(team_b_id))]
    team_a_id: i64,
    #[validate(required, different(team_a_id))]
    team_b_id: i64,
    #[validate(required)]
    start_time: DateTime,
    #[validate(required, min_value(1))]
    pitch: i32,
}

impl ValidatesRequest for GameDetails {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let event = route_id(request, "event")?;
        Event::find(event).await?.or_abort(404)?;

        let user: Option<User> = request.user().await?;
        can_manage_events(user.as_ref(), Some(event)).await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let event = route_id(request, "event")?;
        let pitches = Event::find(event).await?.or_abort(404)?.pitches;
        let signed_up = || Rule::exists(EventTeam::team_id).filter(EventTeam::event_id.eq(event));

        Ok(rules
            .field("team_a_id", [signed_up()])
            .field("team_b_id", [signed_up()])
            .field(
                "pitch",
                [Rule::max_value(pitches).message("This event only has :max pitches.")],
            ))
    }
}

pub async fn show(auth: Auth<User>, Params((event, game)): Params<(i64, i64)>) -> laravel::Result<Json<Value>> {
    let record = game_row(Some(event), Some(game))
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;
    let event_record = Event::find(event).await?.or_abort(404)?;
    let user = auth.user().await?;
    let can_edit = can_timekeep(user.as_ref(), event, game).await?;
    let can_manage = can_manage_events(user.as_ref(), Some(event)).await?;

    let timekeeper = if can_manage {
        let name = match record.timekeeper_id {
            Some(id) => User::find_active(id).await?.map(|user| user.name),
            None => None,
        };

        json!({ "code": record.timekeeper_code, "name": name })
    } else {
        Value::Null
    };

    let players = if can_edit {
        let (team_a, team_b) = (record.team_a_id, record.team_b_id);

        db::query!(
            "SELECT users.id, users.name, event_rosters.team_id, event_rosters.shirt_number FROM event_rosters
            JOIN users ON users.id = event_rosters.user_id
            WHERE event_rosters.event_id = {event} AND event_rosters.team_id IN ({team_a}, {team_b})
                AND event_rosters.deleted_at IS NULL
            ORDER BY users.name"
        )
        .select_as::<(i64, String, i64, Option<i32>)>()
        .await?
        .into_iter()
        .map(|(id, name, team_id, shirt_number)| json!({ "id": id, "name": name, "team_id": team_id, "shirt_number": shirt_number }))
        .collect()
    } else {
        vec![]
    };

    Ok(Json(json!({
        "event": {
            "id": event,
            "name": event_record.name,
            "timeouts": event_record.timeouts,
        },
        "game": record.payload(&HashMap::new(), false),
        "targetScore": game_events::outcome(game).await?.target,
        "canEdit": can_edit,
        // The code box: only for a signed-in user while nobody holds the game...
        "canClaim": user.is_some() && !can_edit && record.timekeeper_id.is_none(),
        "timekeeper": timekeeper,
        "gameEvents": game_events::for_game(game).await?,
        "players": players,
    })))
}

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Params(event): Params<i64>,
    Valid(input): Valid<GameDetails>,
) -> laravel::Result<Created<Value>> {
    let record = Event::find(event).await?.or_abort(404)?;

    if !venue::is_today_or_later(record.date_end)? {
        invalid!(start_time => "That event has already ended.");
    }

    check_clash(event, None, &input).await?;

    let game = create!(Game {
        event_id: event,
        team_a_id: input.team_a_id,
        team_b_id: input.team_b_id,
        start_time: input.start_time,
        pitch: input.pitch,
    })
    .await?;

    Ok(Created(find(game.id).await?))
}

pub async fn update(
    Authenticated(_user): Authenticated<User>,
    Params((event, game)): Params<(i64, i64)>,
    Valid(input): Valid<GameDetails>,
) -> laravel::Result<Json<Value>> {
    let mut record = event_game(event, game).await?;

    if record.started_at.is_some() {
        invalid!(start_time => "This game has started, so it can no longer be edited.");
    }

    check_clash(event, Some(game), &input).await?;

    update!(record {
        team_a_id: input.team_a_id,
        team_b_id: input.team_b_id,
        start_time: input.start_time,
        pitch: input.pitch,
    })
    .await?;

    Ok(Json(find(game).await?))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((event, game)): Params<(i64, i64)>,
) -> laravel::Result<NoContent> {
    laravel::abort_unless(user.can_manage_events(Some(event)).await?, 403)?;

    let removed = Game::query()
        .filter(Game::id.eq(game) & Game::event_id.eq(event))
        .delete()
        .await?;
    laravel::abort_unless(removed > 0, 404)?;

    Ok(NoContent)
}

/// Another game on the same pitch strictly within the clash window, so games exactly that far apart can follow on.
async fn check_clash(event: i64, game: Option<i64>, input: &GameDetails) -> laravel::Result<()> {
    let window = Game::CLASH_MINUTES.minutes();
    let (from, to) = (
        input.start_time.checked_sub(window)?,
        input.start_time.checked_add(window)?,
    );
    let (pitch, game) = (input.pitch, game.unwrap_or(0));

    let taken = db::query!(
        "SELECT games.start_time, team_a.name, team_b.name FROM games
        JOIN teams AS team_a ON team_a.id = games.team_a_id
        JOIN teams AS team_b ON team_b.id = games.team_b_id
        WHERE games.event_id = {event} AND games.pitch = {pitch} AND games.id <> {game}
            AND games.start_time > {from} AND games.start_time < {to}
        LIMIT 1"
    )
    .select_one_as::<(DateTime, String, String)>()
    .await?;

    if let Some((start, team_a, team_b)) = taken {
        invalid!(pitch => format!("Pitch {pitch} already has {team_a} v {team_b} at {}.", start.strftime("%H:%M")));
    }

    Ok(())
}

/// The game, checked to belong to the event.
pub(super) async fn event_game(event: i64, game: i64) -> laravel::Result<Game> {
    Game::query()
        .filter(Game::id.eq(game) & Game::event_id.eq(event))
        .first()
        .await?
        .or_abort(404)
}

/// How long after its clock first starts a timekeeper who isn't an admin can still change the game.
const TIMEKEEPER_WINDOW: SignedDuration = SignedDuration::from_hours(2);

/// Admins can run any game; anyone else only the game whose code they entered, until
/// `TIMEKEEPER_WINDOW` after its clock first started, so a result can't be changed later.
pub(super) async fn can_timekeep(user: Option<&User>, event: i64, game: i64) -> laravel::Result<bool> {
    let Some(user) = user else {
        return Ok(false);
    };

    if user.can_manage_events(Some(event)).await? {
        return Ok(true);
    }

    Ok(Game::find(game).await?.is_some_and(|game| {
        game.timekeeper_id == Some(user.id)
            && game
                .started_at
                .is_none_or(|started| laravel::now().timestamp() < started + TIMEKEEPER_WINDOW)
    }))
}

/// Every game at the event in start order; `with_codes` (admins only) adds each timekeeper code.
pub(super) async fn for_event(event: i64, with_codes: bool) -> laravel::Result<Vec<Value>> {
    let games = game_row(Some(event), None).await?;
    let ids: Vec<i64> = games.iter().map(|game| game.id).collect();
    let mut points = scores::for_games(&ids, None).await?;

    Ok(games
        .iter()
        .map(|game| game.payload(&points.remove(&game.id).unwrap_or_default(), with_codes))
        .collect())
}

/// Only called from admin-only endpoints, so it includes the code.
async fn find(game: i64) -> laravel::Result<Value> {
    let record = game_row(None, Some(game)).await?.into_iter().next().or_abort(404)?;

    Ok(record.payload(&scores::for_game(game, None).await?, true))
}

#[derive(db::FromRow)]
pub(super) struct GameRow {
    id: i64,
    start_time: DateTime,
    pitch: i32,
    started: bool,
    finished: bool,
    clock_elapsed: i64,
    clock_run_ms: i64,
    clock_started_ms: Option<i64>,
    timekeeper_code: String,
    timekeeper_id: Option<i64>,
    team_a_id: i64,
    team_a_name: String,
    club_a_name: Option<String>,
    club_a_logo: Option<String>,
    team_a_shorthand: Option<String>,
    team_b_id: i64,
    team_b_name: String,
    club_b_name: Option<String>,
    club_b_logo: Option<String>,
    team_b_shorthand: Option<String>,
    flag_catch_team_id: Option<i64>,
}

impl GameRow {
    fn payload(&self, points: &HashMap<i64, i64>, with_code: bool) -> Value {
        let mut payload = json!({
            "id": self.id,
            "start_time": self.start_time.strftime("%Y-%m-%dT%H:%M").to_string(),
            "pitch": self.pitch,
            "started": self.started,
            "clock": Clock::of(self.clock_elapsed, self.clock_run_ms, self.clock_started_ms),
            "finished": self.finished,
            "team_a_score": points.get(&self.team_a_id).copied().unwrap_or(0),
            "team_b_score": points.get(&self.team_b_id).copied().unwrap_or(0),
            "flag_catch_team_id": self.flag_catch_team_id,
            "team_a": {
                "id": self.team_a_id,
                "name": self.team_a_name,
                "club_name": self.club_a_name,
                "club_logo": logo::url(self.club_a_logo.as_deref()),
                "shorthand_name": self.team_a_shorthand,
            },
            "team_b": {
                "id": self.team_b_id,
                "name": self.team_b_name,
                "club_name": self.club_b_name,
                "club_logo": logo::url(self.club_b_logo.as_deref()),
                "shorthand_name": self.team_b_shorthand,
            },
        });

        if with_code {
            payload["timekeeper_code"] = json!(self.timekeeper_code);
        }

        payload
    }
}

/// Games with their teams and clubs, narrowed to an event, a game, or both.
async fn game_row(event: Option<i64>, game: Option<i64>) -> laravel::Result<Vec<GameRow>> {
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
    .select_as::<GameRow>()
    .await
}
