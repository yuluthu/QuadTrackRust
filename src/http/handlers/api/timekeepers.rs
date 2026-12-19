use laravel::http::NoContent;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::events::GameUpdated;
use crate::models::{Game, User};

#[laravel::input]
#[validate(authenticated)]
pub struct TimekeeperCode {
    #[validate(required, max_length(20))]
    code: String,
}

/// A signed-in user enters the game's code to become its timekeeper.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((event, game)): Params<(i64, i64)>,
    Valid(input): Valid<TimekeeperCode>,
) -> laravel::Result<NoContent> {
    // One update, so two people entering the code at once can't both win...
    let claimed = Game::query()
        .filter(
            Game::id.eq(game)
                & Game::event_id.eq(event)
                & Game::timekeeper_id.is_null()
                & Game::timekeeper_code.eq(Game::normalise_timekeeper_code(&input.code)),
        )
        .update()
        .timekeeper_id(user.id)
        .await?;

    if claimed == 0 {
        let found = Game::query()
            .filter(Game::id.eq(game) & Game::event_id.eq(event))
            .exists()
            .await?;
        laravel::abort_unless(found, 404)?;

        invalid!(code => "That code isn't right.");
    }

    // Lets an admin's open page show who took the game...
    GameUpdated::send_to_others(event, game).await?;

    Ok(NoContent)
}

/// Admins free a game so the next person with its code can take it over.
pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((event, game)): Params<(i64, i64)>,
) -> laravel::Result<NoContent> {
    laravel::abort_unless(user.can_manage_events(Some(event)).await?, 403)?;

    let found = Game::query()
        .filter(Game::id.eq(game) & Game::event_id.eq(event))
        .update()
        .timekeeper_id(None::<i64>)
        .await?;
    laravel::abort_unless(found > 0, 404)?;

    GameUpdated::send_to_others(event, game).await?;

    Ok(NoContent)
}
