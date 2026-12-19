use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let user = match user {
            Some(user) => {
                let is_admin = user.is_admin().await?;
                let mut user = serde_json::to_value(&user)?;
                user["is_admin"] = json!(is_admin);
                user
            }
            None => Value::Null,
        };

        Ok(props! {
            name => laravel::config().app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            auth => json!({ "user": user }),
            sidebarOpen => request.cookie("sidebar_state").is_none_or(|state| state == "true"),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
