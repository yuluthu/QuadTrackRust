use app::models::User;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn people_register_log_out_and_log_back_in(app: Application) -> laravel::Result<()> {
    app.post("/register")
        .form([
            ("name", "Robin Seeker"),
            ("email", "Robin@Example.com"),
            ("password", "correct-horse"),
            ("password_confirmation", "correct-horse"),
        ])
        .await
        .assert_redirect_to("/dashboard");
    let user = User::query()
        .filter(User::email.eq("robin@example.com"))
        .first()
        .await?
        .expect("the user registered");

    app.post("/logout").acting_as(&user).await.assert_redirect_to("/");

    app.post("/login")
        .form([("email", "robin@example.com"), ("password", "wrong-password")])
        .from("/login")
        .await
        .assert_redirect_back_with_errors(&["email"]);
    app.post("/login")
        .form([("email", "robin@example.com"), ("password", "correct-horse")])
        .await
        .assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test]
async fn guests_are_sent_to_log_in_and_only_site_admins_reach_admin(app: Application) -> laravel::Result<()> {
    app.get("/dashboard").await.assert_redirect_to("/login");
    app.get("/api/teams")
        .header("accept", "application/json")
        .await
        .assert_unauthorized();

    let user = create!(User::factory() { name: "Player" }).await?;
    app.get("/dashboard").acting_as(&user).await.assert_ok();
    app.get("/admin").acting_as(&user).await.assert_forbidden();

    let admin = User::factory()
        .with_role(app::models::Role::SITE_ADMIN)
        .create()
        .await?;
    app.get("/admin").acting_as(&admin).await.assert_ok();
    app.get("/tournaments/3/games/4")
        .await
        .assert_moved_permanently()
        .assert_redirect_to("/events/3/games/4");

    Ok(())
}

#[laravel::test]
async fn nobody_can_delete_their_own_account(app: Application) -> laravel::Result<()> {
    let player = User::factory().create().await?;
    let admin = User::factory()
        .with_role(app::models::Role::SITE_ADMIN)
        .create()
        .await?;

    for user in [&player, &admin] {
        app.delete("/settings/profile")
            .json(json!({ "password": "password" }))
            .acting_as(user)
            .await
            .assert_method_not_allowed();
        assert!(User::find(user.id).await?.is_some());
    }

    Ok(())
}
