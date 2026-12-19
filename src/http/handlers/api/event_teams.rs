use laravel::db;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_events, route_id};
use crate::models::{Event, EventTeam, Team, User};
use crate::support::venue;

#[laravel::input]
pub struct NewEventTeam {
    #[validate(required, exists(Team::id, filter = Team::deleted_at.is_null()))]
    team_id: i64,
}

impl ValidatesRequest for NewEventTeam {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let event = route_id(request, "event")?;
        Event::find(event).await?.or_abort(404)?;

        let user: Option<User> = request.user().await?;
        can_manage_events(user.as_ref(), Some(event)).await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let event = route_id(request, "event")?;

        Ok(rules.field(
            "team_id",
            [Rule::unique(EventTeam::team_id).filter(EventTeam::event_id.eq(event))],
        ))
    }
}

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Params(event): Params<i64>,
    Valid(input): Valid<NewEventTeam>,
) -> laravel::Result<Created<Value>> {
    let record = Event::find(event).await?.or_abort(404)?;

    if !venue::is_today_or_later(record.date_start)? {
        invalid!(team_id => "That event has already started.");
    }

    create!(EventTeam {
        event_id: event,
        team_id: input.team_id,
        active: true
    })
    .await?;

    let team = input.team_id;
    let (id, name, club_name) = db::query!(
        "SELECT teams.id, teams.name, clubs.name FROM teams
        LEFT JOIN clubs ON clubs.id = teams.club_id
        WHERE teams.id = {team}"
    )
    .select_one_as::<(i64, String, Option<String>)>()
    .await?
    .or_abort(404)?;

    Ok(Created(
        json!({ "id": id, "name": name, "club_name": club_name, "active": true }),
    ))
}
