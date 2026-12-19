use app::models::{Club, ClubUser, Event, EventRoster, EventTeam, Role, Team, User, UserRole};
use app::support::venue;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

struct Setup {
    admin: User,
    sam: User,
    club: Club,
}

async fn setup() -> laravel::Result<Setup> {
    Ok(Setup {
        admin: User::factory().with_role(Role::SITE_ADMIN).create().await?,
        sam: User::factory().create().await?,
        club: create!(Club {
            name: "Test club",
            club_type: 1,
            active: true
        })
        .await?,
    })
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

async fn set_roles(app: &Application, me: &User, user: &User, roles: Value) -> laravel::testing::TestResponse {
    let mut body = json!({ "is_admin": false, "is_event_admin": false });
    for (key, value) in roles.as_object().cloned().unwrap_or_default() {
        body[key] = value;
    }

    app.put(format!("/api/admin/users/{}/roles", user.id))
        .json(body)
        .acting_as(me)
        .await
}

#[laravel::test]
async fn only_site_admins_can_set_roles(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    set_roles(&app, &s.sam, &s.sam, json!({ "is_admin": true }))
        .await
        .assert_forbidden();
    assert!(!s.sam.has_role(Role::SITE_ADMIN, None, None).await?);

    Ok(())
}

#[laravel::test]
async fn site_admin_gives_and_takes_roles(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    set_roles(&app, &s.admin, &s.sam, json!({ "is_event_admin": true }))
        .await
        .assert_ok()
        .assert_json(json!({ "is_admin": false, "is_event_admin": true }));
    set_roles(&app, &s.admin, &s.sam, json!({}))
        .await
        .assert_ok()
        .assert_json(json!({ "is_event_admin": false }));

    Ok(())
}

#[laravel::test]
async fn saving_site_roles_leaves_club_admins_alone(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    create!(UserRole {
        user_id: s.sam.id,
        role_id: Role::CLUB_ADMIN,
        club_id: s.club.id
    })
    .await?;

    set_roles(&app, &s.admin, &s.sam, json!({ "is_event_admin": true }))
        .await
        .assert_ok();

    assert!(s.sam.has_role(Role::CLUB_ADMIN, Some(s.club.id), None).await?);

    Ok(())
}

#[laravel::test]
async fn site_admin_cannot_remove_their_own_site_admin(app: Application) -> laravel::Result<()> {
    let s = setup().await?;

    set_roles(&app, &s.admin, &s.admin, json!({ "is_admin": false }))
        .await
        .assert_unprocessable();
    assert!(s.admin.has_role(Role::SITE_ADMIN, None, None).await?);

    Ok(())
}

#[laravel::test]
async fn admins_cannot_remove_their_own_event_admin_roles(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let cup = event("Cup").await?;
    for event_id in [None, Some(cup.id)] {
        create!(UserRole {
            user_id: s.admin.id,
            role_id: Role::EVENT_ADMIN,
            event_id
        })
        .await?;
    }

    set_roles(&app, &s.admin, &s.admin, json!({ "is_admin": true }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["is_event_admin"]);
    app.delete(format!("/api/events/{}/admins/{}", cup.id, s.admin.id))
        .header("accept", "application/json")
        .acting_as(&s.admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["user_id"]);

    assert!(s.admin.has_role(Role::EVENT_ADMIN, None, None).await?);
    assert!(s.admin.has_role(Role::EVENT_ADMIN, None, Some(cup.id)).await?);

    Ok(())
}

#[laravel::test]
async fn club_admins_are_removed_by_someone_else_not_themselves(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    for user in [&s.admin, &s.sam] {
        create!(UserRole {
            user_id: user.id,
            role_id: Role::CLUB_ADMIN,
            club_id: s.club.id
        })
        .await?;
        create!(ClubUser {
            club_id: s.club.id,
            user_id: user.id
        })
        .await?;
    }
    let member = |user: &User| format!("/api/clubs/{}/users/{}", s.club.id, user.id);

    app.delete(format!("{}/admin", member(&s.admin)))
        .header("accept", "application/json")
        .acting_as(&s.admin)
        .await
        .assert_unprocessable()
        .assert_invalid(&["user_id"]);
    // Leaving the club would drop the role too...
    app.delete(member(&s.sam))
        .header("accept", "application/json")
        .acting_as(&s.sam)
        .await
        .assert_unprocessable()
        .assert_invalid(&["user_id"]);
    assert!(s.admin.has_role(Role::CLUB_ADMIN, Some(s.club.id), None).await?);
    assert!(s.sam.has_role(Role::CLUB_ADMIN, Some(s.club.id), None).await?);

    app.delete(format!("{}/admin", member(&s.sam)))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    assert!(!s.sam.has_role(Role::CLUB_ADMIN, Some(s.club.id), None).await?);

    // No longer its admin; the other club admin removes them...
    app.delete(member(&s.sam)).acting_as(&s.admin).await.assert_no_content();

    Ok(())
}

#[laravel::test]
async fn a_club_can_have_several_admins(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let alex = User::factory().create().await?;

    for user in [&s.sam, &alex] {
        create!(ClubUser {
            club_id: s.club.id,
            user_id: user.id
        })
        .await?;
        app.post(format!("/api/clubs/{}/users/{}/admin", s.club.id, user.id))
            .acting_as(&s.admin)
            .await
            .assert_no_content();
    }

    for user in [&s.sam, &alex] {
        app.get(format!("/api/clubs/{}", s.club.id))
            .acting_as(user)
            .await
            .assert_json(json!({ "canEdit": true }));
    }

    app.get(format!("/api/clubs/{}", s.club.id))
        .acting_as(&s.admin)
        .await
        .assert_json_path("club.admin_ids", json!([s.sam.id, alex.id]));

    Ok(())
}

#[laravel::test]
async fn event_admin_runs_events_but_not_clubs(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let today = venue::now()?.date().to_string();
    let details =
        json!({ "name": "Spring cup", "event_type": 1, "date_start": today, "date_end": today, "timeouts": 1 });

    app.post("/api/events")
        .json(details.clone())
        .acting_as(&s.sam)
        .await
        .assert_forbidden();

    create!(UserRole {
        user_id: s.sam.id,
        role_id: Role::EVENT_ADMIN
    })
    .await?;

    app.post("/api/events")
        .json(details)
        .acting_as(&s.sam)
        .await
        .assert_created();
    let event = Event::query().first().await?.expect("the event was created");
    app.get(format!("/api/events/{}", event.id))
        .acting_as(&s.sam)
        .await
        .assert_json(json!({ "canEdit": true }));
    app.get(format!("/api/clubs/{}", s.club.id))
        .acting_as(&s.sam)
        .await
        .assert_json(json!({ "canEdit": false }));

    Ok(())
}

#[laravel::test]
async fn an_event_admin_runs_only_their_event(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let today = venue::now()?.date().to_string();
    let details = json!({ "name": "Renamed", "event_type": 1, "date_start": today, "date_end": today, "pitches": 1, "timeouts": 1 });
    let (mine, other) = (event("Mine").await?, event("Other").await?);

    app.post(format!("/api/events/{}/admins", mine.id))
        .json(json!({ "user_id": s.sam.id }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();

    app.get(format!("/api/events/{}", mine.id))
        .acting_as(&s.sam)
        .await
        .assert_json(json!({ "canEdit": true, "canAssignAdmins": false, "adminChoices": [] }))
        .assert_json_path("admins.0.id", s.sam.id);
    app.patch(format!("/api/events/{}", mine.id))
        .json(details.clone())
        .acting_as(&s.sam)
        .await
        .assert_no_content();

    app.get(format!("/api/events/{}", other.id))
        .acting_as(&s.sam)
        .await
        .assert_json(json!({ "canEdit": false }));
    app.patch(format!("/api/events/{}", other.id))
        .json(details.clone())
        .acting_as(&s.sam)
        .await
        .assert_forbidden();
    app.post("/api/events")
        .json(details.clone())
        .acting_as(&s.sam)
        .await
        .assert_forbidden();
    app.post(format!("/api/events/{}/admins", mine.id))
        .json(json!({ "user_id": s.admin.id }))
        .acting_as(&s.sam)
        .await
        .assert_forbidden();

    app.get(format!("/api/events/{}", mine.id))
        .acting_as(&s.admin)
        .await
        .assert_json_path(
            "admins",
            json!([{ "id": s.sam.id, "name": s.sam.name, "team": null, "global_role": null }]),
        );
    app.delete(format!("/api/events/{}/admins/{}", mine.id, s.sam.id))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    assert!(!s.sam.has_role(Role::EVENT_ADMIN, None, Some(mine.id)).await?);
    app.patch(format!("/api/events/{}", mine.id))
        .json(details)
        .acting_as(&s.sam)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn a_global_event_admin_can_add_event_admins(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let cup = event("Cup").await?;
    let alex = User::factory().create().await?;
    create!(UserRole {
        user_id: s.sam.id,
        role_id: Role::EVENT_ADMIN
    })
    .await?;
    let url = format!("/api/events/{}", cup.id);

    app.post(format!("{url}/admins"))
        .json(json!({ "user_id": alex.id }))
        .acting_as(&s.sam)
        .await
        .assert_no_content();
    app.get(&url)
        .acting_as(&alex)
        .await
        .assert_json(json!({ "canEdit": true }));

    // A global event admin who is also added to the event is flagged as global on its staff list...
    app.post(format!("{url}/admins"))
        .json(json!({ "user_id": s.sam.id }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    let admins = app.get(&url).acting_as(&s.admin).await.json()["admins"].clone();
    let role_of = |id: i64| {
        admins
            .as_array()
            .into_iter()
            .flatten()
            .find(|admin| admin["id"] == id)
            .map(|admin| admin["global_role"].clone())
    };
    assert_eq!(role_of(s.sam.id), Some(json!("Global event admin")));
    assert_eq!(role_of(alex.id), Some(Value::Null));

    // A site admin is labelled as such, even if they're also a global event admin...
    create!(UserRole {
        user_id: s.sam.id,
        role_id: Role::SITE_ADMIN
    })
    .await?;
    app.get(&url)
        .acting_as(&s.admin)
        .await
        .assert_json_fragment(json!({ "id": s.sam.id, "global_role": "Site admin" }));

    Ok(())
}

#[laravel::test]
async fn admin_choices_suggest_roster_players_then_past_event_admins(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let (cup, earlier) = (event("Cup").await?, event("Earlier cup").await?);
    let team = create!(Team {
        name: "Team",
        club_id: s.club.id
    })
    .await?;

    // Names chosen so plain alphabetical order would put the suggestions last...
    let player = create!(User::factory() { name: "Zed Player" }).await?;
    let past_admin = create!(User::factory() { name: "Yan Past" }).await?;
    create!(User::factory() { name: "Abe Nobody" }).await?;
    create!(EventRoster {
        event_id: cup.id,
        team_id: team.id,
        user_id: player.id
    })
    .await?;
    create!(ClubUser {
        club_id: s.club.id,
        user_id: player.id
    })
    .await?;
    create!(UserRole {
        user_id: past_admin.id,
        role_id: Role::EVENT_ADMIN,
        event_id: earlier.id
    })
    .await?;
    let url = format!("/api/events/{}", cup.id);

    app.post(format!("{url}/admins"))
        .json(json!({ "user_id": player.id }))
        .acting_as(&s.admin)
        .await
        .assert_no_content();
    app.get(&url).acting_as(&s.admin).await.assert_json_path(
        "admins",
        json!([{ "id": player.id, "name": "Zed Player", "team": "Team", "global_role": null }]),
    );
    app.delete(format!("{url}/admins/{}", player.id))
        .acting_as(&s.admin)
        .await
        .assert_no_content();

    let choices = app.get(&url).acting_as(&s.admin).await.json()["adminChoices"].clone();
    assert_eq!(
        choices[0],
        json!({ "id": player.id, "name": "Zed Player", "team": "Team", "club": "Test club", "past_admin": false, "global_role": null })
    );
    assert_eq!(
        choices[1],
        json!({ "id": past_admin.id, "name": "Yan Past", "team": null, "club": null, "past_admin": true, "global_role": null })
    );
    assert_eq!(choices[2]["past_admin"], json!(false));

    create!(UserRole {
        user_id: past_admin.id,
        role_id: Role::EVENT_ADMIN
    })
    .await?;
    app.get(&url)
        .acting_as(&s.admin)
        .await
        .assert_json_path("adminChoices.1.global_role", "Global event admin");

    Ok(())
}

#[laravel::test]
async fn only_site_and_club_admins_edit_rosters(app: Application) -> laravel::Result<()> {
    let s = setup().await?;
    let cup = event("Cup").await?;
    let team = create!(Team {
        name: "Team",
        club_id: s.club.id
    })
    .await?;
    create!(EventTeam {
        event_id: cup.id,
        team_id: team.id,
        active: true
    })
    .await?;
    let player = User::factory().create().await?;
    create!(ClubUser {
        club_id: s.club.id,
        user_id: player.id
    })
    .await?;
    let url = format!("/api/events/{}/teams/{}/roster", cup.id, team.id);

    let global_event_admin = User::factory().with_role(Role::EVENT_ADMIN).create().await?;
    let this_event_admin = User::factory().create().await?;
    create!(UserRole {
        user_id: this_event_admin.id,
        role_id: Role::EVENT_ADMIN,
        event_id: cup.id
    })
    .await?;

    for user in [&global_event_admin, &this_event_admin] {
        app.get(format!("/api/events/{}", cup.id))
            .acting_as(user)
            .await
            .assert_json_path("rosters.0.canManage", false);
        app.post(&url)
            .json(json!({ "user_id": player.id }))
            .acting_as(user)
            .await
            .assert_forbidden();
    }

    create!(UserRole {
        user_id: s.sam.id,
        role_id: Role::CLUB_ADMIN,
        club_id: s.club.id
    })
    .await?;
    app.get(format!("/api/events/{}", cup.id))
        .acting_as(&s.sam)
        .await
        .assert_json_path("rosters.0.canManage", true);
    app.post(&url)
        .json(json!({ "user_id": player.id }))
        .acting_as(&s.sam)
        .await
        .assert_created();

    app.delete(format!("{url}/{}", player.id))
        .acting_as(&s.admin)
        .await
        .assert_successful();

    Ok(())
}
