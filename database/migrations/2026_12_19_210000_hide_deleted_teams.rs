use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A deleted team's row stays, so the events it finished still show its name and results...
    tx.schema()
        .alter("teams", |table| {
            table.soft_deletes();
        })
        .await
}
