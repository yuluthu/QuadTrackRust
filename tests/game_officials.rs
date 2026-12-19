use app::models::{
    Club, ClubUser, Event, EventRoster, Game, GameOfficial, RefereeTest, Role, Team, User, UserRefereeTest, UserRole,
};
use app::support::venue;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::DateTime;
use serde_json::Value;

const HEAD: i32 = 1;
const SCOREKEEPER: i32 = 5;

struct Setup {
    admin: User,
    referee: User,
    event: Event,
    home: Team,
    away: Team,
    game: Game,
}

impl Setup {
    fn url(&self, game: Option<&Game>, rest: &str) -> String {
        format!(
            "/api/events/{}/games/{}/officials{rest}",
            self.event.id,
            game.unwrap_or(&self.game).id
        )
    }
}

async fn event(name: &str) -> laravel::Result<Event> {
    let today = venue::now()?.date();

    create!(Event {
        name,
        event_type: 1,
        date_start: today,
        date_end: today
    })
    .await
}

async fn make_game(event: &Event, a: &Team, b: &Team, start: &str) -> laravel::Result<Game> {
    let start: DateTime = start.parse()?;

    create!(Game {
        event_id: event.id,
        team_a_id: a.id,
        team_b_id: b.id,
        start_time: start
    })
    .await
}

async fn setup() -> laravel::Result<Setup> {
    let event = event("Cup").await?;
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
        referee: create!(User::factory() { name: "Rae Ref" }).await?,
        game: make_game(&event, &home, &away, "2026-12-12T10:00").await?,
        event,
        home,
        away,
    })
}

async fn assign(
    app: &Application,
    s: &Setup,
    me: &User,
    user: &User,
    position: i32,
    slot: i32,
    game: Option<&Game>,
) -> TestResponse {
    app.put(s.url(game, &format!("/{position}/{slot}")))
        .json(json!({ "user_id": user.id }))
        .acting_as(me)
        .await
}

async fn pass(user: &User, test: i64) -> laravel::Result<()> {
    create!(UserRefereeTest {
        user_id: user.id,
        referee_test_id: test
    })
    .await?;

    Ok(())
}

fn keyed(list: &Value, id: i64) -> Value {
    list.as_array()
        .into_iter()
        .flatten()
        .find(|item| item["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

#[laravel::test]
async fn everyone_sees_officials_but_only_event_admins_change_them(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    // Seeded directly, so the read below is a signed-out guest's...
    create!(GameOfficial {
        game_id: s.game.id,
        user_id: s.referee.id,
        position: HEAD,
        slot: 1
    })
    .await?;

    app.get(s.url(None, ""))
        .await
        .assert_json(json!({ "canEdit": false, "choices": [] }))
        .assert_json_path("officials.0.name", "Rae Ref")
        .assert_json_count_at("positions", 6);

    let player = User::factory().create().await?;
    assign(&app, &s, &player, &player, SCOREKEEPER, 1, None)
        .await
        .assert_forbidden();

    let event_admin = User::factory().create().await?;
    create!(UserRole {
        user_id: event_admin.id,
        role_id: Role::EVENT_ADMIN,
        event_id: s.event.id
    })
    .await?;
    assign(&app, &s, &event_admin, &player, SCOREKEEPER, 1, None)
        .await
        .assert_no_content();
    app.delete(s.url(None, &format!("/{SCOREKEEPER}/1")))
        .acting_as(&event_admin)
        .await
        .assert_no_content();

    Ok(())
}

#[laravel::test]
async fn a_position_needs_its_test_and_a_slot_that_exists(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    assign(&app, &s, &s.admin, &s.referee, HEAD, 1, None)
        .await
        .assert_unprocessable()
        .assert_json_path("errors.user_id.0", "Rae Ref hasn't passed the Head referee test.");

    // Scorekeepers need no test; there are only two of them...
    assign(&app, &s, &s.admin, &s.referee, SCOREKEEPER, 2, None)
        .await
        .assert_no_content();
    assign(&app, &s, &s.admin, &s.referee, SCOREKEEPER, 3, None)
        .await
        .assert_not_found();
    assign(&app, &s, &s.admin, &s.referee, 99, 1, None)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn players_in_the_game_and_people_already_officiating_it_are_refused(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    create!(EventRoster {
        event_id: s.event.id,
        team_id: s.away.id,
        user_id: s.referee.id
    })
    .await?;
    assign(&app, &s, &s.admin, &s.referee, SCOREKEEPER, 1, None)
        .await
        .assert_unprocessable();
    app.get(s.url(None, ""))
        .acting_as(&s.admin)
        .await
        .assert_json_missing(json!({ "name": "Rae Ref" }));

    let other = User::factory().create().await?;
    assign(&app, &s, &s.admin, &other, SCOREKEEPER, 1, None)
        .await
        .assert_no_content();
    assign(&app, &s, &s.admin, &other, SCOREKEEPER, 2, None)
        .await
        .assert_unprocessable()
        .assert_json_path(
            "errors.user_id.0",
            format!("{} is already officiating this game.", other.name),
        );

    Ok(())
}

#[laravel::test]
async fn double_bookings_within_fifty_minutes_are_flagged_not_blocked(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let player = User::factory().create().await?;
    let third = create!(Team {
        name: "Third",
        club_id: 0
    })
    .await?;
    let fourth = create!(Team {
        name: "Fourth",
        club_id: 0
    })
    .await?;

    // Another event's game 50 minutes later: Rae officiates it, the player plays in it...
    let other_event = event("Other").await?;
    let clash = make_game(&other_event, &third, &fourth, "2026-12-12T10:50").await?;
    create!(GameOfficial {
        game_id: clash.id,
        user_id: s.referee.id,
        position: SCOREKEEPER,
        slot: 1
    })
    .await?;
    create!(EventRoster {
        event_id: other_event.id,
        team_id: third.id,
        user_id: player.id
    })
    .await?;

    // 51 minutes earlier is far enough away...
    let clear = make_game(&s.event, &third, &fourth, "2026-12-12T09:09").await?;
    create!(GameOfficial {
        game_id: clear.id,
        user_id: player.id,
        position: SCOREKEEPER,
        slot: 1
    })
    .await?;

    assign(&app, &s, &s.admin, &s.referee, SCOREKEEPER, 1, None)
        .await
        .assert_no_content();
    assign(&app, &s, &s.admin, &player, SCOREKEEPER, 2, None)
        .await
        .assert_no_content();

    let officials = app.get(s.url(None, "")).await.json()["officials"].clone();
    assert_eq!(
        keyed(&officials, s.referee.id)["warnings"],
        json!(["Conflict: officiating Third v Fourth at 10:50"])
    );
    assert_eq!(
        keyed(&officials, player.id)["warnings"],
        json!(["Conflict: playing for Third at 10:50"])
    );

    Ok(())
}

#[laravel::test]
async fn changes_after_scheduling_are_flagged(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    pass(&s.referee, RefereeTest::HEAD_REFEREE).await?;
    assign(&app, &s, &s.admin, &s.referee, HEAD, 1, None)
        .await
        .assert_no_content();

    UserRefereeTest::query()
        .filter(UserRefereeTest::user_id.eq(s.referee.id))
        .delete()
        .await?;
    create!(EventRoster {
        event_id: s.event.id,
        team_id: s.home.id,
        user_id: s.referee.id
    })
    .await?;

    app.get(s.url(None, "")).await.assert_json_path(
        "officials.0.warnings",
        json!([
            "Now on Home's roster for this game",
            "Hasn't passed the Head referee test"
        ]),
    );

    Ok(())
}

#[laravel::test]
async fn choices_put_people_officiating_at_this_event_first(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let alice = create!(User::factory() { name: "Alice" }).await?;
    let zoe = create!(User::factory() { name: "Zoe" }).await?;
    pass(&zoe, RefereeTest::FLAG_REFEREE).await?;
    let later = make_game(&s.event, &s.away, &s.home, "2026-12-12T15:00").await?;
    create!(GameOfficial {
        game_id: later.id,
        user_id: zoe.id,
        position: SCOREKEEPER,
        slot: 1
    })
    .await?;

    // Zoe plays for another team at this event, from a club...
    let club = create!(Club {
        name: "Zoe club",
        club_type: 1,
        active: true
    })
    .await?;
    let third = create!(Team {
        name: "Third",
        club_id: club.id
    })
    .await?;
    create!(EventRoster {
        event_id: s.event.id,
        team_id: third.id,
        user_id: zoe.id
    })
    .await?;
    create!(ClubUser {
        club_id: club.id,
        user_id: zoe.id
    })
    .await?;

    let choices = app.get(s.url(None, "")).acting_as(&s.admin).await.json()["choices"].clone();
    let choices = choices.as_array().cloned().unwrap_or_default();

    assert_eq!(
        choices[0],
        json!({
            "id": zoe.id,
            "name": "Zoe",
            "team": "Third",
            "club": "Zoe club",
            "conflict_club": null,
            "tests": [RefereeTest::FLAG_REFEREE],
            "officiating_here": true,
            "warnings": [],
        })
    );
    // Everyone else follows, still in name order; the other users here have random names...
    let rest = &choices[1..];
    assert!(rest.iter().any(|choice| choice["id"] == alice.id));
    assert!(rest.iter().all(|choice| choice["officiating_here"] == false));
    let names: Vec<String> = rest
        .iter()
        .map(|choice| choice["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    let mut sorted = names.clone();
    sorted.sort_by_key(|name| name.to_lowercase());
    assert_eq!(names, sorted);

    Ok(())
}

#[laravel::test]
async fn members_of_a_playing_club_are_flagged_as_a_possible_conflict(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let club = create!(Club {
        name: "Home club",
        club_type: 1,
        active: true
    })
    .await?;
    let mut home = Team::find(s.home.id).await?.expect("the team exists");
    update!(home { club_id: club.id }).await?;
    create!(ClubUser {
        club_id: club.id,
        user_id: s.referee.id
    })
    .await?;

    let choices = app.get(s.url(None, "")).acting_as(&s.admin).await.json()["choices"].clone();

    assert_eq!(keyed(&choices, s.referee.id)["conflict_club"], json!("Home club"));
    assert_eq!(keyed(&choices, s.admin.id)["conflict_club"], Value::Null);
    // Only a warning: they can still be scheduled, and stay flagged once they are...
    assign(&app, &s, &s.admin, &s.referee, SCOREKEEPER, 1, None)
        .await
        .assert_no_content();
    app.get(s.url(None, ""))
        .await
        .assert_json_path("officials.0.conflict_club", "Home club");

    Ok(())
}

#[laravel::test]
async fn event_admins_see_everyone_who_could_officiate(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    pass(&s.referee, RefereeTest::FLAG_REFEREE).await?;
    pass(&s.referee, RefereeTest::HEAD_REFEREE).await?;
    create!(EventRoster {
        event_id: s.event.id,
        team_id: s.home.id,
        user_id: s.referee.id
    })
    .await?;
    let later = make_game(&s.event, &s.away, &s.home, "2026-12-12T15:00").await?;
    create!(GameOfficial {
        game_id: later.id,
        user_id: s.referee.id,
        position: HEAD,
        slot: 1
    })
    .await?;
    let url = format!("/api/events/{}/officials", s.event.id);

    app.get(&url).acting_as(&s.referee).await.assert_forbidden();

    let response = app.get(&url).acting_as(&s.admin).await;
    response.assert_json_count_at("tests", 3);
    let people = response.json()["people"].clone();
    assert_eq!(
        keyed(&people, s.referee.id),
        json!({
            "id": s.referee.id,
            "name": "Rae Ref",
            "team": "Home",
            "club": null,
            "tests": [RefereeTest::HEAD_REFEREE, RefereeTest::FLAG_REFEREE],
            "scheduled": 1,
        })
    );
    assert_eq!(keyed(&people, s.admin.id)["scheduled"], json!(0));

    Ok(())
}

#[laravel::test]
async fn users_set_their_own_referee_tests(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let profile = |tests: Option<Vec<i64>>| {
        let mut body = json!({ "name": s.referee.name, "email": s.referee.email });
        if let Some(tests) = tests {
            body["tests"] = json!(tests);
        }
        app.patch("/settings/profile").json(body).acting_as(&s.referee)
    };

    profile(Some(vec![RefereeTest::HEAD_REFEREE, RefereeTest::FLAG_REFEREE]))
        .await
        .assert_redirect_to("/settings/profile");
    app.get("/settings/profile")
        .acting_as(&s.referee)
        .await
        .assert_inertia()
        .equals(
            "refereeTests.0",
            json!({ "id": RefereeTest::HEAD_REFEREE, "name": "Head referee", "passed": true }),
        )
        .equals("refereeTests.1.passed", false);
    let mut passed: Vec<i64> = UserRefereeTest::query()
        .filter(UserRefereeTest::user_id.eq(s.referee.id))
        .get()
        .await?
        .iter()
        .map(|test| test.referee_test_id)
        .collect();
    passed.sort();
    assert_eq!(passed, [RefereeTest::HEAD_REFEREE, RefereeTest::FLAG_REFEREE]);

    profile(None).await.assert_redirect_to("/settings/profile");
    assert!(
        !UserRefereeTest::query()
            .filter(UserRefereeTest::user_id.eq(s.referee.id))
            .exists()
            .await?
    );

    profile(Some(vec![99])).await.assert_invalid(&["tests.0"]);

    Ok(())
}
