use laravel::auth::Auth;
use laravel::db;
use laravel::http::{Created, NoContent, UploadedFile};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest, invalid};
use serde_json::{Value, json};

use super::{can_manage_club, is_admin};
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
    #[derive(db::FromRow)]
    struct Row {
        id: i64,
        name: String,
        logo: Option<String>,
        club_type: i32,
        active: bool,
        teams_count: i64,
        players_count: i64,
    }

    let clubs = db::query!(
        "SELECT clubs.id, clubs.name, clubs.logo, clubs.club_type, clubs.active,
            (SELECT COUNT(*) FROM teams WHERE teams.club_id = clubs.id AND teams.deleted_at IS NULL) AS teams_count,
            (SELECT COUNT(*) FROM club_user JOIN users ON users.id = club_user.user_id
                WHERE club_user.club_id = clubs.id AND users.deleted_at IS NULL) AS players_count
        FROM clubs ORDER BY clubs.name"
    )
    .select_as::<Row>()
    .await?;

    let site_admin = is_admin(auth.user().await?.as_ref()).await?;

    Ok(Json(json!({
        "clubs": clubs.into_iter().map(|club| json!({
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
        "adminChoices": if site_admin { people().await? } else { vec![] },
    })))
}

pub async fn show(auth: Auth<User>, Params(club): Params<i64>) -> laravel::Result<Json<Value>> {
    let record = Club::find(club).await?.or_abort(404)?;
    let user = auth.user().await?;
    let can_edit = can_manage_club(user.as_ref(), club).await?;
    let site_admin = is_admin(user.as_ref()).await?;

    let teams = db::query!("SELECT id, name, shorthand_name, club_id FROM teams WHERE club_id = {club} AND deleted_at IS NULL ORDER BY name")
        .select_as::<(i64, String, Option<String>, i64)>()
        .await?;

    let members = db::query!(
        "SELECT users.id, users.name FROM club_user
        JOIN users ON users.id = club_user.user_id
        WHERE club_user.club_id = {club} AND users.deleted_at IS NULL
        ORDER BY users.name"
    )
    .select_as::<(i64, String)>()
    .await?;

    // No emails: club admins only need names to pick a player.
    let users = if can_edit {
        db::query!(
            "SELECT id, name FROM users
            WHERE deleted_at IS NULL AND id NOT IN (SELECT user_id FROM club_user)
            ORDER BY name"
        )
        .select_as::<(i64, String)>()
        .await?
    } else {
        vec![]
    };

    let club_admin = Role::CLUB_ADMIN;
    let admin_ids =
        db::query!("SELECT user_id FROM user_roles WHERE role_id = {club_admin} AND club_id = {club} AND deleted_at IS NULL ORDER BY id")
            .select_as::<i64>()
            .await?;

    Ok(Json(json!({
        "club": {
            "id": record.id,
            "name": record.name,
            "logo": logo::url(record.logo.as_deref()),
            "club_type": record.club_type,
            "location": record.location,
            "active": record.active,
            "admin_ids": admin_ids,
        },
        "locations": uk_places(),
        "teams": teams.into_iter().map(|(id, name, shorthand_name, club_id)| json!({
            "id": id, "name": name, "shorthand_name": shorthand_name, "club_id": club_id,
        })).collect::<Vec<_>>(),
        "canEdit": can_edit,
        "canAssignAdmin": site_admin,
        "members": members.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
        "users": users.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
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

/// Everyone, for a site admin to choose a club admin from.
async fn people() -> laravel::Result<Vec<Value>> {
    Ok(
        db::query!("SELECT id, name FROM users WHERE deleted_at IS NULL ORDER BY name")
            .select_as::<(i64, String)>()
            .await?
            .into_iter()
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect(),
    )
}
