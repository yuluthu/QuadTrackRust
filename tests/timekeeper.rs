use app::models::{Event, Game, Role, Team, User};
use app::support::venue;
use laravel::model::create;
use laravel::testing::prelude::*;

struct Setup {
    admin: User,
    sam: User,
    alex: User,
    event: Event,
    game: Game,
}

impl Setup {
    fn url(&self, rest: &str) -> String {
        format!("/api/events/{}/games/{}{rest}", self.event.id, self.game.id)
    }
}

async fn setup() -> laravel::Result<Setup> {
    let today = venue::now()?.date();
    let event = create!(Event {
        name: "Test event",
        event_type: 1,
        date_start: today,
        date_end: today
    })
    .await?;
    let home = create!(Team {
        name: "Home",
        club_id: 0
    })
    .await?;
    let away = create!(Team {
        name: "Away",
        club_id: 0
    })
    .await?;

    Ok(Setup {
        admin: User::factory().with_role(Role::SITE_ADMIN).create().await?,
        sam: User::factory().create().await?,
        alex: User::factory().create().await?,
        game: create!(Game {
            event_id: event.id,
            team_a_id: home.id,
            team_b_id: away.id,
            start_time: venue::clock()?
        })
        .await?,
        event,
    })
}

async fn claim(app: &Application, s: &Setup, user: &User, code: &str) -> laravel::testing::TestResponse {
    app.post(s.url("/timekeeper"))
        .json(json!({ "code": code }))
        .acting_as(user)
        .await
}

async fn start_clock(app: &Application, s: &Setup, user: &User) -> laravel::testing::TestResponse {
    app.put(s.url("/clock"))
        .json(json!({ "elapsed": 0, "running": true }))
        .acting_as(user)
        .await
}

#[laravel::test]
async fn every_game_gets_a_six_character_code(_app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let code = &s.game.timekeeper_code;

    assert_eq!(code.len(), 6);
    assert!(
        code.chars().all(|c| "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(c)),
        "{code}"
    );

    Ok(())
}

#[laravel::test]
async fn only_admins_are_sent_the_code(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let event_url = format!("/api/events/{}", s.event.id);

    app.get(s.url(""))
        .acting_as(&s.sam)
        .await
        .assert_json(json!({ "canEdit": false, "canClaim": true, "timekeeper": null }));
    app.get(&event_url)
        .acting_as(&s.sam)
        .await
        .assert_json_missing_path("games.0.timekeeper_code");

    app.get(s.url("")).acting_as(&s.admin).await.assert_json(
        json!({ "canEdit": true, "canClaim": false, "timekeeper": { "code": s.game.timekeeper_code, "name": null } }),
    );
    app.get(&event_url)
        .acting_as(&s.admin)
        .await
        .assert_json_path("games.0.timekeeper_code", s.game.timekeeper_code.as_str());

    Ok(())
}

#[laravel::test]
async fn a_wrong_code_gives_nothing(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    claim(&app, &s, &s.sam, "WRONG1")
        .await
        .assert_status(422)
        .assert_json_path("errors.code.0", "That code isn't right.");
    start_clock(&app, &s, &s.sam).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn the_code_holder_timekeeps_and_nobody_else_can(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let code = &s.game.timekeeper_code;

    // Typed as it might be copied off paper...
    let typed = format!("{}-{}", &code[..3], &code[3..]).to_lowercase();
    claim(&app, &s, &s.sam, &typed).await.assert_no_content();

    // A refresh or another device: access comes from the account, not the page...
    app.get(s.url(""))
        .acting_as(&s.sam)
        .await
        .assert_json(json!({ "canEdit": true, "canClaim": false }));
    start_clock(&app, &s, &s.sam).await.assert_no_content();

    app.get(s.url(""))
        .acting_as(&s.alex)
        .await
        .assert_json(json!({ "canEdit": false, "canClaim": false }));
    claim(&app, &s, &s.alex, code).await.assert_status(422);
    start_clock(&app, &s, &s.alex).await.assert_forbidden();

    app.get(s.url(""))
        .acting_as(&s.admin)
        .await
        .assert_json_path("timekeeper.name", s.sam.name.as_str());
    start_clock(&app, &s, &s.admin).await.assert_no_content();

    Ok(())
}

#[laravel::test]
async fn the_code_holder_loses_edit_rights_two_hours_after_kick_off(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    claim(&app, &s, &s.sam, &s.game.timekeeper_code)
        .await
        .assert_no_content();
    start_clock(&app, &s, &s.sam).await.assert_no_content();

    app.travel(119.minutes());
    start_clock(&app, &s, &s.sam).await.assert_no_content();

    app.travel(2.minutes());
    start_clock(&app, &s, &s.sam).await.assert_forbidden();
    app.get(s.url(""))
        .acting_as(&s.sam)
        .await
        .assert_json(json!({ "canEdit": false, "canClaim": false }));
    start_clock(&app, &s, &s.admin).await.assert_no_content();

    Ok(())
}

#[laravel::test]
async fn an_admin_unlock_lets_someone_new_take_over_with_the_same_code(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let code = &s.game.timekeeper_code;

    claim(&app, &s, &s.sam, code).await.assert_no_content();

    app.delete(s.url("/timekeeper"))
        .acting_as(&s.sam)
        .await
        .assert_forbidden();
    app.delete(s.url("/timekeeper"))
        .acting_as(&s.admin)
        .await
        .assert_no_content();

    start_clock(&app, &s, &s.sam).await.assert_forbidden();
    claim(&app, &s, &s.alex, code).await.assert_no_content();
    start_clock(&app, &s, &s.alex).await.assert_no_content();

    Ok(())
}

#[laravel::test]
async fn guests_get_no_code_box(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    app.get(s.url(""))
        .await
        .assert_json(json!({ "canEdit": false, "canClaim": false, "timekeeper": null }));
    app.post(s.url("/timekeeper"))
        .json(json!({ "code": s.game.timekeeper_code }))
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn the_code_holder_cannot_change_game_events_after_two_hours_either(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    claim(&app, &s, &s.sam, &s.game.timekeeper_code)
        .await
        .assert_no_content();
    start_clock(&app, &s, &s.sam).await.assert_no_content();
    let card = json!({ "type": "card", "card": "yellow", "team_id": s.game.team_a_id, "minute": 1, "second": 0 });
    let add = || app.post(s.url("/events")).json(card.clone()).acting_as(&s.sam);

    let added = add().await;
    added.assert_created();
    let url = s.url(&format!("/events/{}", added.json()["id"]));
    let edit = || app.patch(&url).json(json!({ "reason": "Tripping" })).acting_as(&s.sam);
    edit().await.assert_ok();

    app.travel(121.minutes());
    add().await.assert_forbidden();
    edit().await.assert_forbidden();
    app.post(format!("{url}/release"))
        .acting_as(&s.sam)
        .await
        .assert_forbidden();
    app.delete(&url).acting_as(&s.sam).await.assert_forbidden();

    // An admin still can...
    app.delete(&url).acting_as(&s.admin).await.assert_no_content();

    Ok(())
}

#[laravel::test]
async fn codes_can_be_tried_five_times_a_minute(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    app.freeze_time();

    for _ in 0..5 {
        claim(&app, &s, &s.sam, "WRONG1").await.assert_unprocessable();
    }
    // Even the right code has to wait...
    claim(&app, &s, &s.sam, &s.game.timekeeper_code)
        .await
        .assert_too_many_requests();

    app.travel(61.seconds());
    claim(&app, &s, &s.sam, &s.game.timekeeper_code)
        .await
        .assert_no_content();

    Ok(())
}
