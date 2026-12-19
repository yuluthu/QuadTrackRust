use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const EMAIL: &str = "robin@example.com";

async fn user() -> laravel::Result<User> {
    create!(User::factory() { email: EMAIL }).await
}

async fn sign_in(app: &Application, password: &str) -> TestResponse {
    app.post("/login")
        .form([("email", EMAIL), ("password", password)])
        .from("/login")
        .await
}

#[laravel::test]
async fn a_reset_link_sets_a_new_password_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    user().await?;

    app.post("/forgot-password")
        .form([("email", EMAIL)])
        .await
        .assert_redirect();
    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();
    let reset = |token: &str| {
        app.post("/reset-password").from("/reset-password/token").form([
            ("token", token.to_owned()),
            ("email", EMAIL.to_owned()),
            ("password", "new-password".to_owned()),
            ("password_confirmation", "new-password".to_owned()),
        ])
    };

    reset("wrong-token").await.assert_redirect_back_with_errors(&["email"]);
    sign_in(&app, "new-password")
        .await
        .assert_redirect_back_with_errors(&["email"]);

    reset(&token).await.assert_redirect_to("/login");
    sign_in(&app, "password")
        .await
        .assert_redirect_back_with_errors(&["email"]);
    sign_in(&app, "new-password").await.assert_redirect_to("/dashboard");

    reset(&token).await.assert_redirect_back_with_errors(&["email"]);

    Ok(())
}

#[laravel::test]
async fn an_unknown_email_gets_the_same_answer_and_no_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/forgot-password")
        .form([("email", "nobody@example.com")])
        .await
        .assert_redirect()
        .assert_session_has("status", "If that email has an account, we've sent it a reset link.");
    assert!(mail.queued::<ResetPasswordEmail>().is_empty());

    Ok(())
}

#[laravel::test]
async fn changing_a_password_needs_the_current_one(app: Application) -> laravel::Result<()> {
    let user = user().await?;
    let change = |current: &'static str, confirmation: &'static str| {
        app.put("/settings/password")
            .from("/settings/security")
            .form([
                ("current_password", current),
                ("password", "new-password"),
                ("password_confirmation", confirmation),
            ])
            .acting_as(&user)
    };

    change("wrong-password", "new-password")
        .await
        .assert_redirect_back_with_errors(&["current_password"]);
    change("password", "something-else")
        .await
        .assert_redirect_back_with_errors(&["password"]);
    let unchanged = User::find(user.id).await?.expect("the user exists");
    assert_eq!(unchanged.password, user.password);

    change("password", "new-password")
        .await
        .assert_redirect_back_without_errors();
    sign_in(&app, "new-password").await.assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test]
async fn five_failed_logins_in_a_minute_block_the_sixth(app: Application) -> laravel::Result<()> {
    user().await?;
    app.freeze_time();

    for _ in 0..5 {
        sign_in(&app, "wrong-password")
            .await
            .assert_redirect_back_with_errors(&["email"]);
    }
    sign_in(&app, "password").await.assert_too_many_requests();

    app.travel(61.seconds());
    sign_in(&app, "password").await.assert_redirect_to("/dashboard");

    Ok(())
}
