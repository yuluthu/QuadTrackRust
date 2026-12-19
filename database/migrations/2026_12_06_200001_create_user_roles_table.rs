use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A role with no club or event covers everything; with one, only that club or event...
    tx.schema()
        .create("user_roles", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("role_id").constrained().cascade_on_delete();
            table.foreign_id("club_id").nullable().constrained().cascade_on_delete();
            table.foreign_id("event_id").nullable().constrained().cascade_on_delete();
            table.timestamps();
            table.unique(["user_id", "role_id", "club_id", "event_id"]);
        })
        .await
}
