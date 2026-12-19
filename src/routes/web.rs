use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::api::{
    admin as api_admin, admin_users, board, card_releases, club_admins, club_members, clubs, deleted_records,
    event_admins, event_logos, event_officials, event_rosters, event_stats, event_teams, events as api_events,
    game_clocks, game_events, game_officials, games, role_restores, roster_restores, team_restores, teams, timekeepers,
    user_restores, user_roles,
};
use crate::http::handlers::settings::{password, profile, security};
use crate::http::handlers::{
    admin, club_teams, dashboard, event_games, events, home, new_passwords, password_resets, registrations, sessions,
};

pub fn routes(route: &mut Router) {
    route.get("/", home::show);
    route.inertia("/clubs", "clubs/index");
    route.inertia("/events", "events/index");
    route.get("/events/{event}", events::show);
    route.get("/events/{event}/games/{game}", event_games::show);
    route.get("/clubs/{club}/teams", club_teams::index);
    // Old /tournaments links (bookmarks, shared games) keep working...
    route.permanent_redirect("/tournaments", "/events");
    route.permanent_redirect("/tournaments/{*path}", "/events/{*path}");

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
        route.get("/register", registrations::create);
        route.post("/register", registrations::store);
        route.get("/forgot-password", password_resets::create);
        route.post("/forgot-password", password_resets::store);
        route.get("/reset-password/{token}", new_passwords::create);
        route.post("/reset-password", new_passwords::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);
        route.get("/dashboard", dashboard::show);
        route.inertia("/teams", "teams/index");
        route.get("/admin", admin::show);

        route.redirect("/settings", "/settings/profile");
        route.get("/settings/profile", profile::edit);
        route.patch("/settings/profile", profile::update);
        route.get("/settings/security", security::edit);
        route
            .put("/settings/password", password::update)
            .middleware(Throttle::per_minute(6).bucket("password"));
        route.inertia("/settings/appearance", "settings/appearance");
    });

    // The pages fetch these with the session cookie, so they live in the web group rather than the stateless api one...
    route.prefix("/api").group(api);

    route.fallback(async || laravel::abort(404));
}

fn api(route: &mut Router) {
    route.get("/board", board::show);
    route.get("/clubs", clubs::index);
    route.get("/clubs/{club}", clubs::show);
    route.get("/events", api_events::index);
    route.get("/events/{event}", api_events::show);
    route.get("/events/{event}/stats", event_stats::show);
    route.get("/events/{event}/games/{game}", games::show);
    route.get("/events/{event}/games/{game}/officials", game_officials::show);

    route.middleware(Authenticate).group(|route| {
        route.get("/admin", api_admin::show);
        route.post("/admin/users", admin_users::store);
        route.delete("/admin/users/{user}", admin_users::destroy);
        route.put("/admin/users/{user}/roles", user_roles::update);
        route.get("/admin/deleted", deleted_records::index);
        route.post("/admin/users/{user}/restore", user_restores::store);
        route.post("/admin/teams/{team}/restore", team_restores::store);
        route.post("/admin/rosters/{roster}/restore", roster_restores::store);
        route.post("/admin/roles/{role}/restore", role_restores::store);

        route.post("/clubs", clubs::store);
        route.patch("/clubs/{club}", clubs::update);
        route.post("/clubs/{club}/users", club_members::store);
        route.delete("/clubs/{club}/users/{user}", club_members::destroy);
        route.post("/clubs/{club}/users/{user}/admin", club_admins::store);
        route.delete("/clubs/{club}/users/{user}/admin", club_admins::destroy);

        route.get("/teams", teams::index);
        route.post("/teams", teams::store);
        route.patch("/teams/{team}", teams::update);
        route.delete("/teams/{team}", teams::destroy);

        route.post("/events", api_events::store);
        route.patch("/events/{event}", api_events::update);
        route.post("/events/{event}/logo", event_logos::store);
        route.post("/events/{event}/admins", event_admins::store);
        route.delete("/events/{event}/admins/{user}", event_admins::destroy);
        route.post("/events/{event}/teams", event_teams::store);
        route.post("/events/{event}/teams/{team}/roster", event_rosters::store);
        route.patch("/events/{event}/teams/{team}/roster/{user}", event_rosters::update);
        route.delete("/events/{event}/teams/{team}/roster/{user}", event_rosters::destroy);
        route.get("/events/{event}/officials", event_officials::index);

        route.post("/events/{event}/games", games::store);
        route.patch("/events/{event}/games/{game}", games::update);
        route.delete("/events/{event}/games/{game}", games::destroy);
        route.post("/events/{event}/games/{game}/events", game_events::store);
        route.patch("/events/{event}/games/{game}/events/{game_event}", game_events::update);
        route.delete("/events/{event}/games/{game}/events/{game_event}", game_events::destroy);
        route.post(
            "/events/{event}/games/{game}/events/{game_event}/release",
            card_releases::store,
        );
        // Five tries a minute, so nobody can guess a code...
        route
            .post("/events/{event}/games/{game}/timekeeper", timekeepers::store)
            .middleware(Throttle::per_minute(5).bucket("timekeeper"));
        route.delete("/events/{event}/games/{game}/timekeeper", timekeepers::destroy);
        route.put("/events/{event}/games/{game}/clock", game_clocks::update);
        route.put(
            "/events/{event}/games/{game}/officials/{position}/{slot}",
            game_officials::update,
        );
        route.delete(
            "/events/{event}/games/{game}/officials/{position}/{slot}",
            game_officials::destroy,
        );
    });
}
