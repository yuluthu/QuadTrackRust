use std::collections::HashMap;

use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Event, EventTeam, Game, GameEvent, User};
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

    let mut totals: HashMap<i64, TeamTotals> = EventTeam::signed_up(event)
        .await?
        .into_iter()
        .map(|team| {
            (
                team.id,
                TeamTotals {
                    id: team.id,
                    name: team.name,
                    club_logo: logo::url(team.club_logo.as_deref()),
                    scored: 0,
                    conceded: 0,
                },
            )
        })
        .collect();

    let games = Game::at_event(event).await?;
    let ids: Vec<i64> = games.iter().map(|game| game.id).collect();
    let points = scores::for_games(&ids, None).await?;

    for game in &games {
        let score = |team: i64| {
            points
                .get(&game.id)
                .and_then(|game| game.get(&team))
                .copied()
                .unwrap_or(0)
        };
        let (home_goals, away_goals) = (score(game.team_a_id), score(game.team_b_id));

        if let Some(team) = totals.get_mut(&game.team_a_id) {
            team.scored += home_goals;
            team.conceded += away_goals;
        }

        if let Some(team) = totals.get_mut(&game.team_b_id) {
            team.scored += away_goals;
            team.conceded += home_goals;
        }
    }

    let mut players: HashMap<i64, PlayerTotals> = HashMap::new();

    for event in GameEvent::credited(&ids).await? {
        let Some(player) = event.player_id else { continue };
        let totals_for = players.entry(player).or_insert_with(|| PlayerTotals {
            // The team they played for here; its initial stands in for a missing club logo...
            team_name: totals.get(&event.team_id).map(|team| team.name.clone()),
            ..Default::default()
        });

        match event.type_id {
            GameEvent::GOAL => totals_for.goals += 1,
            GameEvent::RED_CARD => totals_for.red_cards += 1,
            GameEvent::YELLOW_CARD => totals_for.yellow_cards += 1,
            _ => totals_for.blue_cards += 1,
        }
    }

    let player_ids: Vec<i64> = players.keys().copied().collect();
    let people = User::with_club_logo(&player_ids).await?;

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
