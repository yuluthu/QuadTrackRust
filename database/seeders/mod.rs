mod demo_data;

use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

pub use demo_data::demo_data;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;

    demo_data().await
}
