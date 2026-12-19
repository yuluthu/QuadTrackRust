use laravel::config::database::{ConnectionConfig, Database, MySqlOptions};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    let mut options = MySqlOptions::new()
        .host(env.get::<String>("DB_HOST").unwrap_or_else(|| "127.0.0.1".into()))
        .port(env.get("DB_PORT").unwrap_or(3306))
        .username(env.get::<String>("DB_USERNAME").unwrap_or_else(|| "root".into()))
        .database(env.require::<String>("DB_DATABASE"));
    options.password = env.get("DB_PASSWORD");

    // Production runs MySQL and local development MariaDB; DB_CONNECTION picks which...
    database
        .add_connection("mysql", ConnectionConfig::mysql(options.clone()))
        .add_connection("mariadb", ConnectionConfig::mariadb(options))
        .apply_env(env);

    database
}
