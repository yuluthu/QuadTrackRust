use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("roles", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;

    // Fixed rows; the ids are the constants in models::Role...
    db::query!(
        tx,
        "INSERT INTO roles (id, name) VALUES (1, 'Site admin'), (2, 'Event admin'), (3, 'Club admin')"
    )
    .insert()
    .await?;

    Ok(())
}
