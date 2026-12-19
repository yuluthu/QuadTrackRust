use std::collections::{HashMap, HashSet};

use laravel::auth::Auth;
use laravel::db;
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::DateTime;
use laravel::validation::{ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_events, route_id};
use crate::models::{Game, GameOfficial, Position, User, UserRefereeTest};

#[laravel::input]
pub struct NewOfficial {
    #[validate(required, exists(User::id, filter = User::deleted_at.is_null()))]
    user_id: i64,
}

impl ValidatesRequest for NewOfficial {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let (event, game) = (route_id(request, "event")?, route_id(request, "game")?);
        find_game(event, game).await?;

        let user: Option<User> = request.user().await?;
        if !can_manage_events(user.as_ref(), Some(event)).await? {
            return Ok(false);
        }

        let (position, slot) = (route_id(request, "position")?, route_id(request, "slot")?);
        laravel::abort_unless(position_slot(position, slot).is_some(), 404)?;

        Ok(true)
    }
}

/// Who is scheduled to officiate a game. Everyone can see it; that event's admins change it.
pub async fn show(auth: Auth<User>, Params((event, game)): Params<(i64, i64)>) -> laravel::Result<Json<Value>> {
    let record = find_game(event, game).await?;
    let can_edit = can_manage_events(auth.user().await?.as_ref(), Some(event)).await?;
    let tests = test_names().await?;
    let tests_of = tests_of().await?;
    let clashes = clashes(&record).await?;
    let playing = playing_in(&record).await?;
    let conflicts = conflict_clubs(&record).await?;

    let officials: Vec<Value> = db::query!(
        "SELECT game_officials.position, game_officials.slot, users.id, users.name FROM game_officials
        JOIN users ON users.id = game_officials.user_id
        WHERE game_officials.game_id = {game} AND users.deleted_at IS NULL"
    )
    .select_as::<(i32, i32, i64, String)>()
    .await?
    .into_iter()
    .map(|(position, slot, id, name)| {
        let mut warnings = clashes.get(&id).cloned().unwrap_or_default();

        // Changes since they were scheduled: kept in the slot, but flagged...
        if let Some(team) = playing.get(&id) {
            warnings.push(format!("Now on {team}'s roster for this game"));
        }

        if let Some(test) = Position::find(position).and_then(|position| position.test)
            && !tests_of.get(&id).is_some_and(|passed| passed.contains(&test))
        {
            warnings.push(format!(
                "Hasn't passed the {} test",
                tests.get(&test).map_or("", String::as_str)
            ));
        }

        json!({
            "position": position,
            "slot": slot,
            "id": id,
            "name": name,
            "conflict_club": conflicts.get(&id),
            "warnings": warnings,
        })
    })
    .collect();

    let choices = if can_edit {
        choices(&record, &tests_of, &clashes, &playing, &conflicts).await?
    } else {
        vec![]
    };

    Ok(Json(json!({
        "canEdit": can_edit,
        "positions": Position::ALL.iter().map(|position| json!({
            "id": position.id,
            "label": position.label,
            "slots": position.slots,
            "test": position.test,
            "test_name": position.test.and_then(|test| tests.get(&test)),
        })).collect::<Vec<_>>(),
        "officials": officials,
        "choices": choices,
    })))
}

/// Puts someone in a slot, replacing whoever was there.
pub async fn update(
    Authenticated(_user): Authenticated<User>,
    Params((event, game, position, slot)): Params<(i64, i64, i32, i32)>,
    Valid(input): Valid<NewOfficial>,
) -> laravel::Result<NoContent> {
    let record = find_game(event, game).await?;
    let position = position_slot(i64::from(position), i64::from(slot)).or_abort(404)?;
    let person = User::find(input.user_id).await?.or_abort(404)?;

    if let Some(test) = position.test {
        let passed = UserRefereeTest::query()
            .filter(UserRefereeTest::user_id.eq(person.id) & UserRefereeTest::referee_test_id.eq(test))
            .exists()
            .await?;

        if !passed {
            let tests = test_names().await?;
            invalid!(user_id => format!("{} hasn't passed the {} test.", person.name, tests.get(&test).map_or("", String::as_str)));
        }
    }

    if playing_in(&record).await?.contains_key(&person.id) {
        invalid!(user_id => format!("{} is on a roster for one of the teams in this game.", person.name));
    }

    let elsewhere = GameOfficial::query()
        .filter(
            GameOfficial::game_id.eq(game)
                & GameOfficial::user_id.eq(person.id)
                & (!GameOfficial::position.eq(position.id) | !GameOfficial::slot.eq(slot)),
        )
        .exists()
        .await?;

    if elsewhere {
        invalid!(user_id => format!("{} is already officiating this game.", person.name));
    }

    let current = GameOfficial::query()
        .filter(GameOfficial::game_id.eq(game) & GameOfficial::position.eq(position.id) & GameOfficial::slot.eq(slot))
        .first()
        .await?;

    match current {
        Some(mut current) => update!(current { user_id: person.id }).await?,
        None => {
            create!(GameOfficial {
                game_id: game,
                user_id: person.id,
                position: position.id,
                slot
            })
            .await?;
        }
    }

    Ok(NoContent)
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((event, game, position, slot)): Params<(i64, i64, i32, i32)>,
) -> laravel::Result<NoContent> {
    find_game(event, game).await?;
    laravel::abort_unless(user.can_manage_events(Some(event)).await?, 403)?;

    let removed = GameOfficial::query()
        .filter(GameOfficial::game_id.eq(game) & GameOfficial::position.eq(position) & GameOfficial::slot.eq(slot))
        .delete()
        .await?;
    laravel::abort_unless(removed > 0, 404)?;

    Ok(NoContent)
}

/// The position, when the slot is one of its own.
fn position_slot(position: i64, slot: i64) -> Option<&'static Position> {
    let position = Position::find(i32::try_from(position).ok()?)?;

    (1..=i64::from(position.slots)).contains(&slot).then_some(position)
}

#[derive(db::FromRow)]
struct OfficiatedGame {
    id: i64,
    event_id: i64,
    start_time: DateTime,
    team_a_id: i64,
    team_b_id: i64,
    team_a_name: String,
    team_b_name: String,
    team_a_club_id: i64,
    team_b_club_id: i64,
}

async fn find_game(event: i64, game: i64) -> laravel::Result<OfficiatedGame> {
    db::query!(
        "SELECT games.id, games.event_id, games.start_time, games.team_a_id, games.team_b_id,
            team_a.name AS team_a_name, team_b.name AS team_b_name,
            team_a.club_id AS team_a_club_id, team_b.club_id AS team_b_club_id
        FROM games
        JOIN teams AS team_a ON team_a.id = games.team_a_id
        JOIN teams AS team_b ON team_b.id = games.team_b_id
        WHERE games.id = {game} AND games.event_id = {event}"
    )
    .select_one_as::<OfficiatedGame>()
    .await?
    .or_abort(404)
}

async fn test_names() -> laravel::Result<HashMap<i64, String>> {
    Ok(db::query!("SELECT id, name FROM referee_tests")
        .select_as::<(i64, String)>()
        .await?
        .into_iter()
        .collect())
}

/// The referee tests each user has passed, in test order.
pub(super) async fn tests_of() -> laravel::Result<HashMap<i64, Vec<i64>>> {
    let mut tests: HashMap<i64, Vec<i64>> = HashMap::new();

    for (user, test) in db::query!("SELECT user_id, referee_test_id FROM user_referee_tests ORDER BY referee_test_id")
        .select_as::<(i64, i64)>()
        .await?
    {
        tests.entry(user).or_default().push(test);
    }

    Ok(tests)
}

/// Players on either team's roster for this game, with their team's name.
async fn playing_in(game: &OfficiatedGame) -> laravel::Result<HashMap<i64, String>> {
    let (event, team_a, team_b) = (game.event_id, game.team_a_id, game.team_b_id);

    Ok(db::query!(
        "SELECT user_id, team_id FROM event_rosters
        WHERE event_id = {event} AND team_id IN ({team_a}, {team_b}) AND deleted_at IS NULL"
    )
    .select_as::<(i64, i64)>()
    .await?
    .into_iter()
    .map(|(user, team)| {
        (
            user,
            if team == team_a {
                game.team_a_name.clone()
            } else {
                game.team_b_name.clone()
            },
        )
    })
    .collect())
}

/// Double bookings: people officiating, or on a roster for a team playing, in another game starting within
/// `Game::CLASH_MINUTES` of this one, at any event. Warnings by user.
async fn clashes(game: &OfficiatedGame) -> laravel::Result<HashMap<i64, Vec<String>>> {
    let window = Game::CLASH_MINUTES.minutes();
    let (from, to, id) = (
        game.start_time.checked_sub(window)?,
        game.start_time.checked_add(window)?,
        game.id,
    );

    let nearby = db::query!(
        "SELECT games.id, games.event_id, games.start_time, games.team_a_id, games.team_b_id,
            team_a.name AS team_a_name, team_b.name AS team_b_name,
            team_a.club_id AS team_a_club_id, team_b.club_id AS team_b_club_id
        FROM games
        JOIN teams AS team_a ON team_a.id = games.team_a_id
        JOIN teams AS team_b ON team_b.id = games.team_b_id
        WHERE games.id <> {id} AND games.start_time BETWEEN {from} AND {to}"
    )
    .select_as::<OfficiatedGame>()
    .await?;

    let mut warnings: HashMap<i64, Vec<String>> = HashMap::new();

    if nearby.is_empty() {
        return Ok(warnings);
    }

    let ids: Vec<i64> = nearby.iter().map(|other| other.id).collect();
    let at = |other: &OfficiatedGame| other.start_time.strftime("%H:%M").to_string();

    for (other_id, user) in db::query!("SELECT game_id, user_id FROM game_officials WHERE game_id IN ({...ids})")
        .select_as::<(i64, i64)>()
        .await?
    {
        if let Some(other) = nearby.iter().find(|other| other.id == other_id) {
            warnings.entry(user).or_default().push(format!(
                "Conflict: officiating {} v {} at {}",
                other.team_a_name,
                other.team_b_name,
                at(other)
            ));
        }
    }

    // shortcut: one roster query per nearby game; fine while few games overlap, batch it if that grows.
    for other in &nearby {
        for (user, team) in playing_in(other).await? {
            warnings
                .entry(user)
                .or_default()
                .push(format!("Conflict: playing for {team} at {}", at(other)));
        }
    }

    Ok(warnings)
}

/// Members of the clubs with a team in this game, who may have a conflict of interest: their club's name.
async fn conflict_clubs(game: &OfficiatedGame) -> laravel::Result<HashMap<i64, String>> {
    let (club_a, club_b) = (game.team_a_club_id, game.team_b_club_id);

    Ok(db::query!(
        "SELECT club_user.user_id, clubs.name FROM club_user
        JOIN clubs ON clubs.id = club_user.club_id
        WHERE club_user.club_id IN ({club_a}, {club_b})"
    )
    .select_as::<(i64, String)>()
    .await?
    .into_iter()
    .collect())
}

/// Everyone who could be scheduled, people officiating elsewhere at this event first.
async fn choices(
    game: &OfficiatedGame,
    tests_of: &HashMap<i64, Vec<i64>>,
    clashes: &HashMap<i64, Vec<String>>,
    playing: &HashMap<i64, String>,
    conflicts: &HashMap<i64, String>,
) -> laravel::Result<Vec<Value>> {
    let (id, event) = (game.id, game.event_id);

    let scheduled_here: HashSet<i64> = db::query!("SELECT user_id FROM game_officials WHERE game_id = {id}")
        .select_as::<i64>()
        .await?
        .into_iter()
        .collect();

    let at_this_event: HashSet<i64> = db::query!(
        "SELECT game_officials.user_id FROM game_officials
        JOIN games ON games.id = game_officials.game_id
        WHERE games.event_id = {event} AND games.id <> {id}"
    )
    .select_as::<i64>()
    .await?
    .into_iter()
    .collect();

    // Their team at this event (a player is on one roster per event) and their club (one at most), for searching...
    let (team_of, club_of) = (teams_at(event).await?, clubs_of().await?);

    let mut people: Vec<(i64, String)> =
        db::query!("SELECT id, name FROM users WHERE deleted_at IS NULL ORDER BY name")
            .select_as::<(i64, String)>()
            .await?
            .into_iter()
            .filter(|(user, _)| !playing.contains_key(user) && !scheduled_here.contains(user))
            .collect();
    // Stable, so names stay in order within each group...
    people.sort_by_key(|(user, _)| !at_this_event.contains(user));

    Ok(people
        .into_iter()
        .map(|(user, name)| {
            json!({
                "id": user,
                "name": name,
                "team": team_of.get(&user),
                "club": club_of.get(&user),
                "conflict_club": conflicts.get(&user),
                "tests": tests_of.get(&user).cloned().unwrap_or_default(),
                "officiating_here": at_this_event.contains(&user),
                "warnings": clashes.get(&user).cloned().unwrap_or_default(),
            })
        })
        .collect())
}

/// Each rostered player's team name at the event.
pub(super) async fn teams_at(event: i64) -> laravel::Result<HashMap<i64, String>> {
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

/// Each club member's club name.
pub(super) async fn clubs_of() -> laravel::Result<HashMap<i64, String>> {
    Ok(
        db::query!("SELECT club_user.user_id, clubs.name FROM club_user JOIN clubs ON clubs.id = club_user.club_id")
            .select_as::<(i64, String)>()
            .await?
            .into_iter()
            .collect(),
    )
}
