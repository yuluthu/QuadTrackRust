use laravel::http::NoContent;
use laravel::prelude::*;

use super::games::{can_timekeep, event_game};
use crate::events::GameUpdated;
use crate::models::User;
use crate::support::clock;

#[laravel::input]
#[validate(authenticated)]
pub struct ClockState {
    // clock::MAX_MS; the attribute takes only a literal...
    #[validate(required, min_value(0), max_value(7_259_000))]
    elapsed: i64,
    #[validate(required)]
    running: bool,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params((event, game)): Params<(i64, i64)>,
    Valid(input): Valid<ClockState>,
) -> laravel::Result<NoContent> {
    laravel::abort_unless(can_timekeep(Some(&user), event, game).await?, 403)?;
    let mut record = event_game(event, game).await?;

    // Bank the run so far; the elapsed time sent can be nudged, this can't...
    let clock_run_ms = clock::run_ms(record.clock_run_ms, record.clock_started_ms);
    let clock_started_ms = input.running.then(clock::now_ms);
    // The first start locks the fixture; later starts keep the original time...
    let started_at = match record.started_at {
        None if input.running => Some(laravel::now().timestamp()),
        started_at => started_at,
    };

    laravel::model::update!(record {
        clock_elapsed: input.elapsed,
        clock_run_ms,
        clock_started_ms,
        started_at,
    })
    .await?;

    GameUpdated::send(event, game).await?;

    Ok(NoContent)
}
