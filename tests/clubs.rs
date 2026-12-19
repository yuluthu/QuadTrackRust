use app::models::{Club, ClubUser, Role, Team, User, UserRole};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_site_admin_creates_a_club_with_its_first_team_and_a_logo(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    let admin = User::factory().with_role(Role::SITE_ADMIN).create().await?;
    let location = app::support::uk_places()[0].clone();

    let response = app
        .post("/api/clubs")
        .header("accept", "application/json")
        .attach("logo", Attachment::fake_image("crest.png", 64, 64))
        .form([
            ("name", "Harriers Quadball"),
            ("club_type", "1"),
            ("location", location.as_str()),
            ("active", "1"),
        ])
        .acting_as(&admin)
        .await;
    response.assert_created();

    let club = Club::find(response.json()["id"].as_i64().unwrap_or_default())
        .await?
        .expect("the club was created");
    assert!(club.active);
    disk.assert_exists(club.logo.as_deref().unwrap_or_default()).await;
    // A club's first team shares its name, and its creator joins it...
    assert!(
        Team::query()
            .filter(Team::club_id.eq(club.id) & Team::name.eq("Harriers Quadball"))
            .exists()
            .await?
    );
    assert!(
        ClubUser::query()
            .filter(ClubUser::user_id.eq(admin.id) & ClubUser::club_id.eq(club.id))
            .exists()
            .await?
    );

    // An edit sent as a form with a PATCH, as the clubs page does, and switched off with "0"...
    app.patch(format!("/api/clubs/{}", club.id))
        .header("accept", "application/json")
        .form([
            ("name", "Harriers Quadball"),
            ("club_type", "2"),
            ("location", location.as_str()),
            ("active", "0"),
        ])
        .acting_as(&admin)
        .await
        .assert_no_content();
    let club = Club::find(club.id).await?.expect("the club exists");
    assert!(!club.active);
    assert_eq!(club.club_type, 2);

    Ok(())
}

#[laravel::test]
async fn only_site_admins_create_clubs_and_club_admins_edit_their_own(app: Application) -> laravel::Result<()> {
    let admin = User::factory().with_role(Role::SITE_ADMIN).create().await?;
    let player = User::factory().create().await?;
    let location = app::support::uk_places()[0].clone();
    let details = json!({ "name": "Harriers Quadball", "club_type": 1, "location": location, "active": true });

    app.post("/api/clubs")
        .json(details.clone())
        .acting_as(&player)
        .await
        .assert_forbidden();
    let club = app
        .post("/api/clubs")
        .json(details.clone())
        .acting_as(&admin)
        .await
        .json()["id"]
        .as_i64()
        .unwrap_or_default();

    app.patch(format!("/api/clubs/{club}"))
        .json(details.clone())
        .acting_as(&player)
        .await
        .assert_forbidden();
    laravel::model::create!(UserRole {
        user_id: player.id,
        role_id: Role::CLUB_ADMIN,
        club_id: club
    })
    .await?;
    app.patch(format!("/api/clubs/{club}"))
        .json(details)
        .acting_as(&player)
        .await
        .assert_no_content();

    Ok(())
}

#[laravel::test]
async fn a_club_admin_sees_names_but_no_emails(app: Application) -> laravel::Result<()> {
    let club = create!(Club {
        name: "Home club",
        club_type: 1,
        active: true
    })
    .await?;
    let admin = User::factory().create().await?;
    let member = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    for user in [&admin, &member] {
        create!(ClubUser {
            club_id: club.id,
            user_id: user.id
        })
        .await?;
    }
    create!(UserRole {
        user_id: admin.id,
        role_id: Role::CLUB_ADMIN,
        club_id: club.id
    })
    .await?;

    let response = app.get(format!("/api/clubs/{}", club.id)).acting_as(&admin).await;

    response
        .assert_ok()
        .assert_json_path("canEdit", true)
        .assert_json_fragment(json!({ "id": member.id, "name": member.name }))
        .assert_json_fragment(json!({ "id": stranger.id, "name": stranger.name }));
    for user in [&admin, &member, &stranger] {
        response.assert_dont_see(user.email.as_deref().expect("factory users have an email"));
    }

    Ok(())
}

#[laravel::test]
async fn club_admins_add_and_remove_players_who_have_one_club_each(app: Application) -> laravel::Result<()> {
    let mut clubs = Vec::new();
    for name in ["Home club", "Other club"] {
        clubs.push(
            create!(Club {
                name,
                club_type: 1,
                active: true
            })
            .await?,
        );
    }
    let site_admin = User::factory().with_role(Role::SITE_ADMIN).create().await?;
    let club_admin = User::factory().create().await?;
    create!(UserRole {
        user_id: club_admin.id,
        role_id: Role::CLUB_ADMIN,
        club_id: clubs[0].id
    })
    .await?;
    let player = User::factory().create().await?;
    let members = |club: usize| format!("/api/clubs/{}/users", clubs[club].id);
    let add = |club: usize, me| {
        app.post(members(club))
            .json(json!({ "user_id": player.id }))
            .acting_as(me)
    };

    add(0, &player).await.assert_forbidden();
    add(1, &club_admin).await.assert_forbidden();
    add(0, &club_admin).await.assert_no_content();
    add(1, &site_admin)
        .await
        .assert_unprocessable()
        .assert_json_path("errors.user_id.0", "That player is already associated with a club.");

    // Leaving takes the club admin role along...
    create!(UserRole {
        user_id: player.id,
        role_id: Role::CLUB_ADMIN,
        club_id: clubs[0].id
    })
    .await?;
    let membership = format!("{}/{}", members(0), player.id);
    app.delete(&membership)
        .acting_as(&User::factory().create().await?)
        .await
        .assert_forbidden();
    app.delete(&membership).acting_as(&club_admin).await.assert_no_content();
    assert!(!player.can_manage_club(clubs[0].id).await?);
    app.delete(&membership).acting_as(&club_admin).await.assert_not_found();

    add(1, &site_admin).await.assert_no_content();

    Ok(())
}

#[laravel::test]
async fn only_a_site_admin_makes_or_removes_club_admins_from_the_clubs_players(
    app: Application,
) -> laravel::Result<()> {
    let club = create!(Club {
        name: "Home club",
        club_type: 1,
        active: true
    })
    .await?;
    let site_admin = User::factory().with_role(Role::SITE_ADMIN).create().await?;
    let club_admin = User::factory().create().await?;
    let player = User::factory().create().await?;
    create!(UserRole {
        user_id: club_admin.id,
        role_id: Role::CLUB_ADMIN,
        club_id: club.id
    })
    .await?;
    let url = format!("/api/clubs/{}/users/{}/admin", club.id, player.id);

    app.post(&url)
        .header("accept", "application/json")
        .acting_as(&site_admin)
        .await
        .assert_unprocessable()
        .assert_json_path("errors.user_id.0", "Choose a player from this club.");

    create!(ClubUser {
        club_id: club.id,
        user_id: player.id
    })
    .await?;
    app.post(&url).acting_as(&club_admin).await.assert_forbidden();
    app.post(&url).acting_as(&site_admin).await.assert_no_content();
    app.delete(&url).acting_as(&club_admin).await.assert_forbidden();
    assert!(player.can_manage_club(club.id).await?);
    app.delete(&url).acting_as(&site_admin).await.assert_no_content();
    assert!(!player.can_manage_club(club.id).await?);

    Ok(())
}
