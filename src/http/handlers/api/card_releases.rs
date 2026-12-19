use laravel::http::NoContent;
use laravel::prelude::*;

use super::game_events::{live, run_second};
use super::games::{can_timekeep, event_game};
use crate::events::GameUpdated;
use crate::models::{GameEvent, User};

/// Ends a card's timer now, stamped with the game's run time.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((event, game, game_event)): Params<(i64, i64, i64)>,
) -> laravel::Result<NoContent> {
    laravel::abort_unless(can_timekeep(Some(&user), event, game).await?, 403)?;

    let card = live(event, game, game_event).await?;
    laravel::abort_unless(
        card.is_some_and(|(_, type_id)| GameEvent::CARDS.contains(&type_id)),
        404,
    )?;

    let released = run_second(&event_game(event, game).await?);

    // The first release counts; pressing it again changes nothing...
    GameEvent::query()
        .filter(GameEvent::id.eq(game_event) & GameEvent::released_second.is_null())
        .update()
        .released_second(released)
        .await?;

    GameUpdated::send(event, game).await?;

    Ok(NoContent)
}
