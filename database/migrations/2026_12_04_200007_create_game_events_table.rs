use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("game_events", |table| {
            table.id();
            table.big_integer("game_id").index();
            table.big_integer("team_id");
            table.big_integer("player_id").nullable();
            // Kept on the event so it reads the same if the roster changes later...
            table.integer("shirt_number").nullable();
            // For a player who isn't on the roster...
            table.string("player_name").nullable();
            // Why a card was given; only set on cards...
            table.string("reason").nullable();
            table.integer("type_id");
            table.integer("minute").default(0);
            table.integer("second").default(0);
            // The game's run time, in seconds, when the event was recorded. Card timers count from it...
            table.integer("run_second").default(0);
            // Run time, in seconds, when a scorer released a carded player early...
            table.integer("released_second").nullable();
            table.boolean("reverted").default(false);
            table.timestamps();
        })
        .await
}
