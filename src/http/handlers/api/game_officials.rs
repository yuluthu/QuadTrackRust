use std::collections::{HashMap, HashSet};

use laravel::auth::Auth;
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_events, route_id};
use crate::models::{
    ClubUser, EventRoster, Game, GameOfficial, GameWithTeams, Position, RefereeTest, User, UserRefereeTest,
};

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
    let tests_of = UserRefereeTest::by_user().await?;
    let clashes = clashes(&record).await?;
    let playing = playing_in(&record).await?;
    let conflicts = conflict_clubs(&record).await?;

    let officials: Vec<Value> = GameOfficial::names(game)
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

async fn find_game(event: i64, game: i64) -> laravel::Result<GameWithTeams> {
    Game::with_teams(event, game).await?.or_abort(404)
}

async fn test_names() -> laravel::Result<HashMap<i64, String>> {
    Ok(RefereeTest::names().await?.into_iter().collect())
}

/// Players on either team's roster for this game, with their team's name.
async fn playing_in(game: &GameWithTeams) -> laravel::Result<HashMap<i64, String>> {
    Ok(EventRoster::of_teams(game.event_id, &[game.team_a_id, game.team_b_id])
        .await?
        .into_iter()
        .map(|place| {
            (
                place.user_id,
                if place.team_id == game.team_a_id {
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
async fn clashes(game: &GameWithTeams) -> laravel::Result<HashMap<i64, Vec<String>>> {
    let window = Game::CLASH_MINUTES.minutes();
    let (from, to) = (
        game.start_time.checked_sub(window)?,
        game.start_time.checked_add(window)?,
    );

    let mut nearby = Game::starting_between(from, to).await?;
    nearby.retain(|other| other.id != game.id);

    let mut warnings: HashMap<i64, Vec<String>> = HashMap::new();

    let ids: Vec<i64> = nearby.iter().map(|other| other.id).collect();
    let at = |other: &GameWithTeams| other.start_time.strftime("%H:%M").to_string();

    for official in GameOfficial::of_games(&ids).await? {
        if let Some(other) = nearby.iter().find(|other| other.id == official.game_id) {
            warnings.entry(official.user_id).or_default().push(format!(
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
async fn conflict_clubs(game: &GameWithTeams) -> laravel::Result<HashMap<i64, String>> {
    let playing = [game.team_a_club_id, game.team_b_club_id];

    Ok(ClubUser::clubs_by_user()
        .await?
        .into_iter()
        .filter(|(_, (club, _))| playing.contains(club))
        .map(|(user, (_, name))| (user, name))
        .collect())
}

/// Everyone who could be scheduled, people officiating elsewhere at this event first.
async fn choices(
    game: &GameWithTeams,
    tests_of: &HashMap<i64, Vec<i64>>,
    clashes: &HashMap<i64, Vec<String>>,
    playing: &HashMap<i64, String>,
    conflicts: &HashMap<i64, String>,
) -> laravel::Result<Vec<Value>> {
    let scheduled_here: HashSet<i64> = GameOfficial::of_games(&[game.id])
        .await?
        .into_iter()
        .map(|official| official.user_id)
        .collect();
    let at_this_event = GameOfficial::elsewhere(game.event_id, game.id).await?;

    // Their team at this event (a player is on one roster per event) and their club (one at most), for searching...
    let (team_of, club_of) = (
        EventRoster::team_names(game.event_id).await?,
        ClubUser::clubs_by_user().await?,
    );

    let mut people = User::names().await?;
    people.retain(|(user, _)| !playing.contains_key(user) && !scheduled_here.contains(user));
    // Stable, so names stay in order within each group...
    people.sort_by_key(|(user, _)| !at_this_event.contains(user));

    Ok(people
        .into_iter()
        .map(|(user, name)| {
            json!({
                "id": user,
                "name": name,
                "team": team_of.get(&user),
                "club": club_of.get(&user).map(|(_, club)| club),
                "conflict_club": conflicts.get(&user),
                "tests": tests_of.get(&user).cloned().unwrap_or_default(),
                "officiating_here": at_this_event.contains(&user),
                "warnings": clashes.get(&user).cloned().unwrap_or_default(),
            })
        })
        .collect())
}
