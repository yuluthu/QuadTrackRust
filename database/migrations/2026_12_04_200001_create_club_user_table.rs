use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("club_user", |table| {
            table.id();
            table.foreign_id("club_id").constrained().cascade_on_delete();
            // A player belongs to at most one club...
            table.foreign_id("user_id").unique().constrained().cascade_on_delete();
            table.timestamps();
            table.unique(["club_id", "user_id"]);
        })
        .await
}
