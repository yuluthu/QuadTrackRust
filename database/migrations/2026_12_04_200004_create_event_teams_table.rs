use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("event_teams", |table| {
            table.id();
            table.big_integer("event_id");
            table.big_integer("team_id");
            table.boolean("active").default(true);
            table.timestamps();
        })
        .await
}
