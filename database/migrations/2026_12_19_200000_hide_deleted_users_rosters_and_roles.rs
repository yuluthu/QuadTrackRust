use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Deleted rows stay as a record of what was there; a set deleted_at hides them...
    for table in ["users", "event_rosters", "user_roles"] {
        tx.schema()
            .alter(table, |table| {
                table.soft_deletes();
            })
            .await?;
    }

    // Null once deleted, so a hidden row never clashes with a new one...
    tx.schema()
        .alter("event_rosters", |table| {
            table
                .boolean("current")
                .nullable()
                .virtual_as(db::raw!("IF(deleted_at IS NULL, 1, NULL)"));
        })
        .await?;

    tx.schema()
        .alter("event_rosters", |table| {
            table.drop_unique(["event_id", "user_id"]);
            table.drop_unique(["event_id", "team_id", "shirt_number"]);
            table.unique(["event_id", "user_id", "current"]);
            table.unique(["event_id", "team_id", "shirt_number", "current"]);
        })
        .await
}
