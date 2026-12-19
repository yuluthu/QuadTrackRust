use laravel::auth::Auth;
use laravel::db;
use laravel::http::{Created, NoContent, UploadedFile};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_club, is_admin, teams};
use crate::models::{Club, ClubUser, Role, Team, User, UserRole};
use crate::support::{logo, uk_places};

#[laravel::input]
pub struct ClubDetails {
    #[validate(required, min_length(5), max_length(255))]
    name: String,
    #[validate(required, min_value(1), max_value(2))]
    club_type: i32,
    #[validate(required)]
    location: String,
    #[validate(required)]
    active: bool,
    #[validate(mimes("jpg", "jpeg", "png", "webp", "gif"), max_kilobytes(2048))]
    logo: Option<UploadedFile>,
    #[validate(exists(User::id, filter = User::deleted_at.is_null()))]
    admin_id: Option<i64>,
}

impl ValidatesRequest for ClubDetails {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        request.authenticated().await
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let mut unique = Rule::unique(Club::name);

        if request.route("club").is_some() {
            unique = unique.ignore_route::<Club>("club");
        }

        Ok(rules
            .field("name", [unique])
            .field("location", [Rule::one_of(uk_places().iter().cloned())]))
    }
}

pub async fn index(auth: Auth<User>) -> laravel::Result<Json<Value>> {
    let site_admin = is_admin(auth.user().await?.as_ref()).await?;

    Ok(Json(json!({
        "clubs": Club::with_counts().await?.into_iter().map(|club| json!({
            "id": club.id,
            "name": club.name,
            "logo": logo::url(club.logo.as_deref()),
            "club_type": club.club_type,
            "active": club.active,
            "teams_count": club.teams_count,
            "players_count": club.players_count,
        })).collect::<Vec<_>>(),
        "locations": uk_places(),
        "canAssignAdmin": site_admin,
        "adminChoices": if site_admin { people(User::names().await?) } else { vec![] },
    })))
}

pub async fn show(auth: Auth<User>, Params(club): Params<i64>) -> laravel::Result<Json<Value>> {
    let record = Club::find(club).await?.or_abort(404)?;
    let user = auth.user().await?;
    let can_edit = can_manage_club(user.as_ref(), club).await?;
    let site_admin = is_admin(user.as_ref()).await?;

    // No emails: club admins only need names to pick a player.
    let users = if can_edit {
        User::names_without_club().await?
    } else {
        vec![]
    };

    Ok(Json(json!({
        "club": {
            "id": record.id,
            "name": record.name,
            "logo": logo::url(record.logo.as_deref()),
            "club_type": record.club_type,
            "location": record.location,
            "active": record.active,
            "admin_ids": UserRole::club_admin_ids(club).await?,
        },
        "locations": uk_places(),
        "teams": Team::in_clubs(&[club]).await?.iter().map(teams::payload).collect::<Vec<_>>(),
        "canEdit": can_edit,
        "canAssignAdmin": site_admin,
        "members": ClubUser::members_of(&[club]).await?.into_iter().map(|(_, id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
        "users": people(users),
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<ClubDetails>,
) -> laravel::Result<Created<Value>> {
    laravel::abort_unless(user.is_admin().await?, 403)?;

    let name = &input.name;
    if Team::query()
        .filter(Team::name.eq(name) & Team::deleted_at.is_null())
        .exists()
        .await?
    {
        invalid!(name => "A team with that name already exists.");
    }

    let logo = logo::store(input.logo, "clubs").await?;

    let club = db::transaction(async |_| {
        let club = create!(Club {
            name: &input.name,
            logo,
            club_type: input.club_type,
            location: &input.location,
            active: input.active,
        })
        .await?;

        if let Some(admin) = input.admin_id {
            create!(UserRole {
                user_id: admin,
                role_id: Role::CLUB_ADMIN,
                club_id: club.id
            })
            .await?;
        }

        // A club's first team shares its name...
        create!(Team {
            name: &input.name,
            club_id: club.id
        })
        .await?;

        if !ClubUser::query().filter(ClubUser::user_id.eq(user.id)).exists().await? {
            create!(ClubUser {
                club_id: club.id,
                user_id: user.id
            })
            .await?;
        }

        Ok(club)
    })
    .await?;

    Ok(Created(json!({ "id": club.id })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(club): Params<i64>,
    Valid(input): Valid<ClubDetails>,
) -> laravel::Result<NoContent> {
    let mut record = Club::find(club).await?.or_abort(404)?;
    laravel::abort_unless(user.can_manage_club(club).await?, 403)?;

    let logo = logo::replace(input.logo, "clubs", record.logo.clone()).await?;

    laravel::model::update!(record {
        name: &input.name,
        logo,
        club_type: input.club_type,
        location: &input.location,
        active: input.active,
    })
    .await?;

    Ok(NoContent)
}

fn people(names: Vec<(i64, String)>) -> Vec<Value> {
    names
        .into_iter()
        .map(|(id, name)| json!({ "id": id, "name": name }))
        .collect()
}
