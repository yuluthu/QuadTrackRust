use app::models::{Club, ClubUser, Event, EventRoster, EventTeam, Game, GameEvent, Role, Team, User, UserRole};
use app::support::venue;
use laravel::auth::ResetPasswordEmail;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

struct Setup {
    admin: User,
    player: User,
    teammate: User,
    club: Club,
    event: Event,
    team: Team,
    game: Game,
}

impl Setup {
    fn roster(&self, rest: &str) -> String {
        format!("/api/events/{}/teams/{}/roster{rest}", self.event.id, self.team.id)
    }
}

/// A club with two players, one of them on its roster as number 7.
async fn setup() -> laravel::Result<Setup> {
    let today = venue::now()?.date();
    let club = create!(Club {
        name: "Home club",
        club_type: 1,
        active: true
    })
    .await?;
    let event = create!(Event {
        name: "Test event",
        event_type: 1,
        date_start: today,
        date_end: today
    })
    .await?;
    let team = create!(Team {
        name: "Home",
        club_id: club.id
    })
    .await?;
    let away = create!(Team {
        name: "Away",
        club_id: 0
    })
    .await?;
    create!(EventTeam {
        event_id: event.id,
        team_id: team.id,
        active: true
    })
    .await?;
    let player = create!(User::factory() { name: "Pat Player", email: "pat@example.com" }).await?;
    let teammate = create!(User::factory() { name: "Tam Mate" }).await?;
    for user in [&player, &teammate] {
        create!(ClubUser {
            club_id: club.id,
            user_id: user.id
        })
        .await?;
    }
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
        teammate,
        game: create!(Game {
            event_id: event.id,
            team_a_id: team.id,
            team_b_id: away.id,
            start_time: venue::clock()?
        })
        .await?,
        club,
        event,
        team,
    })
}

async fn delete_user(app: &Application, me: &User, user: &User) -> TestResponse {
    app.delete(format!("/api/admin/users/{}", user.id))
        .header("accept", "application/json")
        .acting_as(me)
        .await
}

async fn add_to_roster(app: &Application, s: &Setup, user: &User, shirt: i32) -> TestResponse {
    app.post(s.roster(""))
        .json(json!({ "user_id": user.id, "shirt_number": shirt }))
        .acting_as(&s.admin)
        .await
}

/// Every roster row the user has ever had, and whether each is hidden.
async fn roster_rows(user: &User) -> laravel::Result<Vec<bool>> {
    Ok(EventRoster::query()
        .filter(EventRoster::user_id.eq(user.id))
        .order_by(EventRoster::id.asc())
        .get()
        .await?
        .iter()
        .map(|row| row.deleted_at.is_some())
        .collect())
}

/// Every role row the user has ever had, and whether each is hidden.
async fn role_rows(user: &User) -> laravel::Result<Vec<bool>> {
    Ok(UserRole::query()
        .filter(UserRole::user_id.eq(user.id))
        .order_by(UserRole::id.asc())
        .get()
        .await?
        .iter()
        .map(|row| row.deleted_at.is_some())
        .collect())
}

#[laravel::test]
async fn only_a_site_admin_deletes_users_and_never_themselves(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    delete_user(&app, &s.player, &s.teammate).await.assert_forbidden();
    delete_user(&app, &s.admin, &s.admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["user_id"]);
    assert!(User::find_active(s.admin.id).await?.is_some());

    delete_user(&app, &s.admin, &s.player).await.assert_no_content();
    // Already gone...
    delete_user(&app, &s.admin, &s.player).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_deleted_user_is_kept_with_their_roster_places_and_roles_hidden(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    create!(UserRole {
        user_id: s.player.id,
        role_id: Role::CLUB_ADMIN,
        club_id: s.club.id
    })
    .await?;

    delete_user(&app, &s.admin, &s.player).await.assert_no_content();

    let kept = User::find(s.player.id).await?.expect("the row is kept");
    assert_eq!(kept.name, "Pat Player");
    assert!(kept.deleted_at.is_some());
    assert_eq!(roster_rows(&s.player).await?, [true]);
    assert_eq!(role_rows(&s.player).await?, [true]);
    assert!(!s.player.can_manage_club(s.club.id).await?);

    Ok(())
}

#[laravel::test]
async fn a_deleted_user_shows_nowhere(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    create!(GameEvent {
        game_id: s.game.id,
        team_id: s.team.id,
        player_id: s.player.id,
        type_id: GameEvent::GOAL
    })
    .await?;
    let pages = [
        "/api/admin".to_owned(),
        "/api/clubs".to_owned(),
        format!("/api/clubs/{}", s.club.id),
        format!("/api/events/{}", s.event.id),
        format!("/api/events/{}/stats", s.event.id),
        format!("/api/events/{}/officials", s.event.id),
        format!("/api/events/{}/games/{}", s.event.id, s.game.id),
        format!("/api/events/{}/games/{}/officials", s.event.id, s.game.id),
    ];
    let shown = async |page: &String| {
        let response = app.get(page).acting_as(&s.admin).await;
        response.assert_ok();
        response.json().to_string().contains("Pat Player")
    };

    // The game's own officials list leaves out its players, so it never names them...
    for page in &pages[..7] {
        assert!(shown(page).await, "{page} should name the player");
    }
    let users = app.get("/api/admin").acting_as(&s.admin).await.json()["counts"]["users"].clone();

    delete_user(&app, &s.admin, &s.player).await.assert_no_content();

    for page in &pages {
        assert!(!shown(page).await, "{page} still names the deleted player");
    }
    app.get("/api/admin")
        .acting_as(&s.admin)
        .await
        .assert_json_path("counts.users", users.as_i64().unwrap_or_default() - 1);
    app.get("/api/clubs")
        .acting_as(&s.admin)
        .await
        .assert_json_path("clubs.0.players_count", 1);
    // Their goal still counts for the team...
    app.get(&pages[4]).await.assert_json_path("teams.0.scored", 1);

    Ok(())
}

#[laravel::test]
async fn a_deleted_user_is_signed_out_and_cannot_get_back_in(app: Application) -> laravel::Result<()> {
    let mail = laravel::mail::fake();
    let s = setup().await?;
    let sign_in = || {
        app.post("/login")
            .form([("email", "pat@example.com"), ("password", "password")])
    };
    let signed_in = sign_in().await;
    signed_in.assert_redirect_to("/dashboard");
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    delete_user(&app, &s.admin, &s.player).await.assert_no_content();

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_to("/login");
    sign_in()
        .from("/login")
        .await
        .assert_redirect_back_with_errors(&["email"]);
    app.post("/forgot-password")
        .form([("email", "pat@example.com")])
        .await
        .assert_redirect();
    assert!(mail.queued::<ResetPasswordEmail>().is_empty());

    Ok(())
}

#[laravel::test]
async fn a_deleted_user_cannot_be_given_anything(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    delete_user(&app, &s.admin, &s.teammate).await.assert_no_content();
    let body = json!({ "user_id": s.teammate.id });

    for url in [
        s.roster(""),
        format!("/api/clubs/{}/users", s.club.id),
        format!("/api/events/{}/admins", s.event.id),
    ] {
        app.post(&url)
            .json(body.clone())
            .acting_as(&s.admin)
            .await
            .assert_unprocessable()
            .assert_invalid(&["user_id"]);
    }
    app.put(format!("/api/events/{}/games/{}/officials/5/1", s.event.id, s.game.id))
        .json(body)
        .acting_as(&s.admin)
        .await
        .assert_unprocessable();
    app.post(format!("/api/clubs/{}/users/{}/admin", s.club.id, s.teammate.id))
        .acting_as(&s.admin)
        .await
        .assert_not_found();
    app.put(format!("/api/admin/users/{}/roles", s.teammate.id))
        .json(json!({ "is_admin": true, "is_event_admin": false }))
        .acting_as(&s.admin)
        .await
        .assert_not_found();
    assert!(role_rows(&s.teammate).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_deleted_users_email_stays_taken(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    delete_user(&app, &s.admin, &s.player).await.assert_no_content();

    app.post("/api/admin/users")
        .json(json!({ "name": "Someone Else", "email": "pat@example.com" }))
        .acting_as(&s.admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);

    Ok(())
}

#[laravel::test]
async fn a_deleted_players_shirt_number_is_free_and_gets_them_no_goals(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let goal = create!(GameEvent {
        game_id: s.game.id,
        team_id: s.team.id,
        type_id: GameEvent::GOAL
    })
    .await?;
    delete_user(&app, &s.admin, &s.player).await.assert_no_content();

    app.patch(format!(
        "/api/events/{}/games/{}/events/{}",
        s.event.id, s.game.id, goal.id
    ))
    .json(json!({ "player_id": null, "shirt_number": 7, "player_name": "Guest Player" }))
    .acting_as(&s.admin)
    .await
    .assert_ok()
    .assert_json(json!({ "player_id": null, "player_name": "Guest Player" }));
    add_to_roster(&app, &s, &s.teammate, 7).await.assert_created();

    Ok(())
}

#[laravel::test]
async fn leaving_a_roster_hides_the_place_and_rejoining_adds_another(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let leave = || app.delete(s.roster(&format!("/{}", s.player.id))).acting_as(&s.admin);

    leave().await.assert_ok().assert_json_path("0.players", json!([]));
    assert_eq!(roster_rows(&s.player).await?, [true]);
    leave().await.assert_not_found();
    app.patch(s.roster(&format!("/{}", s.player.id)))
        .json(json!({ "shirt_number": 9 }))
        .acting_as(&s.admin)
        .await
        .assert_not_found();

    // The same player and number again, twice over: each spell keeps its own row...
    add_to_roster(&app, &s, &s.player, 7).await.assert_created();
    leave().await.assert_ok();
    add_to_roster(&app, &s, &s.player, 7).await.assert_created();
    assert_eq!(roster_rows(&s.player).await?, [true, true, false]);

    Ok(())
}

#[laravel::test]
async fn a_hidden_roster_place_counts_for_nothing(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let game = format!("/api/events/{}/games/{}", s.event.id, s.game.id);
    // Their own board, the game's shirt numbers, and who is free to officiate it...
    let seen = async || {
        let board = app.get("/api/board?roster=1").acting_as(&s.player).await.json();
        let players = app.get(&game).acting_as(&s.admin).await.json();
        let officials = app.get(format!("{game}/officials")).acting_as(&s.admin).await.json();
        let free = officials["choices"].to_string().contains("Pat Player");

        (
            board["fixtures"].as_array().map(Vec::len),
            players["players"].as_array().map(Vec::len),
            free,
        )
    };
    assert_eq!(seen().await, (Some(1), Some(1), false));

    app.delete(s.roster(&format!("/{}", s.player.id)))
        .acting_as(&s.admin)
        .await
        .assert_ok();
    assert_eq!(seen().await, (Some(0), Some(0), true));

    Ok(())
}

#[laravel::test]
async fn a_past_club_admin_no_longer_gets_the_clubs_teams(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let club_admin = format!("/api/clubs/{}/users/{}/admin", s.club.id, s.player.id);
    let teams = || app.get("/api/teams").acting_as(&s.player);

    app.post(&club_admin).acting_as(&s.admin).await.assert_no_content();
    teams()
        .await
        .assert_json_count_at("clubs", 1)
        .assert_json_count_at("teams", 1);
    app.delete(&club_admin).acting_as(&s.admin).await.assert_no_content();
    teams()
        .await
        .assert_json_count_at("clubs", 0)
        .assert_json_count_at("teams", 0);

    Ok(())
}

#[laravel::test]
async fn the_database_still_refuses_two_current_places_at_an_event(_app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    let again = create!(EventRoster {
        event_id: s.event.id,
        team_id: s.team.id,
        user_id: s.player.id
    })
    .await;
    assert!(again.is_err());
    let same_number = create!(EventRoster {
        event_id: s.event.id,
        team_id: s.team.id,
        user_id: s.teammate.id,
        shirt_number: 7
    })
    .await;
    assert!(same_number.is_err());

    Ok(())
}

#[laravel::test]
async fn roles_taken_away_are_hidden_and_can_be_given_again(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let site_role = |on: bool| {
        app.put(format!("/api/admin/users/{}/roles", s.player.id))
            .json(json!({ "is_admin": on, "is_event_admin": false }))
            .acting_as(&s.admin)
    };
    let event_admins = format!("/api/events/{}/admins", s.event.id);
    let club_admin = format!("/api/clubs/{}/users/{}/admin", s.club.id, s.player.id);

    for _ in 0..2 {
        site_role(true).await.assert_json(json!({ "is_admin": true }));
        assert!(s.player.is_admin().await?);
        site_role(false).await.assert_json(json!({ "is_admin": false }));
        assert!(!s.player.is_admin().await?);

        app.post(&event_admins)
            .json(json!({ "user_id": s.player.id }))
            .acting_as(&s.admin)
            .await
            .assert_no_content();
        assert!(s.player.can_manage_events(Some(s.event.id)).await?);
        app.delete(format!("{event_admins}/{}", s.player.id))
            .acting_as(&s.admin)
            .await
            .assert_no_content();
        assert!(!s.player.can_manage_events(Some(s.event.id)).await?);

        app.post(&club_admin).acting_as(&s.admin).await.assert_no_content();
        assert!(s.player.can_manage_club(s.club.id).await?);
        app.delete(&club_admin).acting_as(&s.admin).await.assert_no_content();
        assert!(!s.player.can_manage_club(s.club.id).await?);
    }

    assert_eq!(role_rows(&s.player).await?, [true; 6]);
    app.delete(&club_admin).acting_as(&s.admin).await.assert_not_found();
    let club: Value = app
        .get(format!("/api/clubs/{}", s.club.id))
        .acting_as(&s.admin)
        .await
        .json();
    assert_eq!(club["club"]["admin_ids"], json!([]));
    app.get(format!("/api/events/{}", s.event.id))
        .acting_as(&s.admin)
        .await
        .assert_json_path("admins", json!([]));

    Ok(())
}

/// Restores the latest hidden record in a section of the Deleted tab.
async fn restore_latest(app: &Application, s: &Setup, kind: &str) -> TestResponse {
    let id = deleted(app, s).await[kind][0]["id"].clone();

    restore(app, &s.admin, kind, &id).await
}

async fn restore(app: &Application, me: &User, kind: &str, id: &Value) -> TestResponse {
    app.post(format!("/api/admin/{kind}/{id}/restore"))
        .header("accept", "application/json")
        .acting_as(me)
        .await
}

async fn deleted(app: &Application, s: &Setup) -> Value {
    app.get("/api/admin/deleted").acting_as(&s.admin).await.json()
}

async fn leave_roster(app: &Application, s: &Setup, user: &User) {
    app.delete(s.roster(&format!("/{}", user.id)))
        .acting_as(&s.admin)
        .await
        .assert_ok();
}

#[laravel::test]
async fn only_site_admins_see_and_restore_deleted_records(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let event_admin = User::factory().with_role(Role::EVENT_ADMIN).create().await?;

    app.get("/api/admin/deleted")
        .acting_as(&event_admin)
        .await
        .assert_forbidden();
    for kind in ["users", "teams", "rosters", "roles"] {
        restore(&app, &event_admin, kind, &json!(1)).await.assert_forbidden();
        // Nothing there, or not deleted...
        restore(&app, &s.admin, kind, &json!(0)).await.assert_not_found();
    }
    restore(&app, &s.admin, "users", &json!(s.player.id))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn restoring_a_user_brings_back_only_what_deleting_them_took(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    app.freeze_second();
    let club_admin = format!("/api/clubs/{}/users/{}/admin", s.club.id, s.player.id);
    let events = format!("/api/events/{}/admins", s.event.id);

    // An event admin role taken away earlier, and a club admin role held to the end...
    app.post(&events)
        .json(json!({ "user_id": s.player.id }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    app.delete(format!("{events}/{}", s.player.id))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    app.post(&club_admin).acting_as(&s.admin).await.assert_no_content();
    app.travel(1.minute());
    delete_user(&app, &s.admin, &s.player).await.assert_no_content();

    // One line for the user, not one for each thing that went with them...
    let list = deleted(&app, &s).await;
    assert_eq!(list["users"][0]["name"], json!("Pat Player"));
    assert_eq!(list["users"][0]["club_name"], json!("Home club"));
    assert_eq!(list["rosters"], json!([]));
    assert_eq!(list["roles"], json!([]));

    restore_latest(&app, &s, "users").await.assert_no_content();

    assert_eq!(roster_rows(&s.player).await?, [false]);
    assert_eq!(role_rows(&s.player).await?, [true, false]);
    assert!(s.player.can_manage_club(s.club.id).await?);
    assert!(!s.player.can_manage_events(Some(s.event.id)).await?);
    app.post("/login")
        .form([("email", "pat@example.com"), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard");
    let list = deleted(&app, &s).await;
    assert_eq!(list["users"], json!([]));
    assert_eq!(list["roles"][0]["role"], json!("Event admin"));
    assert_eq!(list["roles"][0]["scope"], json!("Test event"));

    Ok(())
}

#[laravel::test]
async fn restoring_a_user_leaves_a_roster_place_whose_number_is_taken(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    delete_user(&app, &s.admin, &s.player).await.assert_no_content();
    add_to_roster(&app, &s, &s.teammate, 7).await.assert_created();

    restore_latest(&app, &s, "users").await.assert_no_content();

    assert!(User::find_active(s.player.id).await?.is_some());
    assert_eq!(roster_rows(&s.player).await?, [true]);
    // It's listed on its own now, to sort out...
    assert_eq!(deleted(&app, &s).await["rosters"][0]["name"], json!("Pat Player"));
    restore_latest(&app, &s, "rosters")
        .await
        .assert_unprocessable()
        .assert_json_path("errors.restore.0", "Someone else on the team now has number 7.");

    leave_roster(&app, &s, &s.teammate).await;
    let places = deleted(&app, &s).await["rosters"].clone();
    let pats = places
        .as_array()
        .into_iter()
        .flatten()
        .find(|place| place["name"] == "Pat Player")
        .map(|place| place["id"].clone())
        .expect("Pat's place is listed");
    restore(&app, &s.admin, "rosters", &pats).await.assert_no_content();
    assert_eq!(roster_rows(&s.player).await?, [false]);

    Ok(())
}

#[laravel::test]
async fn a_restored_roster_place_is_the_one_they_left(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    leave_roster(&app, &s, &s.player).await;

    let place = deleted(&app, &s).await["rosters"][0].clone();
    assert_eq!(place["team_name"], json!("Home"));
    assert_eq!(place["event_name"], json!("Test event"));
    assert_eq!(place["shirt_number"], json!(7));
    assert!(place["deleted_at"].is_string());

    restore_latest(&app, &s, "rosters").await.assert_no_content();

    app.get(format!("/api/events/{}", s.event.id)).await.assert_json_path(
        "rosters.0.players",
        json!([{ "id": s.player.id, "name": "Pat Player", "shirt_number": 7 }]),
    );
    assert_eq!(deleted(&app, &s).await["rosters"], json!([]));
    restore(&app, &s.admin, "rosters", &place["id"])
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_roster_place_stays_hidden_when_it_no_longer_fits(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    leave_roster(&app, &s, &s.player).await;
    let place = deleted(&app, &s).await["rosters"][0]["id"].clone();
    let refused = async |message: &str| {
        restore(&app, &s.admin, "rosters", &place)
            .await
            .assert_unprocessable()
            .assert_json_path("errors.restore.0", message);
    };

    add_to_roster(&app, &s, &s.player, 8).await.assert_created();
    refused("That player is already on a roster for this event.").await;
    leave_roster(&app, &s, &s.player).await;

    delete_user(&app, &s.admin, &s.player).await.assert_no_content();
    refused("That player has been deleted, so restore them first.").await;
    restore_latest(&app, &s, "users").await.assert_no_content();

    app.delete(format!("/api/clubs/{}/users/{}", s.club.id, s.player.id))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    refused("That player has left the team's club.").await;

    EventTeam::query()
        .filter(EventTeam::team_id.eq(s.team.id))
        .delete()
        .await?;
    refused("That team is no longer at the event.").await;

    Ok(())
}

#[laravel::test]
async fn a_role_is_restored_unless_held_again_or_out_of_place(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let club_admin = format!("/api/clubs/{}/users/{}/admin", s.club.id, s.player.id);
    let give = || app.post(&club_admin).acting_as(&s.admin);
    let take = || app.delete(&club_admin).acting_as(&s.admin);

    give().await.assert_no_content();
    take().await.assert_no_content();
    let role = deleted(&app, &s).await["roles"][0].clone();
    assert_eq!(role["role"], json!("Club admin"));
    assert_eq!(role["scope"], json!("Home club"));
    let refused = async |message: &str| {
        restore(&app, &s.admin, "roles", &role["id"])
            .await
            .assert_unprocessable()
            .assert_json_path("errors.restore.0", message);
    };

    give().await.assert_no_content();
    refused("They already have that role again.").await;
    take().await.assert_no_content();

    delete_user(&app, &s.admin, &s.player).await.assert_no_content();
    refused("That user has been deleted, so restore them first.").await;
    app.post(format!("/api/admin/users/{}/restore", s.player.id))
        .acting_as(&s.admin)
        .await
        .assert_no_content();

    ClubUser::query()
        .filter(ClubUser::user_id.eq(s.player.id))
        .delete()
        .await?;
    refused("They have left that club.").await;
    assert!(!s.player.can_manage_club(s.club.id).await?);

    create!(ClubUser {
        club_id: s.club.id,
        user_id: s.player.id
    })
    .await?;
    restore(&app, &s.admin, "roles", &role["id"]).await.assert_no_content();
    assert!(s.player.can_manage_club(s.club.id).await?);

    Ok(())
}

#[laravel::test]
async fn a_restored_team_is_back_in_its_club_but_not_its_events(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let delete = || app.delete(format!("/api/teams/{}", s.team.id)).acting_as(&s.admin);
    delete().await.assert_no_content();

    let team = deleted(&app, &s).await["teams"][0].clone();
    assert_eq!(team["name"], json!("Home"));
    assert_eq!(team["club_name"], json!("Home club"));
    assert!(team["deleted_at"].is_string());

    // A new team can take the name, and then the old one can't have it back...
    let mut usurper = create!(Team {
        name: "Home",
        club_id: s.club.id
    })
    .await?;
    restore_latest(&app, &s, "teams")
        .await
        .assert_unprocessable()
        .assert_json_path(
            "errors.restore.0",
            "Another team has that name now, so rename that one first.",
        );
    update!(usurper { name: "New home" }).await?;
    restore_latest(&app, &s, "teams").await.assert_no_content();

    assert!(Team::find_active(s.team.id).await?.is_some());
    assert_eq!(deleted(&app, &s).await["teams"], json!([]));
    restore(&app, &s.admin, "teams", &team["id"]).await.assert_not_found();

    // Its player's place can come back once it's signed up again...
    restore_latest(&app, &s, "rosters")
        .await
        .assert_unprocessable()
        .assert_json_path("errors.restore.0", "That team is no longer at the event.");
    create!(EventTeam {
        event_id: s.event.id,
        team_id: s.team.id,
        active: true
    })
    .await?;
    restore_latest(&app, &s, "rosters").await.assert_no_content();
    assert_eq!(roster_rows(&s.player).await?, [false]);

    Ok(())
}
