use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Who is scheduled to officiate a game; positions and slot counts live in models::Position...
    tx.schema()
        .create("game_officials", |table| {
            table.id();
            table.foreign_id("game_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.integer("position");
            table.integer("slot");
            table.timestamps();
            table.unique(["game_id", "position", "slot"]);
            table.unique(["game_id", "user_id"]);
        })
        .await
}
