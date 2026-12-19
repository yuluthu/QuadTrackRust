use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("referee_tests", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;

    // Fixed rows; the ids are the constants in models::RefereeTest...
    db::query!(
        tx,
        "INSERT INTO referee_tests (id, name) VALUES (1, 'Head referee'), (2, 'Assistant referee'), (3, 'Flag referee')"
    )
    .insert()
    .await?;

    Ok(())
}
