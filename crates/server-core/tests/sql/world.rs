//! The people and drawings of `world.sql`, and how a test speaks as one of them.

use std::future::Future;
use std::pin::Pin;

use bidcad_server_core::testing::TestDatabase;
use sqlx::{AssertSqlSafe, PgConnection, PgPool, Postgres, Transaction};

/// What a check found: nothing, or what is wrong.
pub type Found = Result<(), String>;
/// A check, to be run as things are and again without its defence.
pub type Check = for<'a> fn(&'a World) -> Pin<Box<dyn Future<Output = Found> + Send + 'a>>;

pub struct World {
    pub db: TestDatabase,
}

/// Who asks, and where. Empty words are not set at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asks<'a> {
    pub tenant: &'a str,
    pub account: &'a str,
    pub session: &'a str,
}

/// `who` in `tenant`, at the place where they are logged in.
pub fn asks<'a>(who: &'a str, tenant: &'a str) -> Asks<'a> {
    Asks { tenant, account: who, session: who }
}

pub fn say(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn same<T: PartialEq + std::fmt::Debug>(what: impl std::fmt::Display, got: T, want: T) -> Found {
    if got == want { Ok(()) } else { Err(format!("{what}: got {got:?}, want {want:?}")) }
}

/// The code of the error, or `None` when it went through.
pub fn refused<T>(result: Result<T, sqlx::Error>) -> Option<String> {
    result.err().map(|e| e.as_database_error().and_then(|d| d.code().map(|c| c.into_owned())).unwrap_or_else(|| e.to_string()))
}

/// No right to the table, column or function, or a row the policy does not let in.
pub const NO_RIGHT: &str = "42501";
pub const NOT_UNIQUE: &str = "23505";
/// A value or a step that must not happen at all.
pub const NEVER: &str = "23514";
pub const DEADLOCK: &str = "40P01";
/// `lock_people()` was forgotten, or called too late.
pub const FORGOTTEN: &str = "55000";

/// The call that comes before every change of people, seats and invitations.
pub fn lock(people: &[&str]) -> String {
    let people = people.iter().map(|p| format!("test.id('{p}')")).collect::<Vec<_>>().join(", ");
    format!("select bidcad.lock_people(array[{people}]::uuid[])::text")
}
/// The call that comes before that when seats are put in.
pub fn lock_order(order: &str) -> String {
    format!("select bidcad.lock_order(test.id('{order}'))")
}
/// Says that everybody is locked, and lies: what a program could do that sets the note by itself.
pub const PRETEND: &str = "select set_config('bidcad.locked', string_agg(bidcad.tenant() || '/' || id, ' '), true) from test.names";

impl World {
    /// `None` without a database (see `testing`).
    pub async fn new() -> Option<Self> {
        let db = TestDatabase::create().await.expect("test database")?;
        sqlx::raw_sql(include_str!("world.sql")).execute(&db.admin).await.expect("world.sql");
        sqlx::raw_sql(include_str!("stand_ins.sql")).execute(&db.admin).await.expect("stand_ins.sql");
        Some(Self { db })
    }

    pub async fn done(self) {
        self.db.remove().await.expect("remove the database");
    }

    /// As the administrator: to prepare something, or to look behind the walls. Never to prove one.
    pub async fn admin(&self, sql: &str) -> Result<(), String> {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned())).execute(&self.db.admin).await.map(drop).map_err(|e| format!("{e}\n{sql}"))
    }
    pub async fn truth<T>(&self, sql: &str) -> T
    where
        T: for<'r> sqlx::Decode<'r, Postgres> + sqlx::Type<Postgres> + Send + Unpin,
    {
        sqlx::query_scalar(AssertSqlSafe(sql.to_owned())).fetch_one(&self.db.admin).await.unwrap_or_else(|e| panic!("{e}\n{sql}"))
    }

    /// A transaction for content.
    pub async fn app(&self, who: Asks<'_>) -> Transaction<'static, Postgres> {
        begin(&self.db.app, who, who.account.is_empty()).await
    }
    /// A transaction for accounts, companies and payments. Without an account it says that nobody asks, as a job does.
    pub async fn auth(&self, who: Asks<'_>) -> Transaction<'static, Postgres> {
        begin(&self.db.auth, who, who.account.is_empty()).await
    }
    /// The same, but the server forgot to say who asks, and that nobody does.
    pub async fn forgot(&self, tenant: &str) -> Transaction<'static, Postgres> {
        begin(&self.db.auth, Asks { tenant, account: "", session: "" }, false).await
    }
    /// The same as `auth`, with every order and everybody locked. Who belongs to another workspace cannot do that, so they pretend.
    pub async fn people(&self, who: Asks<'_>) -> Transaction<'static, Postgres> {
        let mut tx = self.auth(who).await;
        touch(&mut tx, "select bidcad.lock_order(id) from bidcad.payment_orders where tenant_id = bidcad.owned(); savepoint before_lock")
            .await
            .expect("orders");
        if touch(&mut tx, "select bidcad.lock_people(array(select id from test.names))").await.is_err() {
            touch(&mut tx, &format!("rollback to before_lock; {PRETEND}")).await.expect("pretend");
        }
        tx
    }
}

async fn begin(pool: &PgPool, who: Asks<'_>, nobody: bool) -> Transaction<'static, Postgres> {
    let mut tx = pool.begin().await.expect("connection");
    let session = if who.session.is_empty() { String::new() } else { format!("session {}", who.session) };
    for (name, word) in [("bidcad.tenant", who.tenant), ("bidcad.account", who.account), ("bidcad.session", session.as_str())] {
        if !word.is_empty() {
            sqlx::query("select set_config($1, md5($2)::uuid::text, true)").bind(name).bind(word).execute(&mut *tx).await.expect("set_config");
        }
    }
    if nobody {
        touch(&mut tx, "select set_config('bidcad.nobody', 'on', true)").await.expect("set_config");
    }
    tx
}

/// Statements with `;` between them: all but the last are run here.
async fn all_but_the_last<'s>(db: &mut PgConnection, sql: &'s str) -> Result<&'s str, sqlx::Error> {
    let Some((before, last)) = sql.rsplit_once(';') else { return Ok(sql) };
    for one in before.split(';') {
        sqlx::query(AssertSqlSafe(one.to_owned())).execute(&mut *db).await?;
    }
    Ok(last)
}

/// One column of text of every row.
pub async fn words(db: &mut PgConnection, sql: &str) -> Result<Vec<String>, sqlx::Error> {
    let last = all_but_the_last(db, sql).await?;
    sqlx::query_scalar(AssertSqlSafe(last.to_owned())).fetch_all(db).await
}
/// How many rows it touched.
pub async fn touch(db: &mut PgConnection, sql: &str) -> Result<u64, sqlx::Error> {
    let last = all_but_the_last(db, sql).await?;
    sqlx::query(AssertSqlSafe(last.to_owned())).execute(db).await.map(|r| r.rows_affected())
}

/// Runs one check in a world of its own.
pub async fn holds(check: Check) {
    let Some(world) = World::new().await else { return };
    let found = check(&world).await;
    if let Err(wrong) = found {
        panic!("{wrong}");
    }
    world.done().await;
}

/// Turns `async fn(&World) -> Found` into a [`Check`].
macro_rules! check {
    ($name:path) => {
        (|w| Box::pin($name(w))) as $crate::world::Check
    };
}
pub(crate) use check;

/// A statement that runs in a transaction beside the test, to see two of them at the same moment.
pub struct At {
    pid: i32,
    task: tokio::task::JoinHandle<Result<Vec<Option<String>>, sqlx::Error>>,
}

impl At {
    /// Starts it. It commits when it ends well.
    pub async fn once(mut tx: Transaction<'static, Postgres>, sql: String) -> Self {
        let pid = sqlx::query_scalar("select pg_backend_pid()").fetch_one(&mut *tx).await.expect("pid");
        let task = tokio::spawn(async move {
            let last = all_but_the_last(&mut tx, &sql).await?.to_owned();
            let rows = sqlx::query_scalar(AssertSqlSafe(last)).fetch_all(&mut *tx).await?;
            tx.commit().await?;
            Ok(rows)
        });
        Self { pid, task }
    }

    /// Makes sure that it really stands still behind a lock of another transaction.
    pub async fn waits(&self, w: &World) -> Found {
        for _ in 0..400 {
            if w.truth::<bool>(&format!("select cardinality(pg_blocking_pids({})) > 0", self.pid)).await {
                return Ok(());
            }
            if self.task.is_finished() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        Err("it did not wait for the other transaction".into())
    }

    /// What it gave: the first column of every row.
    pub async fn end(self) -> Result<Vec<Option<String>>, sqlx::Error> {
        self.task.await.expect("the task beside the test")
    }
}
