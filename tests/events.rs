use app::models::{Club, Event, EventRoster, EventTeam, Game, GameEvent, Role, Team, User, UserRole};
use app::support::venue;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

struct Setup {
    admin: User,
    player: User,
    event: Event,
    teams: Vec<Team>,
}

async fn event(name: &str, start: Date, end: Date) -> laravel::Result<Event> {
    create!(Event {
        name,
        event_type: 1,
        date_start: start,
        date_end: end
    })
    .await
}

/// An event today with Home and Away signed up to it, and Spare not.
async fn setup() -> laravel::Result<Setup> {
    let today = venue::now()?.date();
    let event = event("Test event", today, today).await?;
    let club = create!(Club {
        name: "Home club",
        club_type: 1,
        active: true
    })
    .await?;
    let mut teams = Vec::new();
    for name in ["Home", "Away", "Spare"] {
        teams.push(create!(Team { name, club_id: club.id }).await?);
    }
    for team in &teams[..2] {
        create!(EventTeam {
            event_id: event.id,
            team_id: team.id,
            active: true
        })
        .await?;
    }

    Ok(Setup {
        admin: User::factory().with_role(Role::SITE_ADMIN).create().await?,
        player: User::factory().create().await?,
        event,
        teams,
    })
}

async fn save_game(
    app: &Application,
    s: &Setup,
    me: &User,
    event: &Event,
    game: Option<i64>,
    teams: (i64, i64),
) -> TestResponse {
    let body = json!({
        "team_a_id": teams.0,
        "team_b_id": teams.1,
        "start_time": format!("{}T10:00", s.event.date_start),
        "pitch": 1,
    });
    let games = format!("/api/events/{}/games", event.id);

    match game {
        Some(game) => app.patch(format!("{games}/{game}")),
        None => app.post(games),
    }
    .json(body)
    .acting_as(me)
    .await
}

#[laravel::test]
async fn teams_sign_up_once_before_the_event_starts(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let today = venue::now()?.date();
    let started = event("Started event", today.checked_sub(1.day())?, today).await?;
    let sign_up = |event: &Event, team: &Team, me| {
        app.post(format!("/api/events/{}/teams", event.id))
            .json(json!({ "team_id": team.id }))
            .acting_as(me)
    };

    sign_up(&s.event, &s.teams[2], &s.player).await.assert_forbidden();
    sign_up(&s.event, &s.teams[2], &s.admin)
        .await
        .assert_created()
        .assert_json(json!({ "name": "Spare", "club_name": "Home club", "active": true }));
    sign_up(&s.event, &s.teams[2], &s.admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["team_id"]);
    sign_up(&started, &s.teams[2], &s.admin)
        .await
        .assert_unprocessable()
        .assert_json_path("errors.team_id.0", "That event has already started.");

    Ok(())
}

#[laravel::test]
async fn an_event_logo_replaces_the_last_one(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    let s = setup().await?;
    let upload = |logo: Attachment, me| {
        app.post(format!("/api/events/{}/logo", s.event.id))
            .header("accept", "application/json")
            .attach("logo", logo)
            .acting_as(me)
    };
    let stored =
        async || -> laravel::Result<Option<String>> { Ok(Event::find(s.event.id).await?.and_then(|event| event.logo)) };

    upload(Attachment::fake_image("logo.png", 8, 8), &s.player)
        .await
        .assert_forbidden();
    upload(Attachment::fake_image("logo.png", 8, 8), &s.admin)
        .await
        .assert_ok();
    let first = stored().await?.expect("the logo was saved");
    disk.assert_exists(&first).await;

    let response = upload(Attachment::fake_image("new.png", 8, 8), &s.admin).await;
    let second = stored().await?.expect("the logo was saved");
    response
        .assert_ok()
        .assert_json_path("logo", format!("/storage/{second}"));
    disk.assert_exists(&second).await;
    disk.assert_missing(&first).await;

    // Not a picture, whatever its name says; then a real one over 2 MB...
    let mut large = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    large.resize(2049 * 1024, 0);
    for refused in [
        Attachment::fake("notes.png", 1),
        Attachment::from_data(large, "large.png"),
    ] {
        upload(refused, &s.admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&["logo"]);
    }
    assert_eq!(stored().await?, Some(second));

    Ok(())
}

#[laravel::test]
async fn a_fixture_needs_two_different_teams_signed_up_to_the_event(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let (home, away, spare) = (s.teams[0].id, s.teams[1].id, s.teams[2].id);

    save_game(&app, &s, &s.player, &s.event, None, (home, away))
        .await
        .assert_forbidden();
    save_game(&app, &s, &s.admin, &s.event, None, (home, home))
        .await
        .assert_unprocessable()
        .assert_invalid(&["team_a_id", "team_b_id"]);
    save_game(&app, &s, &s.admin, &s.event, None, (home, spare))
        .await
        .assert_unprocessable()
        .assert_invalid(&["team_b_id"]);
    save_game(&app, &s, &s.admin, &s.event, None, (home, away))
        .await
        .assert_created();

    Ok(())
}

#[laravel::test]
async fn a_fixture_is_locked_once_its_clock_has_started(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let (home, away) = (s.teams[0].id, s.teams[1].id);
    let game = save_game(&app, &s, &s.admin, &s.event, None, (home, away)).await.json()["id"]
        .as_i64()
        .unwrap_or_default();

    save_game(&app, &s, &s.admin, &s.event, Some(game), (away, home))
        .await
        .assert_ok();
    app.put(format!("/api/events/{}/games/{game}/clock", s.event.id))
        .json(json!({ "elapsed": 0, "running": true }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    save_game(&app, &s, &s.admin, &s.event, Some(game), (home, away))
        .await
        .assert_unprocessable()
        .assert_json_path(
            "errors.start_time.0",
            "This game has started, so it can no longer be edited.",
        );
    assert_eq!(Game::find(game).await?.map(|game| game.team_a_id), Some(away));

    Ok(())
}

#[laravel::test]
async fn an_events_admin_deletes_only_that_events_games(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let other = event("Other event", s.event.date_start, s.event.date_end).await?;
    let game = save_game(&app, &s, &s.admin, &s.event, None, (s.teams[0].id, s.teams[1].id))
        .await
        .json()["id"]
        .as_i64()
        .unwrap_or_default();
    let delete = |event: &Event| {
        app.delete(format!("/api/events/{}/games/{game}", event.id))
            .acting_as(&s.player)
    };
    let make_admin = async |event: &Event| {
        create!(UserRole {
            user_id: s.player.id,
            role_id: Role::EVENT_ADMIN,
            event_id: event.id
        })
        .await
    };

    delete(&s.event).await.assert_forbidden();
    make_admin(&other).await?;
    // Their own event's URL doesn't reach another event's game...
    delete(&other).await.assert_not_found();
    delete(&s.event).await.assert_forbidden();
    assert!(Game::find(game).await?.is_some());

    make_admin(&s.event).await?;
    delete(&s.event).await.assert_no_content();
    assert!(Game::find(game).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn an_event_ends_at_midnight_in_the_uk_not_utc(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let june_30 = Date::constant(2026, 6, 30);
    let cup = event("Summer cup", june_30, june_30).await?;
    for team in &s.teams[..2] {
        create!(EventTeam {
            event_id: cup.id,
            team_id: team.id,
            active: true
        })
        .await?;
    }
    let teams = (s.teams[0].id, s.teams[1].id);

    // 23:30 in the UK, then 00:30 on 1 July, still 30 June in UTC...
    app.travel_to("2026-06-30T22:30:00Z".parse::<Timestamp>()?);
    save_game(&app, &s, &s.admin, &cup, None, teams).await.assert_created();
    app.travel_to("2026-06-30T23:30:00Z".parse::<Timestamp>()?);
    app.get(format!("/api/events/{}", cup.id))
        .acting_as(&s.admin)
        .await
        .assert_json(json!({ "canEdit": true, "canAddTeams": false, "canAddGames": false }));
    save_game(&app, &s, &s.admin, &cup, None, teams)
        .await
        .assert_unprocessable()
        .assert_json_path("errors.start_time.0", "That event has already ended.");

    Ok(())
}

/// Signs a team up to an event with one player.
async fn enter(event: &Event, team: &Team, player: &User) -> laravel::Result<()> {
    create!(EventTeam {
        event_id: event.id,
        team_id: team.id,
        active: true
    })
    .await?;
    create!(EventRoster {
        event_id: event.id,
        team_id: team.id,
        user_id: player.id
    })
    .await?;

    Ok(())
}

async fn fixture(event: &Event, home: &Team, away: &Team) -> laravel::Result<Game> {
    create!(Game {
        event_id: event.id,
        team_a_id: home.id,
        team_b_id: away.id,
        start_time: event.date_start.at(10, 0, 0, 0),
    })
    .await
}

#[laravel::test]
async fn deleting_a_team_takes_it_out_of_events_that_are_not_over(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let today = s.event.date_start;
    let (spare, away) = (&s.teams[2], &s.teams[1]);
    let opponent = User::factory().create().await?;
    let past = event("Past event", today.checked_sub(2.days())?, today.checked_sub(1.day())?).await?;
    let future = event(
        "Future event",
        today.checked_add(1.day())?,
        today.checked_add(2.days())?,
    )
    .await?;

    for event in [&past, &s.event, &future] {
        enter(event, spare, &s.player).await?;
    }
    for event in [&past, &future] {
        enter(event, away, &opponent).await?;
    }
    let kept_past = fixture(&past, spare, away).await?;
    let dropped = [
        fixture(&s.event, spare, away).await?,
        // It can be the second team too...
        fixture(&future, away, spare).await?,
    ];
    let others = fixture(&s.event, &s.teams[0], away).await?;
    // Played today: one by its clock, one by a goal entered without it...
    let mut timed = fixture(&s.event, spare, away).await?;
    update!(timed {
        started_at: laravel::now().timestamp()
    })
    .await?;
    let scored = fixture(&s.event, spare, away).await?;
    create!(GameEvent {
        game_id: scored.id,
        team_id: away.id,
        type_id: GameEvent::GOAL,
        minute: 1,
        second: 0,
        reverted: false
    })
    .await?;

    let delete = |me| app.delete(format!("/api/teams/{}", spare.id)).acting_as(me);
    delete(&s.player).await.assert_forbidden();
    assert_eq!(Game::query().count().await?, 6);
    delete(&s.admin).await.assert_no_content();

    for game in &dropped {
        assert!(Game::find(game.id).await?.is_none());
    }
    for game in [&kept_past, &others, &timed, &scored] {
        assert!(Game::find(game.id).await?.is_some());
    }

    let signed_up = EventTeam::query().filter(EventTeam::team_id.eq(spare.id)).get().await?;
    assert_eq!(signed_up.iter().map(|row| row.event_id).collect::<Vec<_>>(), [past.id]);
    // Every place is kept as a record, and only those still to play are hidden...
    let hidden = async |user: &User| -> laravel::Result<Vec<(i64, bool)>> {
        Ok(EventRoster::query()
            .filter(EventRoster::user_id.eq(user.id))
            .order_by(EventRoster::id)
            .get()
            .await?
            .iter()
            .map(|place| (place.event_id, place.deleted_at.is_some()))
            .collect())
    };
    assert_eq!(
        hidden(&s.player).await?,
        [(past.id, false), (s.event.id, true), (future.id, true)]
    );
    assert_eq!(hidden(&opponent).await?, [(past.id, false), (future.id, false)]);

    // The finished event still reads as it did, and a played game still names the team...
    let page = app.get(format!("/api/events/{}", past.id)).await.json();
    assert!(page["teams"].to_string().contains("Spare"));
    assert!(page["rosters"].to_string().contains(&s.player.name));
    assert_eq!(page["games"].as_array().map(Vec::len), Some(1));
    let page = app.get(format!("/api/events/{}", s.event.id)).await.json();
    assert!(!page["teams"].to_string().contains("Spare"));
    assert!(page["games"].to_string().contains("Spare"));

    Ok(())
}

#[laravel::test]
async fn a_deleted_team_is_hidden_and_its_name_can_be_used_again(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let spare = &s.teams[2];
    let next_week = s.event.date_start.checked_add(7.days())?;
    let open = event("Open event", next_week, next_week).await?;
    let details = json!({ "name": "Spare", "shorthand_name": null, "club_id": spare.club_id });
    let team = format!("/api/teams/{}", spare.id);
    let get = |url: String| app.get(url).acting_as(&s.admin);
    let seen = async || {
        let clubs = get("/api/clubs".into()).await.json();
        let admin = get("/api/admin".into()).await.json();

        (
            get("/api/teams".into()).await.json()["teams"]
                .to_string()
                .contains("Spare"),
            get(format!("/api/clubs/{}", spare.club_id)).await.json()["teams"]
                .to_string()
                .contains("Spare"),
            get(format!("/api/events/{}", open.id)).await.json()["availableTeams"]
                .to_string()
                .contains("Spare"),
            clubs["clubs"][0]["teams_count"].as_i64(),
            admin["counts"]["teams"].as_i64(),
        )
    };
    assert_eq!(seen().await, (true, true, true, Some(3), Some(3)));

    app.delete(&team).acting_as(&s.admin).await.assert_no_content();

    assert_eq!(seen().await, (false, false, false, Some(2), Some(2)));
    app.delete(&team).acting_as(&s.admin).await.assert_not_found();
    app.patch(&team)
        .json(details.clone())
        .acting_as(&s.admin)
        .await
        .assert_not_found();
    app.post(format!("/api/events/{}/teams", open.id))
        .json(json!({ "team_id": spare.id }))
        .acting_as(&s.admin)
        .await
        .assert_invalid(&["team_id"]);
    app.post("/api/teams")
        .json(details)
        .acting_as(&s.admin)
        .await
        .assert_created();

    Ok(())
}

#[laravel::test]
async fn a_roster_takes_the_clubs_own_players_once_an_event(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let add = |team: &Team| {
        app.post(format!("/api/events/{}/teams/{}/roster", s.event.id, team.id))
            .json(json!({ "user_id": s.player.id }))
            .acting_as(&s.admin)
    };

    add(&s.teams[0])
        .await
        .assert_unprocessable()
        .assert_json_path("errors.user_id.0", "Choose a player from that club.");

    create!(app::models::ClubUser {
        club_id: s.teams[0].club_id,
        user_id: s.player.id
    })
    .await?;
    add(&s.teams[2]).await.assert_not_found(); // not signed up
    add(&s.teams[0]).await.assert_created();
    add(&s.teams[1])
        .await
        .assert_unprocessable()
        .assert_json_path("errors.user_id.0", "That player is already on a roster for this event.");

    Ok(())
}
