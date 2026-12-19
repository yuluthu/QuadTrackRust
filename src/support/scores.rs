use std::collections::HashMap;

use laravel::db;

use crate::models::GameEvent;

/// Points scored by each team in the given games, from events that weren't removed:
/// game id => team id => points. With `up_to`, only events recorded up to and including that one count.
pub async fn for_games(games: &[i64], up_to: Option<i64>) -> laravel::Result<HashMap<i64, HashMap<i64, i64>>> {
    let mut scores: HashMap<i64, HashMap<i64, i64>> = HashMap::new();

    if games.is_empty() {
        return Ok(scores);
    }

    let (goal, flag_catch) = (GameEvent::GOAL, GameEvent::FLAG_CATCH);
    let up_to = up_to.unwrap_or(i64::MAX);

    let rows = db::query!(
        "SELECT game_id, team_id,
            CAST(SUM(CASE type_id WHEN {goal} THEN 1 WHEN {flag_catch} THEN 3 ELSE 0 END) AS SIGNED) AS points
        FROM game_events
        WHERE game_id IN ({...games}) AND type_id IN ({goal}, {flag_catch}) AND reverted = 0 AND id <= {up_to}
        GROUP BY game_id, team_id"
    )
    .select_as::<(i64, i64, i64)>()
    .await?;

    for (game, team, points) in rows {
        scores.entry(game).or_default().insert(team, points);
    }

    Ok(scores)
}

/// One game's points by team.
pub async fn for_game(game: i64, up_to: Option<i64>) -> laravel::Result<HashMap<i64, i64>> {
    Ok(for_games(&[game], up_to).await?.remove(&game).unwrap_or_default())
}
