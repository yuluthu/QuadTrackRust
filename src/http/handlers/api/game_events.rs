use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::games::{can_timekeep, event_game};
use super::route_id;
use crate::events::GameUpdated;
use crate::models::{Event, Game, GameEvent, User};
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

        live(event, game, route_id(request, "game_event")?)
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
        Some(player) => roster_entry(event, input.team_id, Some(player), None).await?,
        None => None,
    };

    if player.is_some() && entry.is_none() {
        invalid!(player_id => "Choose a player from that team.");
    }

    let type_id = type_id(&input.r#type, input.card.as_deref());

    let id = db::transaction(async |_| {
        // Locking the game row makes a second scorer's request wait here, so both checks see the first one's event...
        let finished = db::query!("SELECT finished_at IS NOT NULL FROM games WHERE id = {game} FOR UPDATE")
            .select_one_as::<bool>()
            .await?
            .unwrap_or(false);

        if finished {
            invalid!("type" => "That game has finished.");
        }

        if type_id == GameEvent::FLAG_CATCH && active_flag_catch(game).await?.is_some() {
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
            player_id: entry.map(|(user, _)| user),
            shirt_number: entry.and_then(|(_, shirt)| shirt),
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
    let (team, type_id) = live(event, game, game_event).await?.or_abort(404)?;

    if type_id == GameEvent::TIMEOUT {
        invalid!(player_id => "A timeout is not credited to a player.");
    }

    let entry = match (input.player_id, input.shirt_number) {
        (Some(player), _) => roster_entry(event, team, Some(player), None).await?,
        (None, Some(shirt)) => roster_entry(event, team, None, Some(shirt)).await?,
        (None, None) => None,
    };

    if input.player_id.is_some() && entry.is_none() {
        invalid!(player_id => "Choose a player from that team.");
    }

    let (player_id, shirt_number, player_name) = match entry {
        // A rostered player's own name and number win over anything typed...
        Some((user, shirt)) => (Some(user), shirt.or(input.shirt_number), None),
        None => (None, input.shirt_number, input.player_name),
    };
    let reason = if GameEvent::CARDS.contains(&type_id) {
        input.reason
    } else {
        None
    };

    let mut record = GameEvent::find(game_event).await?.or_abort(404)?;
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

/// A game event that hasn't been removed, checked to belong to this event's game: its team and type.
pub(super) async fn live(event: i64, game: i64, game_event: i64) -> laravel::Result<Option<(i64, i32)>> {
    db::query!(
        "SELECT game_events.team_id, game_events.type_id FROM game_events
        JOIN games ON games.id = game_events.game_id
        WHERE game_events.id = {game_event} AND game_events.game_id = {game}
            AND games.event_id = {event} AND game_events.reverted = 0"
    )
    .select_one_as::<(i64, i32)>()
    .await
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
    let Some((catch, catcher)) = active_flag_catch(game).await? else {
        return Ok(Outcome {
            finished: false,
            target: None,
        });
    };

    let teams = Game::find(game).await?.or_abort(404)?;
    let other = if catcher == teams.team_a_id {
        teams.team_b_id
    } else {
        teams.team_a_id
    };
    // shortcut: "score at the catch" means events entered before it, so a goal entered late with an earlier clock time counts after the catch.
    let at_catch = scores::for_game(game, Some(catch)).await?;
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

/// The first flag catch that wasn't removed: its id and the catching team.
async fn active_flag_catch(game: i64) -> laravel::Result<Option<(i64, i64)>> {
    let flag_catch = GameEvent::FLAG_CATCH;

    db::query!(
        "SELECT id, team_id FROM game_events
        WHERE game_id = {game} AND type_id = {flag_catch} AND reverted = 0
        ORDER BY id LIMIT 1"
    )
    .select_one_as::<(i64, i64)>()
    .await
}

/// The team's roster entry for this event matching the player or the shirt number: its user and shirt number.
async fn roster_entry(
    event: i64,
    team: i64,
    user: Option<i64>,
    shirt: Option<i32>,
) -> laravel::Result<Option<(i64, Option<i32>)>> {
    db::query!(
        "SELECT user_id, shirt_number FROM event_rosters
        WHERE event_id = {event} AND team_id = {team} AND deleted_at IS NULL
            AND ({user} IS NULL OR user_id = {user}) AND ({shirt} IS NULL OR shirt_number = {shirt})
        LIMIT 1"
    )
    .select_one_as::<(i64, Option<i32>)>()
    .await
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
    Ok(rows(Some(game), None).await?.iter().map(Row::payload).collect())
}

async fn find(game_event: i64) -> laravel::Result<Value> {
    Ok(rows(None, Some(game_event)).await?.first().or_abort(404)?.payload())
}

#[derive(db::FromRow)]
struct Row {
    id: i64,
    type_id: i32,
    team_id: i64,
    team_name: String,
    player_id: Option<i64>,
    player_name: Option<String>,
    entered_name: Option<String>,
    shirt_number: Option<i32>,
    reason: Option<String>,
    released_second: Option<i32>,
    run_second: i32,
    minute: i32,
    second: i32,
    created_at: Option<Timestamp>,
}

impl Row {
    fn payload(&self) -> Value {
        let (kind, card) = kind(self.type_id);

        json!({
            "id": self.id,
            "type": kind,
            "card": card,
            "team_id": self.team_id,
            "team_name": self.team_name,
            "player_id": self.player_id,
            "player_name": self.player_name.as_ref().or(self.entered_name.as_ref()),
            "shirt_number": self.shirt_number,
            "reason": self.reason,
            "released_second": self.released_second,
            "run_second": self.run_second,
            "minute": self.minute,
            "second": self.second,
            // When it was entered, for the browser to show in the viewer's local time...
            "recorded_at": self.created_at.and_then(|at| at.in_tz(venue::TIMEZONE).ok())
                .map(|at| at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()),
        })
    }
}

async fn rows(game: Option<i64>, game_event: Option<i64>) -> laravel::Result<Vec<Row>> {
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
    .select_as::<Row>()
    .await
}
