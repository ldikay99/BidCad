//! The database as files: what the administrator runs once, and the migrations.
//!
//! The running server never migrates with its own two roles. `bidcad-server migrate` connects as `bidcad_owner`.

/// The migrations in `migrations/`, built into the program.
pub static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// The five roles. Run once for each PostgreSQL instance, by its administrator.
pub const ROLES: &str = include_str!("../setup/roles.sql");

/// Prepares one empty database. Run once in it, by the administrator, after [`ROLES`].
pub const DATABASE: &str = include_str!("../setup/database.sql");
