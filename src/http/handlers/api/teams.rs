use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest};
use serde_json::{Value, json};

use crate::models::{Club, Event, EventRoster, EventTeam, Game, GameEvent, Role, Team, User};
use crate::support::venue;

#[laravel::input]
pub struct TeamDetails {
    #[validate(required, min_length(5), max_length(255))]
    name: String,
    #[validate(max_length(20))]
    shorthand_name: Option<String>,
    #[validate(required, exists(Club::id))]
    club_id: i64,
}

impl ValidatesRequest for TeamDetails {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        request.authenticated().await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let mut unique = Rule::unique(Team::name).filter(Team::deleted_at.is_null());

        if request.route("team").is_some() {
            unique = unique.ignore_route::<Team>("team");
        }

        Ok(rules.field("name", [unique]))
    }
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let clubs: Vec<(i64, String)>;
    let teams: Vec<(i64, String, Option<String>, i64)>;

    if user.is_admin().await? {
        clubs = db::query!("SELECT id, name FROM clubs ORDER BY name")
            .select_as()
            .await?;
        teams =
            db::query!("SELECT id, name, shorthand_name, club_id FROM teams WHERE deleted_at IS NULL ORDER BY name")
                .select_as()
                .await?;
    } else {
        let (role, me) = (Role::CLUB_ADMIN, user.id);
        clubs = db::query!(
            "SELECT id, name FROM clubs
            WHERE id IN (SELECT club_id FROM user_roles WHERE role_id = {role} AND user_id = {me} AND deleted_at IS NULL)
            ORDER BY name"
        )
        .select_as()
        .await?;
        teams = db::query!(
            "SELECT id, name, shorthand_name, club_id FROM teams
            WHERE club_id IN (SELECT club_id FROM user_roles WHERE role_id = {role} AND user_id = {me} AND deleted_at IS NULL)
                AND deleted_at IS NULL
            ORDER BY name"
        )
        .select_as()
        .await?;
    }

    Ok(Json(json!({
        "clubs": clubs.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
        "teams": teams.into_iter().map(|(id, name, shorthand_name, club_id)| json!({
            "id": id, "name": name, "shorthand_name": shorthand_name, "club_id": club_id,
        })).collect::<Vec<_>>(),
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<TeamDetails>,
) -> laravel::Result<Created<Value>> {
    laravel::abort_unless(user.can_manage_club(input.club_id).await?, 403)?;

    let team = create!(Team {
        name: &input.name,
        shorthand_name: input.shorthand_name.clone(),
        club_id: input.club_id,
    })
    .await?;

    Ok(Created(json!({
        "id": team.id,
        "name": team.name,
        "shorthand_name": team.shorthand_name,
        "club_id": team.club_id,
    })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(team): Params<i64>,
    Valid(input): Valid<TeamDetails>,
) -> laravel::Result<NoContent> {
    let mut record = Team::find_active(team).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_club(record.club_id).await?, 403)?;
    laravel::abort_unless(user.can_manage_club(input.club_id).await?, 403)?;

    update!(record {
        name: &input.name,
        shorthand_name: input.shorthand_name.clone(),
        club_id: input.club_id,
    })
    .await?;

    Ok(NoContent)
}

/// Hides a team and takes it out of every event that isn't over, with its roster places and unplayed fixtures there.
/// Events that are over keep it as it was.
pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(team): Params<i64>,
) -> laravel::Result<NoContent> {
    let mut record = Team::find_active(team).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_club(record.club_id).await?, 403)?;

    let today = venue::now()?.date();
    let unfinished = || {
        Event::query()
            .filter(Event::date_end.ge(today))
            .select_column(Event::id)
    };
    let now = laravel::now().timestamp();

    db::transaction(async |_| {
        // A game with a clock or an event on record has a result the other team shares, so it stays...
        Game::query()
            .filter(
                (Game::team_a_id.eq(team) | Game::team_b_id.eq(team))
                    & Game::event_id.is_in(unfinished())
                    & Game::started_at.is_null()
                    & Game::id.is_not_in(GameEvent::query().select_column(GameEvent::game_id)),
            )
            .delete()
            .await?;
        EventRoster::query()
            .filter(
                EventRoster::team_id.eq(team)
                    & EventRoster::event_id.is_in(unfinished())
                    & EventRoster::deleted_at.is_null(),
            )
            .update()
            .deleted_at(now)
            .await?;
        EventTeam::query()
            .filter(EventTeam::team_id.eq(team) & EventTeam::event_id.is_in(unfinished()))
            .delete()
            .await?;
        update!(record { deleted_at: now }).await
    })
    .await?;

    Ok(NoContent)
}
