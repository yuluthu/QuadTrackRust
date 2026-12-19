use app::models::{Role, User};
use laravel::testing::prelude::*;
use serde_json::Value;

#[laravel::test]
async fn site_admins_add_players_with_or_without_an_email(app: Application) -> laravel::Result<()> {
    let admin = User::factory().with_role(Role::SITE_ADMIN).create().await?;
    let player = User::factory().create().await?;
    let add = |me, email: Value| {
        app.post("/api/admin/users")
            .json(json!({ "name": "New Player", "email": email }))
            .acting_as(me)
    };

    add(&player, Value::Null).await.assert_forbidden();
    app.get("/api/admin").acting_as(&player).await.assert_forbidden();

    let created = add(&admin, Value::Null).await;
    created
        .assert_created()
        .assert_json(json!({ "name": "New Player", "is_admin": false, "is_event_admin": false, "club_name": null }));
    let without = User::find(created.json()["id"].as_i64().unwrap_or_default())
        .await?
        .expect("the user was created");
    assert_eq!(without.email, None);
    assert!(without.email_verified_at.is_none());

    // Any number of people can have no email, but an address is used once...
    add(&admin, Value::Null).await.assert_created();
    add(&admin, json!("new@example.com")).await.assert_created();
    add(&admin, json!("new@example.com"))
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);
    add(&admin, json!("not an address"))
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);

    Ok(())
}
