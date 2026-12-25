//! What the catalogue of PostgreSQL says about the walls (ADR-0009 §4.3, point 6), and the one source of permissions
//! (§4.4) in the file, in the table and in what `may` answers.

use bidcad_server_core::testing::{TestDatabase, URL};
use bidcad_server_core::values::{Action, PERMISSIONS, Permissions, Relation, Status, rights_that_differ};

use crate::world::*;

/// Runs a query that lists what is wrong.
async fn none(w: &World, what: &str, sql: &str) -> Found {
    let mut db = w.db.admin.acquire().await.map_err(say)?;
    let wrong = words(&mut db, sql).await.map_err(|e| format!("{what}: {e}"))?;
    if wrong.is_empty() { Ok(()) } else { Err(format!("{what}: {wrong:?}")) }
}

/// Tables of a workspace: those with a `tenant_id`.
const OF_WORKSPACE: &str = "(select c.oid, c.relname, c.relrowsecurity, c.relforcerowsecurity from pg_class c join pg_attribute a on a.attrelid = c.oid and a.attname = 'tenant_id' \
                            where c.relnamespace = 'bidcad'::regnamespace and c.relkind in ('r', 'p'))";
const ROLES: &str = "(values ('bidcad_app'), ('bidcad_auth')) r (role)";

pub async fn every_table_of_a_workspace_has_its_wall(w: &World) -> Found {
    same("tables of workspaces", w.truth::<i64>(&format!("select count(*) from {OF_WORKSPACE} t")).await, 16)?;
    none(
        w,
        "row security is not on and forced",
        &format!("select relname::text from {OF_WORKSPACE} t where not (relrowsecurity and relforcerowsecurity)"),
    )
    .await?;
    none(
        w,
        "a role may touch it and no policy says which rows",
        &format!(
            "select t.relname || ' ' || r.role || ' ' || p.privilege from {OF_WORKSPACE} t cross join {ROLES} cross join (values ('SELECT', 'r'), ('INSERT', 'a'), ('UPDATE', 'w'), ('DELETE', 'd')) p (privilege, cmd) \
             where case when p.privilege = 'DELETE' then has_table_privilege(r.role, t.oid, 'DELETE') else has_any_column_privilege(r.role, t.oid, p.privilege) end \
             and not exists (select 1 from pg_policy y where y.polrelid = t.oid and r.role::regrole = any (y.polroles) and y.polcmd in (p.cmd, '*'))"
        ),
    )
    .await?;
    // Every other table stands here with its reason. A new one without row security fails until somebody decides.
    let without: Vec<String> = words(
        &mut *w.db.admin.acquire().await.map_err(say)?,
        "select relname::text from pg_class where relnamespace = 'bidcad'::regnamespace and relkind in ('r', 'p') and not (relrowsecurity and relforcerowsecurity) order by relname",
    )
    .await
    .map_err(say)?;
    same(
        "tables without row security",
        without,
        [
            "_sqlx_migrations", // no role of the server touches it
            // Of a person or of nobody yet. The role for content has no right to them, and the one for accounts needs
            // them before it knows who asks.
            "accounts",
            "ai_connections",
            "ai_tokens",
            "drawing_rights", // the same for everybody, read only
            "guess_counters",
            "known_browsers",
            "login_tickets",
            "mail_outbox",
            "mail_tokens",
            "oauth_clients",
            "oauth_requests",
            "sessions",
            "storage_growth", // functions only
        ]
        .map(str::to_owned)
        .into(),
    )?;
    none(w, "the role for content touches a table without row security",
        "select relname || ' ' || p from pg_class c cross join unnest(array['SELECT', 'INSERT', 'UPDATE']) p where relnamespace = 'bidcad'::regnamespace and relkind = 'r' and not relrowsecurity \
         and has_any_column_privilege('bidcad_app', c.oid, p) and (relname, p) <> ('drawing_rights', 'SELECT')").await?;
    none(w, "the server touches a table of the migrations or of the functions",
        &format!("select t || ' ' || r.role from unnest(array['_sqlx_migrations', 'storage_growth']) t cross join {ROLES} cross join unnest(array['SELECT', 'INSERT', 'UPDATE']) p where has_any_column_privilege(r.role, 'bidcad.' || t, p)")).await?;
    // A policy for everybody, one that joins with "or" by mistake, or one that never asks for the workspace.
    none(w, "a policy that is open", &format!(
        "select t.relname || ' ' || y.polname from {OF_WORKSPACE} t join pg_policy y on y.polrelid = t.oid \
         cross join lateral (values (pg_get_expr(y.polqual, y.polrelid), y.polcmd <> 'a'), (pg_get_expr(y.polwithcheck, y.polrelid), y.polcmd in ('a', 'w', '*'))) e (says, needed) \
         where 0 = any (y.polroles) or (e.needed and (e.says is null or e.says !~ '(tenant|here|owned)\\(\\)' or e.says ~* '^\\(?true\\)?$'))")).await?;
    none(w, "a policy lets a role through twice", &format!(
        "select t.relname || ' ' || r.role from {OF_WORKSPACE} t join pg_policy y on y.polrelid = t.oid join {ROLES} on r.role::regrole = any (y.polroles) group by t.relname, r.role, y.polcmd having count(*) > 1")).await
}

/// Keys are checked without row security, so each one between tables of a workspace has to contain the workspace.
pub async fn keys_contain_the_workspace(w: &World) -> Found {
    none(w, "a key without the workspace", &format!(
        "select k.conname::text from pg_constraint k join {OF_WORKSPACE} a on a.oid = k.conrelid join {OF_WORKSPACE} b on b.oid = k.confrelid where k.contype = 'f' and not exists (\
           select 1 from unnest(k.conkey, k.confkey) as c (here, there) join pg_attribute x on x.attrelid = k.conrelid and x.attnum = c.here join pg_attribute y on y.attrelid = k.confrelid and y.attnum = c.there \
           where x.attname = 'tenant_id' and y.attname = 'tenant_id')")).await?;
    // An index for every key, or removing one row reads the whole other table.
    none(w, "a key without an index",
        "select k.conrelid::regclass || ' ' || k.conname from pg_constraint k where k.contype = 'f' and k.connamespace = 'bidcad'::regnamespace and k.confrelid <> 'bidcad.tenants'::regclass and not exists (\
           select 1 from pg_index i where i.indrelid = k.conrelid and (i.indkey::int2[])[0:cardinality(k.conkey) - 1] @> k.conkey)").await
}

pub async fn content_is_written_by_functions_only(w: &World) -> Found {
    none(w, "the role for content may write it",
        "select t || ' ' || p from unnest(array['drawing_ops', 'drawing_history', 'drawing_versions', 'version_files', 'blobs', 'uploads', 'drawing_leases']) t cross join unnest(array['INSERT', 'UPDATE']) p \
         where has_any_column_privilege('bidcad_app', 'bidcad.' || t, p) or has_table_privilege('bidcad_app', 'bidcad.' || t, 'DELETE, TRUNCATE')").await?;
    none(w, "more than the name of a drawing may be changed",
        "select attname::text from pg_attribute where attrelid = 'bidcad.drawings'::regclass and attnum > 0 and attname <> 'name' and has_column_privilege('bidcad_app', attrelid, attnum, 'UPDATE')").await?;
    none(w, "the role for accounts reaches content",
        "select t || ' ' || p from unnest(array['drawings', 'drawing_ops', 'drawing_history', 'drawing_versions', 'version_files', 'blobs', 'uploads', 'drawing_leases']) t cross join unnest(array['SELECT', 'INSERT', 'UPDATE']) p \
         where has_any_column_privilege('bidcad_auth', 'bidcad.' || t, p) or has_table_privilege('bidcad_auth', 'bidcad.' || t, 'DELETE, TRUNCATE')").await?;
    none(w, "a session can be ended by hand",
        "select p from unnest(array['ended_at', 'end_reason', 'account_id', 'cookie_hash', 'public_key']) p where has_column_privilege('bidcad_auth', 'bidcad.sessions', p, 'UPDATE') or has_table_privilege('bidcad_auth', 'bidcad.sessions', 'DELETE, TRUNCATE')").await
}

pub async fn functions_are_closed_by_default(w: &World) -> Found {
    let ours = "pg_proc f where f.pronamespace = 'bidcad'::regnamespace";
    if w.truth::<i64>(&format!("select count(*) from {ours}")).await < 11 {
        return Err("the functions of the frame are not there".into());
    }
    none(
        w,
        "no fixed search_path",
        &format!("select proname::text from {ours} and not coalesce('search_path=bidcad, pg_temp' = any (f.proconfig), false)"),
    )
    .await?;
    none(
        w,
        "everybody may call it",
        &format!("select proname::text from {ours} and (f.proacl is null or exists (select 1 from aclexplode(f.proacl) a where a.grantee = 0))"),
    )
    .await?;
    none(
        w,
        "with the rights of the wrong role",
        &format!("select proname::text from {ours} and f.prosecdef and f.proowner <> 'bidcad_rules'::regrole"),
    )
    .await?;
    none(w, "a function more than ADR-0009 names may be called by the server", &format!(
        "select r.role || ' ' || f.proname from pg_proc f cross join {ROLES} where f.pronamespace = 'bidcad'::regnamespace and f.prosecdef and has_function_privilege(r.role, f.oid, 'EXECUTE') \
         and (r.role, f.proname::text) not in (('bidcad_app', 'may'), ('bidcad_app', 'my_role'), ('bidcad_app', 'bin_drawing'), ('bidcad_auth', 'end_session'), ('bidcad_auth', 'here'), ('bidcad_auth', 'owned'), ('bidcad_auth', 'lock_people'), ('bidcad_auth', 'lock_order'), ('bidcad_auth', 'migrations_that_ran'))")).await?;
    // Also the one that somebody writes tomorrow and forgets about.
    w.admin("set role bidcad_owner; create function bidcad.tomorrow() returns int language sql as 'select 1'; reset role").await?;
    none(w, "a new function is open to everybody", "select 'tomorrow' where has_function_privilege('bidcad_app', 'bidcad.tomorrow()', 'EXECUTE')")
        .await
}

pub async fn the_roles_of_the_server_are_small(w: &World) -> Found {
    none(w, "too much power", &format!("select rolname::text from pg_roles join {ROLES} on r.role = rolname where rolsuper or rolbypassrls or rolcreaterole or rolcreatedb or rolreplication")).await?;
    none(w, "owns something", &format!("select c.relname::text from pg_class c join {ROLES} on r.role::regrole = c.relowner")).await?;
    none(w, "member of another role", &format!("select m.roleid::regrole::text from pg_auth_members m join {ROLES} on r.role::regrole = m.member"))
        .await?;
    none(w, "the functions may change who belongs and who pays",
        "select a.attrelid::regclass || ' ' || a.attname from pg_attribute a where a.attrelid in ('bidcad.memberships'::regclass, 'bidcad.subscriptions'::regclass, 'bidcad.seats'::regclass) \
         and a.attnum > 0 and a.attname <> 'created_at' and has_column_privilege('bidcad_rules', a.attrelid, a.attnum, 'UPDATE')").await?;
    // What the functions do not use, they may not read either: names, cookies, codes, secrets.
    none(w, "the functions reach more than they use",
        "select a.attrelid::regclass || ' ' || a.attname from pg_attribute a where a.attnum > 0 and not a.attisdropped and a.attrelid in ('bidcad.sessions'::regclass, 'bidcad.ai_connections'::regclass, \
           'bidcad.oauth_requests'::regclass, 'bidcad.tenants'::regclass, 'bidcad.accounts'::regclass, 'bidcad.payment_orders'::regclass) \
         and (a.attrelid::regclass::text, a.attname::text) not in (('bidcad.sessions', 'id'), ('bidcad.sessions', 'account_id'), ('bidcad.sessions', 'ended_at'), ('bidcad.sessions', 'end_reason'), \
           ('bidcad.ai_connections', 'active_session'), ('bidcad.oauth_requests', 'session_id'), ('bidcad.oauth_requests', 'used_at'), ('bidcad.oauth_requests', 'expires_at'), \
           ('bidcad.payment_orders', 'id'), ('bidcad.payment_orders', 'tenant_id'), ('bidcad.payment_orders', 'state'), ('bidcad.payment_orders', 'seats'), ('bidcad.payment_orders', 'created_at'), ('bidcad.payment_orders', 'purpose'), ('bidcad.payment_orders', 'period_start'), ('bidcad.payment_orders', 'period_end'), ('bidcad.accounts', 'created_at'), \
           ('bidcad.tenants', 'id'), ('bidcad.tenants', 'storage_used'), ('bidcad.accounts', 'id'), ('bidcad.accounts', 'mail'), ('bidcad.accounts', 'mail_confirmed_at')) \
         and (has_column_privilege('bidcad_rules', a.attrelid, a.attnum, 'SELECT') or has_column_privilege('bidcad_rules', a.attrelid, a.attnum, 'UPDATE'))").await?;
    none(w, "somebody can log in as bidcad_rules", "select rolname::text from pg_roles where rolname = 'bidcad_rules' and (rolcanlogin or rolsuper)")
        .await?;
    none(w, "may make things in the database", &format!("select r.role from {ROLES} where has_database_privilege(r.role, current_database(), 'TEMP, CREATE') or has_schema_privilege(r.role, 'bidcad', 'CREATE') or has_schema_privilege(r.role, 'public', 'USAGE')")).await?;
    none(
        w,
        "a table that everybody may read",
        "select c.relname::text from pg_class c, aclexplode(c.relacl) a where c.relnamespace = 'bidcad'::regnamespace and a.grantee = 0",
    )
    .await
}

/// Secrets have a form that a mistake would not have: a password as it was typed, a network in plain words, a mail that is
/// over and still carries its link.
pub async fn secrets_are_never_stored_plain(w: &World) -> Found {
    let account = "insert into bidcad.accounts (mail, name, country, state, vault_salt, password_hash) values ('x@example.test', 'x', 'US', 'NY', test.hash('x'), ";
    let mail = "insert into bidcad.mail_outbox (recipient, template, fields, ";
    for (sql, wrong) in [
        (format!("{account}'typed by somebody')"), true),
        (format!("{account}'$argon2i$v=19')"), true),
        (format!("{account}'$argon2id$v=19')"), false),
        (format!("{mail}given_up_at) values ('x@example.test', 'confirm', '{{\"link\": 1}}', now())"), true),
        (format!("{mail}sent_at) values ('x@example.test', 'confirm', '{{\"link\": 1}}', now())"), true),
        (format!("{mail}given_up_at) values ('x@example.test', 'confirm', '{{}}', now())"), false),
        ("insert into bidcad.guess_counters (subject, window_start) values ('192.0.2.1', now())".into(), true),
        ("insert into bidcad.guess_counters (subject, window_start) values (test.hash('192.0.2.1'), now())".into(), false),
    ] {
        same(&sql, refused(touch(&mut *w.auth(asks("", "")).await, &sql).await), wrong.then(|| NEVER.to_owned()))?;
    }
    Ok(())
}

/// Tests give roles new passwords and drop databases, so they refuse an instance that does not call itself throwaway.
#[tokio::test]
async fn tests_refuse_an_instance_with_real_data() {
    let Ok(url) = std::env::var(URL) else { return };
    let real = url.parse::<sqlx::postgres::PgConnectOptions>().expect("url").options([("bidcad.throwaway", "off")]);
    let refused = TestDatabase::create_in(real).await.err().expect("refused").to_string();
    assert!(refused.contains("no throwaway instance"), "{refused}");
}

/// The five lines of §4.4, read from the file and compared with the table, and `may` asked for every combination.
pub async fn the_five_lines_are_equal_in_file_and_database(w: &World) -> Found {
    let file = Permissions::parse(PERMISSIONS).map_err(say)?;
    let mut db = w.db.app.acquire().await.map_err(say)?;
    let differ = rights_that_differ(&mut db, &file).await.map_err(say)?;
    if !differ.is_empty() {
        return Err(format!("{differ:?}"));
    }
    drop(db);
    for status in [Status::Pending, Status::Active, Status::PaymentFailed, Status::ReadOnly, Status::Disputed, Status::Blocked] {
        for seat in [false, true] {
            w.admin(&format!(
                "update bidcad.subscriptions set status = '{}' where tenant_id = test.id('studio'); delete from bidcad.seats where account_id in (test.id('olga'), test.id('mia'));
                 insert into bidcad.seats (tenant_id, account_id) select test.id('studio'), test.id(x) from unnest(array['olga', 'mia']) x where {seat}", status.word())).await?;
            for (who, owner) in [("olga", true), ("mia", false)] {
                for relation in [Relation::Holder, Relation::Owner] {
                    for action in [Action::Look, Action::Download, Action::Edit, Action::Use] {
                        let want = (relation == Relation::Holder || owner)
                            && file.drawings.iter().any(|r| (r.status, r.relation, r.seat, r.action) == (status, relation, seat, action));
                        let mut db = w.app(asks(who, "studio")).await;
                        let got =
                            words(&mut db, &format!("select bidcad.may('{}', '{}')::text", action.word(), relation.word())).await.map_err(say)?;
                        same(format!("{who}, {status:?}, seat {seat}, as {relation:?}: {action:?}"), got, vec![want.to_string()])?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// The tables an operation names in the file are there.
pub async fn the_file_names_real_tables(w: &World) -> Found {
    let file = Permissions::parse(PERMISSIONS).map_err(say)?;
    let mut db = w.db.admin.acquire().await.map_err(say)?;
    let there =
        words(&mut db, "select relname::text from pg_class where relnamespace = 'bidcad'::regnamespace and relkind = 'r'").await.map_err(say)?;
    let missing: Vec<_> = file.operations.values().flat_map(|op| &op.tables).filter(|t| !there.contains(t)).collect();
    if missing.is_empty() { Ok(()) } else { Err(format!("{missing:?}")) }
}

/// Functions that run with other rights stand in the files the outside review reads first, and nowhere else (§4.1).
#[test]
fn special_functions_stand_in_the_rules_files_only() {
    let mut found = 0;
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/migrations")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".sql") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
        let code: String = text.lines().map(|l| l.split("--").next().unwrap_or_default()).collect::<Vec<_>>().join("\n");
        if name.ends_with("_rules.sql") {
            found += code.matches("security definer").count();
            assert!(code.contains("revoke all on function"), "{name}");
        } else {
            assert!(!code.contains("security definer") && !code.contains("create function"), "{name}: functions belong in a *_rules.sql");
        }
    }
    assert!(found >= 8);
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! {
    every_table_of_a_workspace_has_its_wall keys_contain_the_workspace content_is_written_by_functions_only
    functions_are_closed_by_default the_roles_of_the_server_are_small the_five_lines_are_equal_in_file_and_database
    the_file_names_real_tables secrets_are_never_stored_plain
}
