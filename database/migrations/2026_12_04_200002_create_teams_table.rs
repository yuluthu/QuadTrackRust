use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("teams", |table| {
            table.id();
            table.string("name");
            // Short name screen readers say in game announcements, e.g. "Owls"...
            table.string("shorthand_name").length(20).nullable();
            table.big_integer("club_id");
            table.timestamps();
        })
        .await
}
