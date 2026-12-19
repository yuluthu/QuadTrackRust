use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("clubs", |table| {
            table.id();
            table.string("name");
            table.string("logo").nullable();
            table.integer("club_type");
            table.string("location").nullable();
            table.boolean("active");
            table.timestamps();
        })
        .await
}
