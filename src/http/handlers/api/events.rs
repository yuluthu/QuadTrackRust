use laravel::auth::Auth;
use laravel::db;
use laravel::http::{Created, NoContent, UploadedFile};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Rule, Rules, ValidatesRequest};
use serde_json::{Value, json};

use super::{can_manage_events, event_admins, event_rosters, games, route_id};
use crate::models::{Event, User};
use crate::support::{logo, venue};

#[laravel::input]
pub struct EventDetails {
    #[validate(required, min_length(5), max_length(255))]
    name: String,
    #[validate(required, min_value(1), max_value(3))]
    event_type: i32,
    #[validate(required)]
    date_start: Date,
    #[validate(required, after_or_equal(date_start))]
    date_end: Date,
    #[validate(mimes("jpg", "jpeg", "png", "webp", "gif"), max_kilobytes(2048))]
    logo: Option<UploadedFile>,
    pitches: Option<i32>,
    timeouts: Option<i32>,
}

impl ValidatesRequest for EventDetails {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let event = match request.route("event") {
            Some(_) => {
                let event = route_id(request, "event")?;
                Event::find(event).await?.or_abort(404)?;
                Some(event)
            }
            None => None,
        };

        let user: Option<User> = request.user().await?;
        can_manage_events(user.as_ref(), event).await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        if request.route("event").is_none() {
            return Ok(rules.field("name", [Rule::unique(Event::name)]));
        }

        let event = route_id(request, "event")?;
        // Fewer pitches than a game is already on would strand that game...
        let in_use = db::query!("SELECT CAST(COALESCE(MAX(pitch), 0) AS SIGNED) FROM games WHERE event_id = {event}")
            .select_one_as::<i64>()
            .await?
            .unwrap_or(0);
        let fewest = in_use.max(1);
        let too_few = if in_use > 1 {
            format!("A game is on pitch {in_use}, so there must be at least {in_use} pitches.")
        } else {
            "There must be at least 1 pitch.".to_owned()
        };

        Ok(rules
            .field("name", [Rule::unique(Event::name).ignore_route::<Event>("event")])
            .field(
                "pitches",
                [
                    Rule::required(),
                    Rule::min_value(fewest).message(too_few),
                    Rule::max_value(50),
                ],
            )
            .field("timeouts", [Rule::required(), Rule::min_value(0), Rule::max_value(99)]))
    }
}

pub async fn index(auth: Auth<User>) -> laravel::Result<Json<Value>> {
    let events = db::query!(
        "SELECT id, name, logo, event_type, date_start, date_end FROM events ORDER BY date_start DESC, name"
    )
    .select_as::<(i64, String, Option<String>, i32, Date, Date)>()
    .await?;

    Ok(Json(json!({
        "events": events.into_iter().map(|(id, name, logo, event_type, date_start, date_end)| json!({
            "id": id,
            "name": name,
            "logo": logo::url(logo.as_deref()),
            "event_type": event_type,
            "date_start": date_start,
            "date_end": date_end,
        })).collect::<Vec<_>>(),
        "canCreate": can_manage_events(auth.user().await?.as_ref(), None).await?,
    })))
}

pub async fn show(auth: Auth<User>, Params(event): Params<i64>) -> laravel::Result<Json<Value>> {
    let record = Event::find(event).await?.or_abort(404)?;
    let user = auth.user().await?;
    let can_edit = can_manage_events(user.as_ref(), Some(event)).await?;
    let can_assign_admins = can_manage_events(user.as_ref(), None).await?;
    let can_add_teams = can_edit && venue::is_today_or_later(record.date_start)?;
    let can_add_games = can_edit && venue::is_today_or_later(record.date_end)?;

    let teams = db::query!(
        "SELECT teams.id, teams.name, clubs.name, event_teams.active FROM event_teams
        JOIN teams ON teams.id = event_teams.team_id
        LEFT JOIN clubs ON clubs.id = teams.club_id
        WHERE event_teams.event_id = {event}
        ORDER BY teams.name"
    )
    .select_as::<(i64, String, Option<String>, bool)>()
    .await?;

    let available_teams = if can_add_teams {
        db::query!(
            "SELECT teams.id, teams.name, clubs.name FROM teams
            LEFT JOIN clubs ON clubs.id = teams.club_id
            WHERE teams.deleted_at IS NULL
                AND teams.id NOT IN (SELECT team_id FROM event_teams WHERE event_id = {event})
            ORDER BY teams.name"
        )
        .select_as::<(i64, String, Option<String>)>()
        .await?
        .into_iter()
        .map(|(id, name, club_name)| json!({ "id": id, "name": name, "club_name": club_name }))
        .collect()
    } else {
        vec![]
    };

    Ok(Json(json!({
        "event": payload(&record),
        "teams": teams.into_iter().map(|(id, name, club_name, active)| json!({
            "id": id, "name": name, "club_name": club_name, "active": active,
        })).collect::<Vec<_>>(),
        "canEdit": can_edit,
        "canAddTeams": can_add_teams,
        "canAddGames": can_add_games,
        "availableTeams": available_teams,
        "games": games::for_event(event, can_edit).await?,
        "rosters": event_rosters::for_event(user.as_ref(), event).await?,
        "canAssignAdmins": can_assign_admins,
        "admins": if can_edit { event_admins::admins_for(event).await? } else { vec![] },
        "adminChoices": if can_assign_admins { event_admins::choices(event).await? } else { vec![] },
    })))
}

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Valid(input): Valid<EventDetails>,
) -> laravel::Result<Created<Value>> {
    let logo = logo::store(input.logo, "events").await?;

    let event = create!(Event {
        name: &input.name,
        logo,
        event_type: input.event_type,
        date_start: input.date_start,
        date_end: input.date_end,
    })
    .await?;

    Ok(Created(json!({
        "id": event.id,
        "name": event.name,
        "logo": logo::url(event.logo.as_deref()),
        "event_type": event.event_type,
        "date_start": event.date_start,
        "date_end": event.date_end,
    })))
}

pub async fn update(
    Authenticated(_user): Authenticated<User>,
    Params(event): Params<i64>,
    Valid(input): Valid<EventDetails>,
) -> laravel::Result<NoContent> {
    let mut record = Event::find(event).await?.or_abort(404)?;
    let logo = logo::replace(input.logo, "events", record.logo.clone()).await?;

    update!(record {
        name: &input.name,
        logo,
        event_type: input.event_type,
        date_start: input.date_start,
        date_end: input.date_end,
        pitches: input.pitches.unwrap_or(record.pitches),
        timeouts: input.timeouts.unwrap_or(record.timeouts),
    })
    .await?;

    Ok(NoContent)
}

fn payload(event: &Event) -> Value {
    json!({
        "id": event.id,
        "name": event.name,
        "logo": logo::url(event.logo.as_deref()),
        "event_type": event.event_type,
        "date_start": event.date_start,
        "date_end": event.date_end,
        "pitches": event.pitches,
        "timeouts": event.timeouts,
    })
}
