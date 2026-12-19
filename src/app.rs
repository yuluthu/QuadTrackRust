use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;
use laravel::validation::PasswordRule;
use laravel::{Application, inertia};

use crate::http::middleware::{HandleInertiaRequests, handle_appearance};
use crate::models::ActiveUsers;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            app.instance(ActiveUsers);

            if app.config().app.env.is_production() {
                app.instance(PasswordRule::min(12).letters().mixed_case().numbers().symbols());
            }
        })
        .with_auth(|auth, _| {
            auth.session::<ActiveUsers>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            // Apache on the same server terminates HTTPS (deploy/apache.conf)...
            middleware.trust_proxies(["127.0.0.1"]);
            // The browser sets and reads these itself...
            middleware.replace(EncryptCookies::except([
                "appearance",
                "font",
                "text_size",
                "sidebar_state",
            ]));
            middleware.web(|web| {
                web.append(handle_appearance)
                    .append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
