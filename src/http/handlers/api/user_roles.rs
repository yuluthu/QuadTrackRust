use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, invalid};
use serde_json::Value;

use super::{admin::person, route_id};
use crate::models::{Role, User, UserRole};

#[laravel::input]
pub struct GlobalRoles {
    #[validate(required)]
    is_admin: bool,
    #[validate(required)]
    is_event_admin: bool,
}

impl ValidatesRequest for GlobalRoles {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let user: Option<User> = request.user().await?;

        if !super::is_admin(user.as_ref()).await? {
            return Ok(false);
        }

        User::find_active(route_id(request, "user")?).await?.or_abort(404)?;

        Ok(true)
    }
}

/// Sets a user's site-wide roles. Club admins are set on the club's own page.
pub async fn update(
    Authenticated(me): Authenticated<User>,
    Params(user): Params<i64>,
    Valid(input): Valid<GlobalRoles>,
) -> laravel::Result<Json<Value>> {
    // Stops the last way back in...
    if user == me.id && !input.is_admin {
        invalid!(is_admin => "You cannot remove your own site admin role.");
    }

    if user == me.id && !input.is_event_admin && me.has_role(Role::EVENT_ADMIN, None, None).await? {
        invalid!(is_event_admin => "You cannot remove your own event admin role.");
    }

    for (role, on) in [
        (Role::SITE_ADMIN, input.is_admin),
        (Role::EVENT_ADMIN, input.is_event_admin),
    ] {
        // No club or event: the role covers everything...
        let scope = UserRole::query().filter(
            UserRole::user_id.eq(user)
                & UserRole::role_id.eq(role)
                & UserRole::club_id.is_null()
                & UserRole::event_id.is_null()
                & UserRole::deleted_at.is_null(),
        );

        if !on {
            scope.update().deleted_at(laravel::now().timestamp()).await?;
        } else if !scope.exists().await? {
            create!(UserRole {
                user_id: user,
                role_id: role
            })
            .await?;
        }
    }

    Ok(Json(person(user).await?))
}
