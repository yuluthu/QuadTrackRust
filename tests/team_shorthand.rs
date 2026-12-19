use app::models::{Club, Role, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

#[laravel::test]
async fn a_team_keeps_an_optional_shorthand_name(app: Application) -> laravel::Result<()> {
    let admin = User::factory().with_role(Role::SITE_ADMIN).create().await?;
    let club = create!(Club {
        name: "Southampton Quadball Club",
        club_type: 1,
        active: true
    })
    .await?;
    let details =
        |shorthand: Value| json!({ "name": "Southampton Firsts", "club_id": club.id, "shorthand_name": shorthand });

    app.post("/api/teams")
        .json(details(json!("Soton")))
        .acting_as(&admin)
        .await
        .assert_created()
        .assert_json_path("shorthand_name", "Soton");
    let team = Team::query().first().await?.expect("the team was created");

    app.get("/api/teams")
        .acting_as(&admin)
        .await
        .assert_json_path("teams.0.shorthand_name", "Soton");
    app.get(format!("/api/clubs/{}", club.id))
        .acting_as(&admin)
        .await
        .assert_json_path("teams.0.shorthand_name", "Soton");

    // Cleared, it goes back to null so screen readers use the initials...
    app.patch(format!("/api/teams/{}", team.id))
        .json(details(json!("")))
        .acting_as(&admin)
        .await
        .assert_no_content();
    assert_eq!(Team::find(team.id).await?.and_then(|team| team.shorthand_name), None);

    app.patch(format!("/api/teams/{}", team.id))
        .json(details(json!("a".repeat(21))))
        .acting_as(&admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["shorthand_name"]);

    Ok(())
}
