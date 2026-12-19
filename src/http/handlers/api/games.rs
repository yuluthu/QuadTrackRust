use std::collections::HashMap;

use laravel::auth::Auth;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::SignedDuration;
use laravel::time::civil::DateTime;
use laravel::validation::{Rule, Rules, ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_events, game_events, route_id};
use crate::models::{Event, EventRoster, EventTeam, Game, GameListing, User};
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
    let record = Game::listings(Some(event), Some(game))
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
        let mut players = EventRoster::players(event).await?;
        players.retain(|player| [record.team_a_id, record.team_b_id].contains(&player.team_id));

        players
    } else {
        vec![]
    };

    Ok(Json(json!({
        "event": {
            "id": event,
            "name": event_record.name,
            "timeouts": event_record.timeouts,
        },
        "game": payload(&record, &HashMap::new(), false),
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
    let taken = Game::starting_between(from, to).await?.into_iter().find(|other| {
        other.event_id == event
            && other.pitch == input.pitch
            && Some(other.id) != game
            && from < other.start_time
            && other.start_time < to
    });

    if let Some(other) = taken {
        invalid!(pitch => format!(
            "Pitch {} already has {} v {} at {}.",
            other.pitch,
            other.team_a_name,
            other.team_b_name,
            other.start_time.strftime("%H:%M")
        ));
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
    let games = Game::listings(Some(event), None).await?;
    let ids: Vec<i64> = games.iter().map(|game| game.id).collect();
    let mut points = scores::for_games(&ids, None).await?;

    Ok(games
        .iter()
        .map(|game| payload(game, &points.remove(&game.id).unwrap_or_default(), with_codes))
        .collect())
}

/// Only called from admin-only endpoints, so it includes the code.
async fn find(game: i64) -> laravel::Result<Value> {
    let record = Game::listings(None, Some(game))
        .await?
        .into_iter()
        .next()
        .or_abort(404)?;

    Ok(payload(&record, &scores::for_game(game, None).await?, true))
}

fn payload(game: &GameListing, points: &HashMap<i64, i64>, with_code: bool) -> Value {
    let mut payload = json!({
        "id": game.id,
        "start_time": game.start_time.strftime("%Y-%m-%dT%H:%M").to_string(),
        "pitch": game.pitch,
        "started": game.started,
        "clock": Clock::of(game.clock_elapsed, game.clock_run_ms, game.clock_started_ms),
        "finished": game.finished,
        "team_a_score": points.get(&game.team_a_id).copied().unwrap_or(0),
        "team_b_score": points.get(&game.team_b_id).copied().unwrap_or(0),
        "flag_catch_team_id": game.flag_catch_team_id,
        "team_a": {
            "id": game.team_a_id,
            "name": game.team_a_name,
            "club_name": game.club_a_name,
            "club_logo": logo::url(game.club_a_logo.as_deref()),
            "shorthand_name": game.team_a_shorthand,
        },
        "team_b": {
            "id": game.team_b_id,
            "name": game.team_b_name,
            "club_name": game.club_b_name,
            "club_logo": logo::url(game.club_b_logo.as_deref()),
            "shorthand_name": game.team_b_shorthand,
        },
    });

    if with_code {
        payload["timekeeper_code"] = json!(game.timekeeper_code);
    }

    payload
}
