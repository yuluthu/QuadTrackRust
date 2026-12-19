use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("games", |table| {
            table.id();
            table.big_integer("event_id").index();
            table.big_integer("team_a_id");
            table.big_integer("team_b_id");
            // Wall-clock time at the venue, as entered...
            table.date_time("start_time");
            // One game per pitch per slot is checked when saving, not by an index, as slots are a time window...
            table.integer("pitch").default(1);
            // First time the game clock was started; the fixture is locked after this...
            table.timestamp("started_at").nullable();
            // Clock time banked before the current run, in milliseconds...
            table.big_integer("clock_elapsed").default(0);
            // Unix milliseconds when the clock was last started; null while paused...
            table.big_integer("clock_started_ms").nullable();
            // Time the clock has actually run, banked at each pause; nudging the clock never changes it...
            table.big_integer("clock_run_ms").default(0);
            table.timestamp("finished_at").nullable();
            // Handed out on paper by admins; it never changes, so a written-down code stays valid...
            table.string("timekeeper_code").length(6);
            // The non-admin who entered the code; only they (and admins) can run the game...
            table.big_integer("timekeeper_id").nullable();
            table.timestamps();
        })
        .await
}
