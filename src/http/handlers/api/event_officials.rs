use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{ClubUser, Event, EventRoster, GameOfficial, RefereeTest, User, UserRefereeTest};

/// Everyone who could officiate at an event, for its admins to plan with.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Params(event): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Event::find(event).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_events(Some(event)).await?, 403)?;

    let tests_of = UserRefereeTest::by_user().await?;
    let team_of = EventRoster::team_names(event).await?;
    let club_of = ClubUser::clubs_by_user().await?;
    let scheduled = GameOfficial::counts(event).await?;

    Ok(Json(json!({
        "tests": RefereeTest::names().await?.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
        "people": User::names().await?.into_iter().map(|(id, name)| json!({
            "id": id,
            "name": name,
            "team": team_of.get(&id),
            "club": club_of.get(&id).map(|(_, club)| club),
            "tests": tests_of.get(&id).cloned().unwrap_or_default(),
            "scheduled": scheduled.get(&id).copied().unwrap_or(0),
        })).collect::<Vec<_>>(),
    })))
}
