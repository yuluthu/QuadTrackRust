use std::collections::HashMap;

use crate::models::GameEvent;

/// Points scored by each team in the given games, from events that weren't removed:
/// game id => team id => points. With `up_to`, only events recorded up to and including that one count.
pub async fn for_games(games: &[i64], up_to: Option<i64>) -> laravel::Result<HashMap<i64, HashMap<i64, i64>>> {
    let mut scores: HashMap<i64, HashMap<i64, i64>> = HashMap::new();

    for (game, team, points) in GameEvent::points(games, up_to).await? {
        scores.entry(game).or_default().insert(team, points);
    }

    Ok(scores)
}

/// One game's points by team.
pub async fn for_game(game: i64, up_to: Option<i64>) -> laravel::Result<HashMap<i64, i64>> {
    Ok(for_games(&[game], up_to).await?.remove(&game).unwrap_or_default())
}
