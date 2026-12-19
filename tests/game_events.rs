use app::events::GameUpdated;
use app::models::{Event, EventRoster, EventTeam, Game, GameEvent, Role, Team, User};
use app::support::venue;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{broadcast, event};
use serde_json::Value;

struct Setup {
    admin: User,
    player: User,
    event: Event,
    team: Team,
    game: Game,
}

impl Setup {
    fn game_url(&self, rest: &str) -> String {
        format!("/api/events/{}/games/{}{rest}", self.event.id, self.game.id)
    }

    fn url(&self, game_event: i64) -> String {
        self.game_url(&format!("/events/{game_event}"))
    }

    async fn record(&self, type_id: i32) -> laravel::Result<GameEvent> {
        create!(GameEvent {
            game_id: self.game.id,
            team_id: self.team.id,
            type_id
        })
        .await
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
    let team = create!(Team {
        name: "Home",
        club_id: 0
    })
    .await?;
    let away = create!(Team {
        name: "Away",
        club_id: 0
    })
    .await?;
    let game = create!(Game {
        event_id: event.id,
        team_a_id: team.id,
        team_b_id: away.id,
        start_time: venue::clock()?
    })
    .await?;
    let player = create!(User::factory() { name: "Rostered Player" }).await?;
    create!(EventTeam {
        event_id: event.id,
        team_id: team.id,
        active: true
    })
    .await?;
    create!(EventRoster {
        event_id: event.id,
        team_id: team.id,
        user_id: player.id,
        shirt_number: 7
    })
    .await?;

    Ok(Setup {
        admin: User::factory().with_role(Role::SITE_ADMIN).create().await?,
        player,
        event,
        team,
        game,
    })
}

async fn post(app: &Application, s: &Setup, body: Value) -> TestResponse {
    app.post(s.game_url("/events")).json(body).acting_as(&s.admin).await
}

async fn game(app: &Application, s: &Setup) -> Value {
    app.get(s.game_url("")).await.json()
}

#[laravel::test]
async fn each_team_gets_the_events_timeouts_a_game(app: Application) -> laravel::Result<()> {
    let _events = event::fake();
    let s = setup().await?;
    let timeout = |team: i64| {
        post(
            &app,
            &s,
            json!({ "type": "timeout", "team_id": team, "minute": 5, "second": 0 }),
        )
    };

    // One each by default...
    let first = timeout(s.team.id).await;
    first.assert_created();
    timeout(s.team.id)
        .await
        .assert_unprocessable()
        .assert_json_path("errors.type.0", "That team has no timeouts left.");
    timeout(s.game.team_b_id).await.assert_created();

    // A timeout removed as a mistake gives the team it back...
    let first_id = first.json()["id"].as_i64().unwrap_or_default();
    app.delete(s.url(first_id))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    timeout(s.team.id).await.assert_created();

    // An event that allows more...
    let mut record = Event::find(s.event.id).await?.expect("the event exists");
    update!(record { timeouts: 3 }).await?;
    app.get(s.game_url("")).await.assert_json_path("event.timeouts", 3);
    timeout(s.team.id).await.assert_created();
    timeout(s.team.id).await.assert_created();
    timeout(s.team.id).await.assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn stats_give_each_player_the_team_they_played_for(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    create!(GameEvent {
        game_id: s.game.id,
        team_id: s.team.id,
        player_id: s.player.id,
        type_id: GameEvent::GOAL
    })
    .await?;

    app.get(format!("/api/events/{}/stats", s.event.id))
        .acting_as(&s.admin)
        .await
        .assert_ok()
        .assert_json_path("players.0.name", "Rostered Player")
        .assert_json_path("players.0.team_name", "Home");

    Ok(())
}

#[laravel::test]
async fn a_roster_shirt_number_credits_that_player(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let goal = s.record(GameEvent::GOAL).await?;

    app.patch(s.url(goal.id))
        .json(json!({ "player_id": null, "shirt_number": 7, "player_name": "Ignored" }))
        .acting_as(&s.admin)
        .await
        .assert_ok()
        .assert_json(json!({ "player_id": s.player.id, "player_name": "Rostered Player", "shirt_number": 7 }));

    Ok(())
}

#[laravel::test]
async fn an_unknown_shirt_number_keeps_the_typed_name(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let goal = s.record(GameEvent::GOAL).await?;

    app.patch(s.url(goal.id))
        .json(json!({ "player_id": null, "shirt_number": 12, "player_name": "Guest Player" }))
        .acting_as(&s.admin)
        .await
        .assert_ok()
        .assert_json(json!({ "player_id": null, "player_name": "Guest Player", "shirt_number": 12 }));

    Ok(())
}

#[laravel::test]
async fn a_reason_is_kept_on_cards_only(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let card = s.record(GameEvent::YELLOW_CARD).await?;
    let goal = s.record(GameEvent::GOAL).await?;

    app.patch(s.url(card.id))
        .json(json!({ "reason": "Dangerous tackle" }))
        .acting_as(&s.admin)
        .await
        .assert_ok()
        .assert_json(json!({ "reason": "Dangerous tackle" }));

    app.patch(s.url(goal.id))
        .json(json!({ "reason": "Not a card" }))
        .acting_as(&s.admin)
        .await
        .assert_ok()
        .assert_json(json!({ "reason": null }));

    Ok(())
}

#[laravel::test]
async fn nudging_the_clock_leaves_run_time_alone(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    app.freeze_time();
    let clock = s.game_url("/clock");

    app.put(&clock)
        .json(json!({ "elapsed": 0, "running": true }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    app.travel(30.seconds());
    // Wind the game clock back to 0:00 while it runs...
    app.put(&clock)
        .json(json!({ "elapsed": 0, "running": true }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();

    let game = Game::find(s.game.id).await?.expect("the game exists");
    assert_eq!(game.clock_elapsed, 0);
    assert_eq!(game.clock_run_ms, 30_000);

    Ok(())
}

#[laravel::test]
async fn releasing_a_card_stamps_the_run_time_once(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let card = s.record(GameEvent::BLUE_CARD).await?;
    let release = format!("{}/release", s.url(card.id));

    let mut game = Game::find(s.game.id).await?.expect("the game exists");
    update!(game { clock_run_ms: 45_000 }).await?;
    app.post(&release).acting_as(&s.admin).await.assert_no_content();
    update!(game { clock_run_ms: 50_000 }).await?;
    app.post(&release).acting_as(&s.admin).await.assert_no_content();

    assert_eq!(
        GameEvent::find(card.id).await?.and_then(|card| card.released_second),
        Some(45)
    );

    Ok(())
}

#[laravel::test]
async fn only_cards_can_be_released(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let goal = s.record(GameEvent::GOAL).await?;

    app.post(format!("{}/release", s.url(goal.id)))
        .acting_as(&s.admin)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_player_from_another_team_is_refused(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let goal = s.record(GameEvent::GOAL).await?;
    let stranger = User::factory().create().await?;

    app.patch(s.url(goal.id))
        .json(json!({ "player_id": stranger.id }))
        .acting_as(&s.admin)
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn only_admins_can_edit_game_events(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let goal = s.record(GameEvent::GOAL).await?;

    app.patch(s.url(goal.id))
        .json(json!({ "shirt_number": 7 }))
        .acting_as(&s.player)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn editing_or_releasing_tells_other_screens(app: Application) -> laravel::Result<()> {
    let events = event::fake().only::<GameUpdated>();
    let s = setup().await?;
    let card = s.record(GameEvent::YELLOW_CARD).await?;

    app.patch(s.url(card.id))
        .json(json!({ "reason": "Late tackle" }))
        .acting_as(&s.admin)
        .await
        .assert_ok();
    app.post(format!("{}/release", s.url(card.id)))
        .acting_as(&s.admin)
        .await
        .assert_no_content();

    events.assert_dispatched_times::<GameUpdated>(2);

    Ok(())
}

#[laravel::test]
async fn a_scorers_own_screen_is_left_out_of_its_event_broadcast(app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let s = setup().await?;

    app.post(s.game_url("/events"))
        .header("X-Socket-ID", "123.456")
        .json(json!({ "type": "goal", "team_id": s.team.id, "minute": 5, "second": 0 }))
        .acting_as(&s.admin)
        .await
        .assert_created();
    // The clock's own screen still needs the update...
    app.put(s.game_url("/clock"))
        .header("X-Socket-ID", "123.456")
        .json(json!({ "elapsed": 0, "running": true }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();

    let sockets: Vec<_> = broadcasts
        .broadcast_named("GameUpdated")
        .into_iter()
        .map(|record| record.socket)
        .collect();
    assert_eq!(sockets, [Some("123.456".to_owned()), None]);

    Ok(())
}

#[laravel::test]
async fn a_flag_catch_sets_the_target_and_the_game_ends_on_it(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let (home, away) = (s.team.id, s.game.team_b_id);
    let record = async |team: i64, kind: &str| {
        let response = post(
            &app,
            &s,
            json!({ "type": kind, "team_id": team, "player_id": "", "minute": 25, "second": 0 }),
        )
        .await;
        response.assert_created();
        response.json()["id"].as_i64().unwrap_or_default()
    };

    // Away leads 3-0; the catch levels it at 3-3, so play goes on to 3 more than away had: 6...
    for _ in 0..3 {
        record(away, "goal").await;
    }
    record(home, "flag_catch").await;
    assert_eq!(game(&app, &s).await["targetScore"], json!(6));
    assert_eq!(game(&app, &s).await["game"]["finished"], json!(false));

    record(home, "goal").await;
    record(home, "goal").await;
    assert_eq!(game(&app, &s).await["game"]["finished"], json!(false));
    let last = record(home, "goal").await;
    assert_eq!(game(&app, &s).await["game"]["finished"], json!(true));

    // Removing the goal that reached the target reopens the game...
    app.delete(s.url(last)).acting_as(&s.admin).await.assert_no_content();
    assert_eq!(game(&app, &s).await["game"]["finished"], json!(false));

    Ok(())
}

#[laravel::test]
async fn a_flag_catch_that_puts_the_catcher_ahead_ends_the_game(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    post(
        &app,
        &s,
        json!({ "type": "flag_catch", "team_id": s.team.id, "player_id": "", "minute": 25, "second": 0 }),
    )
    .await
    .assert_created();

    assert!(
        Game::find(s.game.id)
            .await?
            .is_some_and(|game| game.finished_at.is_some())
    );

    Ok(())
}

#[laravel::test]
async fn an_event_can_be_recorded_without_a_player_field(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    post(
        &app,
        &s,
        json!({ "type": "goal", "team_id": s.team.id, "minute": 5, "second": 0 }),
    )
    .await
    .assert_created();

    let recorded = GameEvent::query()
        .filter(GameEvent::game_id.eq(s.game.id))
        .first()
        .await?;
    assert_eq!(recorded.and_then(|event| event.player_id), None);

    Ok(())
}

#[laravel::test]
async fn the_flag_is_caught_once_and_a_finished_game_takes_no_events(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let away = s.game.team_b_id;
    let body =
        |team: i64, kind: &str| json!({ "type": kind, "team_id": team, "player_id": "", "minute": 25, "second": 0 });

    // Away leads 3-0, so home's catch sets a target instead of ending the game...
    for _ in 0..3 {
        post(&app, &s, body(away, "goal")).await.assert_created();
    }
    post(&app, &s, body(s.team.id, "flag_catch")).await.assert_created();
    post(&app, &s, body(away, "flag_catch"))
        .await
        .assert_status(422)
        .assert_json_path("errors.type.0", "The flag has already been caught.");

    let mut game = Game::find(s.game.id).await?.expect("the game exists");
    update!(game {
        finished_at: laravel::now().timestamp()
    })
    .await?;
    post(&app, &s, body(away, "goal"))
        .await
        .assert_status(422)
        .assert_json_path("errors.type.0", "That game has finished.");
    assert_eq!(
        GameEvent::query()
            .filter(GameEvent::game_id.eq(s.game.id))
            .count()
            .await?,
        4
    );

    Ok(())
}

#[laravel::test]
async fn a_shirt_number_is_unique_within_a_team_roster(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let teammate = User::factory().create().await?;
    create!(EventRoster {
        event_id: s.event.id,
        team_id: s.team.id,
        user_id: teammate.id
    })
    .await?;

    app.patch(format!(
        "/api/events/{}/teams/{}/roster/{}",
        s.event.id, s.team.id, teammate.id
    ))
    .json(json!({ "shirt_number": 7 }))
    .acting_as(&s.admin)
    .await
    .assert_status(422)
    .assert_invalid(&["shirt_number"]);

    Ok(())
}

#[laravel::test]
async fn the_flag_can_be_caught_from_minute_twenty(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let catch = |minute: i32, second: i32| {
        post(
            &app,
            &s,
            json!({ "type": "flag_catch", "team_id": s.team.id, "minute": minute, "second": second }),
        )
    };

    catch(19, 59)
        .await
        .assert_unprocessable()
        .assert_json_path("errors.type.0", "The flag can only be caught after 20 minutes.");
    catch(20, 0).await.assert_created();

    Ok(())
}

#[laravel::test]
async fn removing_the_catch_that_ended_a_game_reopens_it(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let catch = json!({ "type": "flag_catch", "team_id": s.team.id, "minute": 25, "second": 0 });
    let caught = post(&app, &s, catch.clone()).await;
    // The event's own list has the scores; the game page adds up its events itself...
    let state = async || app.get(format!("/api/events/{}", s.event.id)).await.json()["games"][0].clone();
    assert_eq!(state().await["finished"], json!(true));
    assert_eq!(state().await["team_a_score"], json!(3));

    app.delete(s.url(caught.json()["id"].as_i64().unwrap_or_default()))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    assert_eq!(state().await["finished"], json!(false));
    assert_eq!(state().await["team_a_score"], json!(0));
    assert_eq!(state().await["flag_catch_team_id"], Value::Null);

    // The flag is loose again...
    post(&app, &s, catch).await.assert_created();

    Ok(())
}

#[laravel::test]
async fn stats_total_points_and_cards_without_removed_events(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    create!(EventTeam {
        event_id: s.event.id,
        team_id: s.game.team_b_id,
        active: true
    })
    .await?;
    let record = async |team: i64, type_id: i32, reverted: bool| {
        create!(GameEvent {
            game_id: s.game.id,
            team_id: team,
            player_id: (team == s.team.id).then_some(s.player.id),
            type_id,
            reverted
        })
        .await
    };
    for (type_id, reverted) in [
        (GameEvent::GOAL, false),
        (GameEvent::GOAL, false),
        (GameEvent::GOAL, true),
        (GameEvent::FLAG_CATCH, false),
        (GameEvent::YELLOW_CARD, false),
        (GameEvent::YELLOW_CARD, false),
        (GameEvent::YELLOW_CARD, true),
        (GameEvent::RED_CARD, false),
        (GameEvent::BLUE_CARD, false),
    ] {
        record(s.team.id, type_id, reverted).await?;
    }
    record(s.game.team_b_id, GameEvent::GOAL, false).await?;

    // Two goals and a catch against one goal; a catch isn't a goal for the player...
    app.get(format!("/api/events/{}/stats", s.event.id))
        .await
        .assert_json_count_at("players", 1)
        .assert_json_fragment(json!({ "goals": 2, "yellow_cards": 2, "red_cards": 1, "blue_cards": 1 }))
        .assert_json_path("teams.0.name", "Home")
        .assert_json_path("teams.0.scored", 5)
        .assert_json_path("teams.0.conceded", 1)
        .assert_json_path("teams.1.name", "Away")
        .assert_json_path("teams.1.scored", 1)
        .assert_json_path("teams.1.conceded", 5);

    Ok(())
}

#[laravel::test]
async fn the_clock_stops_at_its_limit(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    app.freeze_time();
    let set = |elapsed: i64| {
        app.put(s.game_url("/clock"))
            .json(json!({ "elapsed": elapsed, "running": true }))
            .acting_as(&s.admin)
    };

    for outside in [-1, 7_259_001] {
        set(outside).await.assert_unprocessable().assert_invalid(&["elapsed"]);
    }
    set(7_258_000).await.assert_no_content();
    app.travel(10.seconds());
    // 120:59, though it has run for ten seconds...
    let clock = game(&app, &s).await["game"]["clock"].clone();
    assert_eq!(clock, json!({ "elapsed": 7_259_000, "running": true, "run": 10_000 }));

    Ok(())
}

#[laravel::test]
async fn a_paused_clock_keeps_its_run_time_and_first_start(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    app.freeze_second();
    let set = async |elapsed: i64, running: bool| {
        app.put(s.game_url("/clock"))
            .json(json!({ "elapsed": elapsed, "running": running }))
            .acting_as(&s.admin)
            .await
            .assert_no_content();
    };

    // Setting a clock that has never run doesn't start the game...
    set(0, false).await;
    assert_eq!(game(&app, &s).await["game"]["started"], json!(false));

    set(0, true).await;
    let started_at = Game::find(s.game.id).await?.and_then(|game| game.started_at);
    assert!(started_at.is_some());
    app.travel(30.seconds());
    set(30_000, false).await;
    app.travel(60.seconds());
    assert_eq!(
        game(&app, &s).await["game"]["clock"],
        json!({ "elapsed": 30_000, "running": false, "run": 30_000 })
    );

    set(30_000, true).await;
    app.travel(10.seconds());
    assert_eq!(
        game(&app, &s).await["game"]["clock"],
        json!({ "elapsed": 40_000, "running": true, "run": 40_000 })
    );
    assert_eq!(
        Game::find(s.game.id).await?.and_then(|game| game.started_at),
        started_at
    );

    Ok(())
}
