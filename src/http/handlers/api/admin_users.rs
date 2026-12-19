use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, invalid};
use serde_json::Value;

use super::admin::person;
use crate::models::{EventRoster, User, UserRole};

#[laravel::input]
pub struct NewUser {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(email, max_length(255), unique(User::email))]
    email: Option<String>,
}

impl ValidatesRequest for NewUser {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let user: Option<User> = request.user().await?;

        super::is_admin(user.as_ref()).await
    }
}

/// Site admins add players, who may have no email address; nobody knows the random password, so it's reset to sign in.
pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Valid(input): Valid<NewUser>,
) -> laravel::Result<Created<Value>> {
    let verified = input.email.is_some().then(laravel::now);

    let user = create!(User {
        name: &input.name,
        email: input.email.clone(),
        email_verified_at: verified,
        password: laravel::str::random(32),
    })
    .await?;

    Ok(Created(person(user.id).await?))
}

/// Hides a user, with their roles and roster places. The rows stay as a record that they were there.
pub async fn destroy(Authenticated(me): Authenticated<User>, Params(user): Params<i64>) -> laravel::Result<NoContent> {
    laravel::abort_unless(me.is_admin().await?, 403)?;

    if user == me.id {
        invalid!(user_id => "You cannot delete your own account.");
    }

    let mut record = User::find_active(user).await?.or_abort(404)?;
    let now = laravel::now().timestamp();

    db::transaction(async |_| {
        EventRoster::query()
            .filter(EventRoster::user_id.eq(user) & EventRoster::deleted_at.is_null())
            .update()
            .deleted_at(now)
            .await?;
        UserRole::query()
            .filter(UserRole::user_id.eq(user) & UserRole::deleted_at.is_null())
            .update()
            .deleted_at(now)
            .await?;
        update!(record { deleted_at: now }).await
    })
    .await?;

    Ok(NoContent)
}
