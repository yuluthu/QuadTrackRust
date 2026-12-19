use app::models::{Event, EventRoster, Game, GameOfficial, Team, User};
use app::support::venue;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::DateTime;
use serde_json::Value;

async fn team(name: &str) -> laravel::Result<Team> {
    create!(Team { name, club_id: 0 }).await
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

async fn game(event: &Event, a: &Team, b: &Team, start: DateTime) -> laravel::Result<Game> {
    create!(Game {
        event_id: event.id,
        team_a_id: a.id,
        team_b_id: b.id,
        start_time: start
    })
    .await
}

#[laravel::test]
async fn games_from_every_event_show_with_their_events_in_order(app: Application) -> laravel::Result<()> {
    let (home, away) = (team("Home").await?, team("Away").await?);
    let (later, sooner) = (event("Later cup").await?, event("Sooner cup").await?);
    let now = venue::clock()?;

    let first = game(&sooner, &home, &away, now.checked_add(1.hour())?).await?;
    let second = game(&later, &home, &away, now.checked_add(2.hours())?).await?;
    game(&sooner, &home, &away, now.checked_sub(5.hours())?).await?; // long over: left off

    let response = app.get("/api/board").await;
    response
        .assert_ok()
        .assert_json_path(
            "events",
            json!([{ "id": sooner.id, "name": "Sooner cup" }, { "id": later.id, "name": "Later cup" }]),
        )
        .assert_json_path(
            "fixtures.0.when",
            first.start_time.strftime("%a %-d %b · %H:%M").to_string(),
        );

    let fixtures = response.json()["fixtures"].as_array().cloned().unwrap_or_default();
    let column = |key: &str| fixtures.iter().map(|fixture| fixture[key].clone()).collect::<Vec<_>>();
    assert_eq!(column("game_id"), [json!(first.id), json!(second.id)]);
    assert_eq!(column("event_id"), [json!(sooner.id), json!(later.id)]);
    assert_eq!(column("pitch"), [json!(1), json!(1)]);

    Ok(())
}

#[laravel::test]
async fn the_roster_board_shows_only_the_players_own_games_at_each_event(app: Application) -> laravel::Result<()> {
    let player = User::factory().create().await?;
    let (mine, other, third) = (team("Mine").await?, team("Other").await?, team("Third").await?);
    let (cup, league) = (event("Cup").await?, event("League").await?);
    create!(EventRoster {
        event_id: cup.id,
        team_id: mine.id,
        user_id: player.id
    })
    .await?;
    let soon = venue::clock()?.checked_add(1.hour())?;

    let shown = game(&cup, &other, &mine, soon).await?;
    game(&cup, &other, &third, soon).await?; // not their team
    game(&league, &mine, &other, soon).await?; // their team, but not rostered at this event
    let refereeing = game(&league, &other, &third, soon).await?;
    create!(GameOfficial {
        game_id: refereeing.id,
        user_id: player.id,
        position: 1,
        slot: 1
    })
    .await?;

    let response = app.get("/api/board?roster=1").acting_as(&player).await;
    let fixtures = response.json()["fixtures"].as_array().cloned().unwrap_or_default();
    let column = |key: &str| fixtures.iter().map(|fixture| fixture[key].clone()).collect::<Vec<_>>();
    assert_eq!(column("game_id"), [json!(shown.id), json!(refereeing.id)]);
    assert_eq!(column("role"), [json!("Playing for Mine"), json!("Head referee")]);
    response
        .assert_json_path("events.0.name", "Cup")
        .assert_json_path("events.1.name", "League");

    // The public board shows everything, with no role...
    app.get("/api/board")
        .await
        .assert_json_count_at("fixtures", 4)
        .assert_json_path("fixtures.0.role", Value::Null);

    Ok(())
}
