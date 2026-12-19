use std::collections::HashMap;

use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_club, route_id};
use crate::models::{ClubUser, EventRoster, EventTeam, User};
use crate::support::logo;

#[laravel::input]
pub struct NewRosterEntry {
    #[validate(required, exists(User::id, filter = User::deleted_at.is_null()))]
    user_id: i64,
    #[validate(min_value(0), max_value(99))]
    shirt_number: Option<i32>,
}

impl ValidatesRequest for NewRosterEntry {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        may_manage(request).await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        Ok(rules.field("shirt_number", [shirt_number_rule(request, None)?]))
    }
}

#[laravel::input]
pub struct RosterEntryDetails {
    #[validate(min_value(0), max_value(99))]
    shirt_number: Option<i32>,
}

impl ValidatesRequest for RosterEntryDetails {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        if !may_manage(request).await? {
            return Ok(false);
        }

        let (event, team, user) = (
            route_id(request, "event")?,
            route_id(request, "team")?,
            route_id(request, "user")?,
        );
        EventRoster::place(event, team, user).await?.or_abort(404)?;

        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let user = route_id(request, "user")?;

        Ok(rules.field("shirt_number", [shirt_number_rule(request, Some(user))?]))
    }
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params((event, team)): Params<(i64, i64)>,
    Valid(input): Valid<NewRosterEntry>,
) -> laravel::Result<Created<Value>> {
    let club = EventTeam::club_of(event, team).await?.or_abort(404)?;

    let in_club = ClubUser::query()
        .filter(ClubUser::club_id.eq(club) & ClubUser::user_id.eq(input.user_id))
        .exists()
        .await?;

    if !in_club {
        invalid!(user_id => "Choose a player from that club.");
    }

    let rostered = EventRoster::query()
        .filter(
            EventRoster::event_id.eq(event)
                & EventRoster::user_id.eq(input.user_id)
                & EventRoster::deleted_at.is_null(),
        )
        .exists()
        .await?;

    if rostered {
        invalid!(user_id => "That player is already on a roster for this event.");
    }

    create!(EventRoster {
        event_id: event,
        team_id: team,
        user_id: input.user_id,
        shirt_number: input.shirt_number,
    })
    .await?;

    Ok(Created(json!(for_event(Some(&user), event).await?)))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params((event, team, player)): Params<(i64, i64, i64)>,
    Valid(input): Valid<RosterEntryDetails>,
) -> laravel::Result<Json<Vec<Value>>> {
    let mut record = EventRoster::place(event, team, player).await?.or_abort(404)?;

    update!(record {
        shirt_number: input.shirt_number
    })
    .await?;

    Ok(Json(for_event(Some(&user), event).await?))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((event, team, player)): Params<(i64, i64, i64)>,
) -> laravel::Result<Json<Vec<Value>>> {
    let club = EventTeam::club_of(event, team).await?.or_abort(404)?;
    laravel::abort_unless(can_manage_club(Some(&user), club).await?, 403)?;

    let removed = EventRoster::query()
        .filter(
            EventRoster::event_id.eq(event)
                & EventRoster::team_id.eq(team)
                & EventRoster::user_id.eq(player)
                & EventRoster::deleted_at.is_null(),
        )
        .update()
        .deleted_at(laravel::now().timestamp())
        .await?;
    laravel::abort_unless(removed > 0, 404)?;

    Ok(Json(for_event(Some(&user), event).await?))
}

/// Rosters belong to clubs: site admins and that club's admins only, not event admins.
async fn may_manage(request: &Request) -> laravel::Result<bool> {
    let (event, team) = (route_id(request, "event")?, route_id(request, "team")?);
    let club = EventTeam::club_of(event, team).await?.or_abort(404)?;
    let user: Option<User> = request.user().await?;

    can_manage_club(user.as_ref(), club).await
}

/// A shirt number is optional, and unique within a team's roster for the event.
fn shirt_number_rule(request: &Request, ignoring: Option<i64>) -> laravel::Result<laravel::validation::Unique> {
    let (event, team) = (route_id(request, "event")?, route_id(request, "team")?);
    let ignoring = ignoring.unwrap_or(0);

    Ok(Rule::unique(EventRoster::shirt_number).filter(
        EventRoster::event_id.eq(event)
            & EventRoster::team_id.eq(team)
            & !EventRoster::user_id.eq(ignoring)
            & EventRoster::deleted_at.is_null(),
    ))
}

/// Each signed-up team's roster, with the club's players who could still join it for those who may manage it.
pub(super) async fn for_event(user: Option<&User>, event: i64) -> laravel::Result<Vec<Value>> {
    let teams = EventTeam::signed_up(event).await?;
    let rostered = EventRoster::players(event).await?;

    let mut players: HashMap<i64, Vec<Value>> = HashMap::new();
    for player in &rostered {
        players
            .entry(player.team_id)
            .or_default()
            .push(json!({ "id": player.id, "name": player.name, "shirt_number": player.shirt_number }));
    }

    let clubs: Vec<i64> = teams.iter().map(|team| team.club_id).collect();
    let mut members: HashMap<i64, Vec<(i64, String)>> = HashMap::new();

    for (club, id, name) in ClubUser::members_of(&clubs).await? {
        members.entry(club).or_default().push((id, name));
    }

    let mut rosters = Vec::with_capacity(teams.len());

    for team in teams {
        let can_manage = can_manage_club(user, team.club_id).await?;
        let available: Vec<Value> = if can_manage {
            members
                .get(&team.club_id)
                .into_iter()
                .flatten()
                .filter(|(member, _)| !rostered.iter().any(|player| player.id == *member))
                .map(|(member, member_name)| json!({ "id": member, "name": member_name }))
                .collect()
        } else {
            vec![]
        };

        rosters.push(json!({
            "team_id": team.id,
            "team_name": team.name,
            "club_name": team.club_name,
            "club_logo": logo::url(team.club_logo.as_deref()),
            "canManage": can_manage,
            "players": players.remove(&team.id).unwrap_or_default(),
            "available": available,
        }));
    }

    Ok(rosters)
}
