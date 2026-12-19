use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_chosen_font_is_set_on_the_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/appearance")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_dont_see("dyslexic-font");
    app.get("/settings/appearance")
        .cookie("font", "opendyslexic")
        .acting_as(&user)
        .await
        .assert_see("dyslexic-font");

    Ok(())
}

#[laravel::test]
async fn the_chosen_text_size_is_set_on_the_page_and_others_ignored(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/appearance")
        .cookie("text_size", "larger")
        .acting_as(&user)
        .await
        .assert_see("text-scale-larger");
    app.get("/settings/appearance")
        .cookie("text_size", "huge\" onload=\"x")
        .acting_as(&user)
        .await
        .assert_dont_see("text-scale-");

    Ok(())
}
