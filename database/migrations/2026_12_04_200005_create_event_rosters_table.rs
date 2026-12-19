use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("event_rosters", |table| {
            table.id();
            table.big_integer("event_id");
            table.big_integer("team_id");
            table.big_integer("user_id");
            table.integer("shirt_number").nullable();
            table.timestamps();
            // A player can be on only one roster per event...
            table.unique(["event_id", "user_id"]);
            // A number belongs to one player per team per event; nulls don't clash...
            table.unique(["event_id", "team_id", "shirt_number"]);
            table.index(["event_id", "team_id"]);
        })
        .await
}
