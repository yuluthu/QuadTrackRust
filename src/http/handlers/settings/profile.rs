use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

use crate::models::{RefereeTest, User, UserRefereeTest};

#[laravel::input]
#[validate(authenticated)]
pub struct ProfileDetails {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = user))]
    email: String,
    // Referee tests the user says they've passed; the profile form always sends the full set...
    #[serde(default)]
    #[validate(bail, distinct, max_items(20), each(exists("referee_tests", "id")))]
    tests: Vec<i64>,
}

pub async fn edit(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let passed = UserRefereeTest::of_user(user.id).await?;
    let tests = RefereeTest::names()
        .await?
        .into_iter()
        .map(|(id, name)| json!({ "id": id, "name": name, "passed": passed.contains(&id) }))
        .collect::<Vec<_>>();

    Ok(inertia::render("settings/profile", props! { refereeTests => tests }))
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ProfileDetails>,
) -> laravel::Result<Redirect> {
    let email_verified_at: Option<Timestamp> = if user.email.as_deref() == Some(form.email.as_str()) {
        user.email_verified_at
    } else {
        None
    };
    let id = user.id;

    db::transaction(async |_| {
        update!(user {
            name: &form.name,
            email: &form.email,
            email_verified_at
        })
        .await?;

        let mut stale = UserRefereeTest::query().filter(UserRefereeTest::user_id.eq(id));
        if !form.tests.is_empty() {
            stale = stale.filter(!UserRefereeTest::referee_test_id.is_in(&form.tests));
        }
        stale.delete().await?;

        for &test in &form.tests {
            let held = UserRefereeTest::query()
                .filter(UserRefereeTest::user_id.eq(id) & UserRefereeTest::referee_test_id.eq(test))
                .exists()
                .await?;

            if !held {
                create!(UserRefereeTest {
                    user_id: id,
                    referee_test_id: test
                })
                .await?;
            }
        }

        Ok(())
    })
    .await?;

    Ok(redirect!(edit))
}
