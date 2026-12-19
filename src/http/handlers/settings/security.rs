use laravel::inertia::{self, Page, props};

pub async fn edit() -> Page {
    inertia::render("settings/security", props! { canManageTwoFactor => false })
}
