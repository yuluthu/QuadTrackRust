use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::games::{can_timekeep, event_game};
use super::route_id;
use crate::events::GameUpdated;
use crate::models::{Event, EventRoster, Game, GameEvent, GameEventListing, User};
use crate::support::{clock, scores, venue};

/// Game minute from which a flag catch can be recorded.
const FLAG_CATCH_MINUTE: i32 = 20;

#[laravel::input]
pub struct NewGameEvent {
    #[validate(required, one_of("goal", "card", "timeout", "flag_catch"))]
    r#type: String,
    #[validate(required)]
    team_id: i64,
    #[validate(exists(User::id, filter = User::deleted_at.is_null()))]
    player_id: Option<i64>,
    #[validate(one_of("yellow", "red", "blue"))]
    card: Option<String>,
    #[validate(required, min_value(0), max_value(120))]
    minute: i32,
    #[validate(required, min_value(0), max_value(59))]
    second: i32,
}

impl ValidatesRequest for NewGameEvent {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let (event, game) = (route_id(request, "event")?, route_id(request, "game")?);
        event_game(event, game).await?;

        let user: Option<User> = request.user().await?;
        can_timekeep(user.as_ref(), event, game).await
    }
}

/// Who an event is credited to, and a card's reason. A shirt number that matches the team's roster picks that
/// player; otherwise the number and a typed name are kept for a player who isn't on the roster.
#[laravel::input]
pub struct GameEventDetails {
    player_id: Option<i64>,
    #[validate(min_value(0), max_value(99))]
    shirt_number: Option<i32>,
    #[validate(max_length(255))]
    player_name: Option<String>,
    #[validate(max_length(255))]
    reason: Option<String>,
}

impl ValidatesRequest for GameEventDetails {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let (event, game) = (route_id(request, "event")?, route_id(request, "game")?);
        let user: Option<User> = request.user().await?;

        if !can_timekeep(user.as_ref(), event, game).await? {
            return Ok(false);
        }

        GameEvent::find_live(event, game, route_id(request, "game_event")?)
            .await?
            .or_abort(404)?;

        Ok(true)
    }
}

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Params((event, game)): Params<(i64, i64)>,
    Valid(input): Valid<NewGameEvent>,
) -> laravel::Result<Created<Value>> {
    let record = event_game(event, game).await?;

    if ![record.team_a_id, record.team_b_id].contains(&input.team_id) {
        invalid!(team_id => "The selected team id is invalid.");
    }

    if input.r#type == "card" && input.card.is_none() {
        invalid!(card => "The card field is required when type is card.");
    }

    if input.r#type == "flag_catch" && input.minute < FLAG_CATCH_MINUTE {
        invalid!("type" => format!("The flag can only be caught after {FLAG_CATCH_MINUTE} minutes."));
    }

    let player = if input.r#type == "timeout" {
        None
    } else {
        input.player_id
    };
    let entry = match player {
        Some(player) => EventRoster::place(event, input.team_id, player).await?,
        None => None,
    };

    if player.is_some() && entry.is_none() {
        invalid!(player_id => "Choose a player from that team.");
    }

    let type_id = type_id(&input.r#type, input.card.as_deref());

    let id = db::transaction(async |_| {
        // Locking the game row makes a second scorer's request wait here, so both checks see the first one's event...
        if Game::lock(game).await?.is_some_and(|game| game.finished_at.is_some()) {
            invalid!("type" => "That game has finished.");
        }

        if type_id == GameEvent::FLAG_CATCH && GameEvent::flag_catch(game).await?.is_some() {
            invalid!("type" => "The flag has already been caught.");
        }

        if type_id == GameEvent::TIMEOUT {
            let used = GameEvent::query()
                .filter(
                    GameEvent::game_id.eq(game)
                        & GameEvent::team_id.eq(input.team_id)
                        & GameEvent::type_id.eq(GameEvent::TIMEOUT)
                        & GameEvent::reverted.eq(false),
                )
                .count()
                .await?;
            let allowed = Event::find(event).await?.map_or(0, |event| event.timeouts);

            if used >= u64::try_from(allowed).unwrap_or(0) {
                invalid!("type" => "That team has no timeouts left.");
            }
        }

        let created = create!(GameEvent {
            game_id: game,
            team_id: input.team_id,
            player_id: entry.as_ref().map(|place| place.user_id),
            shirt_number: entry.as_ref().and_then(|place| place.shirt_number),
            type_id,
            minute: input.minute,
            second: input.second,
            run_second: run_second(&record),
            reverted: false,
        })
        .await?;

        settle(game).await?;

        Ok(created.id)
    })
    .await?;

    GameUpdated::send_to_others(event, game).await?;

    Ok(Created(find(id).await?))
}

pub async fn update(
    Authenticated(_user): Authenticated<User>,
    Params((event, game, game_event)): Params<(i64, i64, i64)>,
    Valid(input): Valid<GameEventDetails>,
) -> laravel::Result<Json<Value>> {
    let mut record = GameEvent::find_live(event, game, game_event).await?.or_abort(404)?;

    if record.type_id == GameEvent::TIMEOUT {
        invalid!(player_id => "A timeout is not credited to a player.");
    }

    let entry = match (input.player_id, input.shirt_number) {
        (Some(player), _) => EventRoster::place(event, record.team_id, player).await?,
        (None, Some(shirt)) => EventRoster::wearing(event, record.team_id, shirt).await?,
        (None, None) => None,
    };

    if input.player_id.is_some() && entry.is_none() {
        invalid!(player_id => "Choose a player from that team.");
    }

    let (player_id, shirt_number, player_name) = match entry {
        // A rostered player's own name and number win over anything typed...
        Some(place) => (Some(place.user_id), place.shirt_number.or(input.shirt_number), None),
        None => (None, input.shirt_number, input.player_name),
    };
    let reason = if GameEvent::CARDS.contains(&record.type_id) {
        input.reason
    } else {
        None
    };

    laravel::model::update!(record {
        player_id,
        shirt_number,
        player_name,
        reason
    })
    .await?;

    GameUpdated::send_to_others(event, game).await?;

    Ok(Json(find(game_event).await?))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((event, game, game_event)): Params<(i64, i64, i64)>,
) -> laravel::Result<NoContent> {
    laravel::abort_unless(can_timekeep(Some(&user), event, game).await?, 403)?;
    event_game(event, game).await?;

    db::transaction(async |_| {
        let removed = GameEvent::query()
            .filter(GameEvent::id.eq(game_event) & GameEvent::game_id.eq(game) & GameEvent::reverted.eq(false))
            .update()
            .reverted(true)
            .await?;
        laravel::abort_unless(removed > 0, 404)?;

        // Removing a flag catch or a goal can reopen a finished game...
        settle(game).await
    })
    .await?;

    GameUpdated::send_to_others(event, game).await?;

    Ok(NoContent)
}

/// How long the game's clock has actually run, in whole seconds.
pub(super) fn run_second(game: &Game) -> i32 {
    (clock::run_ms(game.clock_run_ms, game.clock_started_ms) / 1000) as i32
}

pub(super) struct Outcome {
    pub finished: bool,
    pub target: Option<i64>,
}

/// A flag catch that puts the catching team ahead ends the game. Otherwise the target is the other team's score
/// at the catch plus 3, and the game ends when either team reaches it.
pub(super) async fn outcome(game: i64) -> laravel::Result<Outcome> {
    let Some(catch) = GameEvent::flag_catch(game).await? else {
        return Ok(Outcome {
            finished: false,
            target: None,
        });
    };

    let catcher = catch.team_id;
    let teams = Game::find(game).await?.or_abort(404)?;
    let other = if catcher == teams.team_a_id {
        teams.team_b_id
    } else {
        teams.team_a_id
    };
    // shortcut: "score at the catch" means events entered before it, so a goal entered late with an earlier clock time counts after the catch.
    let at_catch = scores::for_game(game, Some(catch.id)).await?;
    let points = |team: i64| at_catch.get(&team).copied().unwrap_or(0);

    if points(catcher) > points(other) {
        return Ok(Outcome {
            finished: true,
            target: None,
        });
    }

    let target = points(other) + 3;
    let now = scores::for_game(game, None).await?;
    let best = now
        .get(&catcher)
        .copied()
        .unwrap_or(0)
        .max(now.get(&other).copied().unwrap_or(0));

    Ok(Outcome {
        finished: best >= target,
        target: Some(target),
    })
}

/// Stores whether the game has finished, based on its current events.
async fn settle(game: i64) -> laravel::Result<()> {
    let finished = outcome(game).await?.finished;
    let mut record = Game::find(game).await?.or_abort(404)?;

    if finished != record.finished_at.is_some() {
        let finished_at = finished.then(|| laravel::now().timestamp());
        laravel::model::update!(record { finished_at }).await?;
    }

    Ok(())
}

fn type_id(kind: &str, card: Option<&str>) -> i32 {
    match (kind, card) {
        ("goal", _) => GameEvent::GOAL,
        ("card", Some("red")) => GameEvent::RED_CARD,
        ("card", Some("blue")) => GameEvent::BLUE_CARD,
        ("card", _) => GameEvent::YELLOW_CARD,
        ("flag_catch", _) => GameEvent::FLAG_CATCH,
        _ => GameEvent::TIMEOUT,
    }
}

fn kind(type_id: i32) -> (&'static str, Option<&'static str>) {
    match type_id {
        GameEvent::GOAL => ("goal", None),
        GameEvent::RED_CARD => ("card", Some("red")),
        GameEvent::TIMEOUT => ("timeout", None),
        GameEvent::FLAG_CATCH => ("flag_catch", None),
        GameEvent::BLUE_CARD => ("card", Some("blue")),
        _ => ("card", Some("yellow")),
    }
}

/// The game's events that weren't removed, in game-clock order.
pub(super) async fn for_game(game: i64) -> laravel::Result<Vec<Value>> {
    Ok(GameEvent::listings(Some(game), None)
        .await?
        .iter()
        .map(payload)
        .collect())
}

async fn find(game_event: i64) -> laravel::Result<Value> {
    Ok(payload(
        GameEvent::listings(None, Some(game_event))
            .await?
            .first()
            .or_abort(404)?,
    ))
}

fn payload(event: &GameEventListing) -> Value {
    let (kind, card) = kind(event.type_id);

    json!({
        "id": event.id,
        "type": kind,
        "card": card,
        "team_id": event.team_id,
        "team_name": event.team_name,
        "player_id": event.player_id,
        "player_name": event.player_name.as_ref().or(event.entered_name.as_ref()),
        "shirt_number": event.shirt_number,
        "reason": event.reason,
        "released_second": event.released_second,
        "run_second": event.run_second,
        "minute": event.minute,
        "second": event.second,
        // When it was entered, for the browser to show in the viewer's local time...
        "recorded_at": event.created_at.and_then(|at| at.in_tz(venue::TIMEZONE).ok())
            .map(|at| at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()),
    })
}
