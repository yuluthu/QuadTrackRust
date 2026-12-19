use std::collections::HashMap;

use laravel::db;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_club, route_id};
use crate::models::{ClubUser, EventRoster, User};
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
        entry(event, team, user).await?.or_abort(404)?;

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
    let club = signed_up_club(event, team).await?.or_abort(404)?;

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
    let mut record = entry(event, team, player).await?.or_abort(404)?;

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
    let club = signed_up_club(event, team).await?.or_abort(404)?;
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
    let club = signed_up_club(event, team).await?.or_abort(404)?;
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

/// The club of a team signed up to the event, if it is.
pub(super) async fn signed_up_club(event: i64, team: i64) -> laravel::Result<Option<i64>> {
    db::query!(
        "SELECT teams.club_id FROM event_teams
        JOIN teams ON teams.id = event_teams.team_id
        WHERE event_teams.event_id = {event} AND teams.id = {team}
        LIMIT 1"
    )
    .select_one_as::<i64>()
    .await
}

async fn entry(event: i64, team: i64, user: i64) -> laravel::Result<Option<EventRoster>> {
    EventRoster::query()
        .filter(
            EventRoster::event_id.eq(event)
                & EventRoster::team_id.eq(team)
                & EventRoster::user_id.eq(user)
                & EventRoster::deleted_at.is_null(),
        )
        .first()
        .await
}

/// Each signed-up team's roster, with the club's players who could still join it for those who may manage it.
pub(super) async fn for_event(user: Option<&User>, event: i64) -> laravel::Result<Vec<Value>> {
    let teams = db::query!(
        "SELECT teams.id, teams.name, teams.club_id, clubs.name, clubs.logo FROM event_teams
        JOIN teams ON teams.id = event_teams.team_id
        LEFT JOIN clubs ON clubs.id = teams.club_id
        WHERE event_teams.event_id = {event}
        ORDER BY teams.name"
    )
    .select_as::<(i64, String, i64, Option<String>, Option<String>)>()
    .await?;

    let rostered = db::query!(
        "SELECT event_rosters.team_id, event_rosters.shirt_number, users.id, users.name FROM event_rosters
        JOIN users ON users.id = event_rosters.user_id
        WHERE event_rosters.event_id = {event} AND event_rosters.deleted_at IS NULL
        ORDER BY users.name"
    )
    .select_as::<(i64, Option<i32>, i64, String)>()
    .await?;

    let mut players: HashMap<i64, Vec<Value>> = HashMap::new();
    for (team, shirt_number, id, name) in &rostered {
        players
            .entry(*team)
            .or_default()
            .push(json!({ "id": id, "name": name, "shirt_number": shirt_number }));
    }

    let clubs: Vec<i64> = teams.iter().map(|(_, _, club, _, _)| *club).collect();
    let mut members: HashMap<i64, Vec<(i64, String)>> = HashMap::new();

    if !clubs.is_empty() {
        let rows = db::query!(
            "SELECT club_user.club_id, users.id, users.name FROM club_user
            JOIN users ON users.id = club_user.user_id
            WHERE club_user.club_id IN ({...clubs}) AND users.deleted_at IS NULL
            ORDER BY users.name"
        )
        .select_as::<(i64, i64, String)>()
        .await?;

        for (club, id, name) in rows {
            members.entry(club).or_default().push((id, name));
        }
    }

    let mut rosters = Vec::with_capacity(teams.len());

    for (id, name, club, club_name, club_logo) in teams {
        let can_manage = can_manage_club(user, club).await?;
        let available: Vec<Value> = if can_manage {
            members
                .get(&club)
                .into_iter()
                .flatten()
                .filter(|(member, _)| !rostered.iter().any(|(_, _, taken, _)| taken == member))
                .map(|(member, member_name)| json!({ "id": member, "name": member_name }))
                .collect()
        } else {
            vec![]
        };

        rosters.push(json!({
            "team_id": id,
            "team_name": name,
            "club_name": club_name,
            "club_logo": logo::url(club_logo.as_deref()),
            "canManage": can_manage,
            "players": players.remove(&id).unwrap_or_default(),
            "available": available,
        }));
    }

    Ok(rosters)
}
