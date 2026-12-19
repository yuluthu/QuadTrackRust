use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("events", |table| {
            table.id();
            table.string("name");
            table.string("logo").nullable();
            table.integer("event_type");
            table.date("date_start");
            table.date("date_end");
            table.integer("pitches").default(1);
            // How many timeouts each team gets per game at this event...
            table.integer("timeouts").default(1);
            table.timestamps();
        })
        .await
}
