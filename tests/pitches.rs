use app::models::{Event, EventTeam, Role, Team, User};
use app::support::venue;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

struct Setup {
    admin: User,
    event: Event,
    teams: Vec<Team>,
}

async fn setup() -> laravel::Result<Setup> {
    let admin = User::factory().with_role(Role::SITE_ADMIN).create().await?;
    let today = venue::now()?.date();
    let event = create!(Event {
        name: "Pitch Cup",
        event_type: 1,
        date_start: today,
        date_end: today.checked_add(1.day())?,
        pitches: 2,
    })
    .await?;

    let mut teams = Vec::new();
    for name in ["North", "South", "East", "West"] {
        let team = create!(Team { name, club_id: 0 }).await?;
        create!(EventTeam {
            event_id: event.id,
            team_id: team.id,
            active: true
        })
        .await?;
        teams.push(team);
    }

    Ok(Setup { admin, event, teams })
}

fn tomorrow_at(time: &str) -> laravel::Result<String> {
    Ok(format!("{}T{time}", venue::now()?.date().checked_add(1.day())?))
}

async fn add_game(
    app: &Application,
    setup: &Setup,
    a: usize,
    b: usize,
    time: &str,
    pitch: i32,
) -> laravel::Result<TestResponse> {
    Ok(app
        .post(format!("/api/events/{}/games", setup.event.id))
        .json(json!({
            "team_a_id": setup.teams[a].id,
            "team_b_id": setup.teams[b].id,
            "start_time": tomorrow_at(time)?,
            "pitch": pitch,
        }))
        .acting_as(&setup.admin)
        .await)
}

#[laravel::test]
async fn a_pitch_holds_one_game_per_slot(app: Application) -> laravel::Result<()> {
    let setup = setup().await?;

    let first = add_game(&app, &setup, 0, 1, "10:00", 1).await?;
    first.assert_created().assert_json_path("pitch", 1);

    // Same pitch, same slot (exact or overlapping): refused...
    add_game(&app, &setup, 2, 3, "10:00", 1)
        .await?
        .assert_unprocessable()
        .assert_invalid(&["pitch"]);
    add_game(&app, &setup, 2, 3, "10:30", 1)
        .await?
        .assert_unprocessable()
        .assert_invalid(&["pitch"]);
    // Another pitch, or the next slot: fine...
    add_game(&app, &setup, 2, 3, "10:00", 2).await?.assert_created();
    add_game(&app, &setup, 2, 3, "10:50", 1).await?.assert_created();
    // Past the event's pitches: refused...
    add_game(&app, &setup, 0, 2, "12:00", 3)
        .await?
        .assert_unprocessable()
        .assert_invalid(&["pitch"]);

    // Saving a game in its own slot doesn't clash with itself...
    app.patch(format!("/api/events/{}/games/{}", setup.event.id, first.json()["id"]))
        .json(json!({
            "team_a_id": setup.teams[1].id,
            "team_b_id": setup.teams[0].id,
            "start_time": tomorrow_at("10:00")?,
            "pitch": 1,
        }))
        .acting_as(&setup.admin)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn pitches_cannot_drop_below_a_pitch_in_use(app: Application) -> laravel::Result<()> {
    let setup = setup().await?;
    add_game(&app, &setup, 0, 1, "10:00", 2).await?.assert_created();
    let today = venue::now()?.date();

    let update = |pitches: i32| {
        app.patch(format!("/api/events/{}", setup.event.id))
            .json(json!({
                "name": "Pitch Cup",
                "event_type": 1,
                "date_start": today.to_string(),
                "date_end": today.checked_add(1.day()).map(|day| day.to_string()).unwrap_or_default(),
                "pitches": pitches,
                "timeouts": 1,
            }))
            .acting_as(&setup.admin)
    };

    update(1).await.assert_unprocessable().assert_invalid(&["pitches"]);
    update(4).await.assert_no_content();
    assert_eq!(Event::find(setup.event.id).await?.map(|event| event.pitches), Some(4));

    Ok(())
}
