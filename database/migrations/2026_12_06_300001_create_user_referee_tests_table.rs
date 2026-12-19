use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Tests a user says they've passed; nobody checks them...
    tx.schema()
        .create("user_referee_tests", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("referee_test_id").constrained().cascade_on_delete();
            table.timestamps();
            table.unique(["user_id", "referee_test_id"]);
        })
        .await
}
