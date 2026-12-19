use std::collections::HashMap;

use laravel::db;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Event, GameEvent};
use crate::support::{logo, scores};

struct TeamTotals {
    id: i64,
    name: String,
    club_logo: Option<String>,
    scored: i64,
    conceded: i64,
}

#[derive(Default)]
struct PlayerTotals {
    team_name: Option<String>,
    goals: i64,
    yellow_cards: i64,
    red_cards: i64,
    blue_cards: i64,
}

pub async fn show(Params(event): Params<i64>) -> laravel::Result<Json<Value>> {
    Event::find(event).await?.or_abort(404)?;

    let mut totals: HashMap<i64, TeamTotals> = db::query!(
        "SELECT teams.id, teams.name, clubs.logo FROM event_teams
        JOIN teams ON teams.id = event_teams.team_id
        LEFT JOIN clubs ON clubs.id = teams.club_id
        WHERE event_teams.event_id = {event}"
    )
    .select_as::<(i64, String, Option<String>)>()
    .await?
    .into_iter()
    .map(|(id, name, club_logo)| {
        (
            id,
            TeamTotals {
                id,
                name,
                club_logo: logo::url(club_logo.as_deref()),
                scored: 0,
                conceded: 0,
            },
        )
    })
    .collect();

    let games = db::query!("SELECT id, team_a_id, team_b_id FROM games WHERE event_id = {event}")
        .select_as::<(i64, i64, i64)>()
        .await?;
    let ids: Vec<i64> = games.iter().map(|(id, _, _)| *id).collect();
    let points = scores::for_games(&ids, None).await?;

    for (game, home, away) in &games {
        let score = |team: &i64| points.get(game).and_then(|game| game.get(team)).copied().unwrap_or(0);
        let (home_goals, away_goals) = (score(home), score(away));

        if let Some(team) = totals.get_mut(home) {
            team.scored += home_goals;
            team.conceded += away_goals;
        }

        if let Some(team) = totals.get_mut(away) {
            team.scored += away_goals;
            team.conceded += home_goals;
        }
    }

    let (goal, yellow, red, blue) = (
        GameEvent::GOAL,
        GameEvent::YELLOW_CARD,
        GameEvent::RED_CARD,
        GameEvent::BLUE_CARD,
    );
    let credited = db::query!(
        "SELECT game_events.player_id, game_events.team_id, game_events.type_id FROM game_events
        JOIN games ON games.id = game_events.game_id
        WHERE games.event_id = {event} AND game_events.reverted = 0 AND game_events.player_id IS NOT NULL
            AND game_events.type_id IN ({goal}, {yellow}, {red}, {blue})"
    )
    .select_as::<(i64, i64, i32)>()
    .await?;

    let mut players: HashMap<i64, PlayerTotals> = HashMap::new();

    for (player, team, type_id) in credited {
        let totals_for = players.entry(player).or_insert_with(|| PlayerTotals {
            // The team they played for here; its initial stands in for a missing club logo...
            team_name: totals.get(&team).map(|team| team.name.clone()),
            ..Default::default()
        });

        match type_id {
            GameEvent::GOAL => totals_for.goals += 1,
            GameEvent::RED_CARD => totals_for.red_cards += 1,
            GameEvent::YELLOW_CARD => totals_for.yellow_cards += 1,
            _ => totals_for.blue_cards += 1,
        }
    }

    let player_ids: Vec<i64> = players.keys().copied().collect();
    let people: HashMap<i64, (String, Option<String>)> = if player_ids.is_empty() {
        HashMap::new()
    } else {
        db::query!(
            "SELECT users.id, users.name, clubs.logo FROM users
            LEFT JOIN club_user ON club_user.user_id = users.id
            LEFT JOIN clubs ON clubs.id = club_user.club_id
            WHERE users.id IN ({...player_ids}) AND users.deleted_at IS NULL"
        )
        .select_as::<(i64, String, Option<String>)>()
        .await?
        .into_iter()
        .map(|(id, name, club_logo)| (id, (name, club_logo)))
        .collect()
    };

    let mut player_rows: Vec<(i64, String, PlayerTotals, Option<String>)> = players
        .into_iter()
        .map(|(id, player)| {
            let (name, club_logo) = people
                .get(&id)
                .cloned()
                .unwrap_or_else(|| ("Unknown player".into(), None));
            (id, name, player, logo::url(club_logo.as_deref()))
        })
        .collect();
    player_rows.sort_by(|a, b| b.2.goals.cmp(&a.2.goals).then_with(|| a.1.cmp(&b.1)));

    let mut team_rows: Vec<TeamTotals> = totals.into_values().collect();
    team_rows.sort_by(|a, b| {
        b.scored
            .cmp(&a.scored)
            .then(a.conceded.cmp(&b.conceded))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(Json(json!({
        "players": player_rows.into_iter().map(|(id, name, player, club_logo)| json!({
            "id": id,
            "name": name,
            "team_name": player.team_name,
            "club_logo": club_logo,
            "goals": player.goals,
            "yellow_cards": player.yellow_cards,
            "red_cards": player.red_cards,
            "blue_cards": player.blue_cards,
        })).collect::<Vec<_>>(),
        "teams": team_rows.into_iter().map(|team| json!({
            "id": team.id,
            "name": team.name,
            "club_logo": team.club_logo,
            "scored": team.scored,
            "conceded": team.conceded,
        })).collect::<Vec<_>>(),
    })))
}
