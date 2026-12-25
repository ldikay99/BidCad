//! A database of its own for each test, with the real roles (feature `testing`, for tests of all server crates).
//!
//! The PostgreSQL instance comes from `scripts/test-db.sh`. The migrations run once, into a template; every test gets a
//! copy of it. Connections of the tests are the two roles of the server. The administrator is there to put in what a
//! test starts from and to take a defence out, never to prove a wall: it sees through all of them.

use std::str::FromStr;

use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, ConnectOptions, Connection, Executor, PgConnection, PgPool};

use crate::schema;

/// Where the instance is. Without it tests with a database are left out, unless [`REQUIRED`] is set (the gate).
pub const URL: &str = "BIDCAD_TEST_DATABASE_URL";
pub const REQUIRED: &str = "BIDCAD_REQUIRE_TEST_DB";

type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct TestDatabase {
    name: String,
    instance: PgConnectOptions,
    /// The administrator. See the note of this module.
    pub admin: PgPool,
    /// `bidcad_app`, the role for content.
    pub app: PgPool,
    /// `bidcad_auth`, the role for accounts, companies and payments.
    pub auth: PgPool,
}

impl TestDatabase {
    /// `None` when there is no instance and none is required.
    pub async fn create() -> Result<Option<Self>, Error> {
        let url = match std::env::var(URL) {
            Ok(url) => url,
            Err(_) if std::env::var_os(REQUIRED).is_none() => {
                eprintln!("\nNOT TESTED: {URL} is not set. Run: bash scripts/test-db.sh run COMMAND\n");
                return Ok(None);
            }
            Err(_) => return Err(format!("{URL} is not set, and {REQUIRED} asks for it").into()),
        };
        Self::create_in(PgConnectOptions::from_str(&url)?.disable_statement_logging()).await.map(Some)
    }

    /// Refuses an instance that does not say that it may be thrown away: here roles get new passwords and databases go.
    pub async fn create_in(instance: PgConnectOptions) -> Result<Self, Error> {
        let mut root = PgConnection::connect_with(&instance).await?;
        let throwaway: Option<String> = sqlx::query_scalar("select current_setting('bidcad.throwaway', true)").fetch_one(&mut root).await?;
        if throwaway.as_deref() != Some("on") {
            return Err(format!("{URL} is no throwaway instance. Only scripts/test-db.sh starts one").into());
        }
        let template = template(&mut root, &instance).await?;
        let name = format!("bidcad_t_{}", uuid::Uuid::new_v4().simple());
        root.execute(AssertSqlSafe(format!("create database {name} template {template}"))).await?;
        root.close().await?;

        let pool = |role: &str| PgPoolOptions::new().max_connections(12).connect_lazy_with(instance.clone().username(role).database(&name));
        let admin = PgPoolOptions::new().max_connections(4).connect_lazy_with(instance.clone().database(&name));
        // Rights on a database are not copied with it.
        sqlx::raw_sql(schema::DATABASE).execute(&admin).await?;
        Ok(Self { app: pool("bidcad_app"), auth: pool("bidcad_auth"), admin, instance, name })
    }

    /// Removes the database. After a failed test it stays until the instance goes.
    pub async fn remove(self) -> Result<(), Error> {
        self.app.close().await;
        self.auth.close().await;
        self.admin.close().await;
        let mut root = PgConnection::connect_with(&self.instance).await?;
        root.execute(AssertSqlSafe(format!("drop database {} with (force)", self.name))).await?;
        Ok(root.close().await?)
    }
}

/// The migrated database all others are copied from. Made once, by whoever comes first.
async fn template(root: &mut PgConnection, instance: &PgConnectOptions) -> Result<String, Error> {
    let mut hash = Sha256::new();
    hash.update(schema::ROLES);
    hash.update(schema::DATABASE);
    for migration in schema::MIGRATIONS.iter() {
        hash.update(&migration.checksum);
    }
    let tag: String = hash.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
    let name = format!("bidcad_template_{tag}");

    root.execute("select pg_advisory_lock(20261224)").await?;
    let there: bool = sqlx::query_scalar("select exists (select from pg_database where datname = $1)").bind(&name).fetch_one(&mut *root).await?;
    if !there {
        let raw = format!("{name}_raw");
        root.execute(AssertSqlSafe(format!("drop database if exists {raw} with (force)"))).await?;
        root.execute(AssertSqlSafe(format!("create database {raw}"))).await?;
        sqlx::raw_sql(schema::ROLES).execute(&mut *root).await?;
        // The roles get the password of the throwaway instance, which was drawn when it started.
        let password = instance.to_url_lossy().password().unwrap_or_default().to_owned();
        for role in ["bidcad_owner", "bidcad_app", "bidcad_auth"] {
            root.execute(AssertSqlSafe(format!("alter role {role} password '{}'", password.replace('\'', "''")))).await?;
        }
        let mut admin = PgConnection::connect_with(&instance.clone().database(&raw)).await?;
        sqlx::raw_sql(schema::DATABASE).execute(&mut admin).await?;
        admin.close().await?;
        let mut owner = PgConnection::connect_with(&instance.clone().username("bidcad_owner").database(&raw)).await?;
        schema::MIGRATIONS.run(&mut owner).await?;
        owner.close().await?;
        root.execute(AssertSqlSafe(format!("alter database {raw} rename to {name}"))).await?;
    }
    root.execute("select pg_advisory_unlock(20261224)").await?;
    Ok(name)
}
