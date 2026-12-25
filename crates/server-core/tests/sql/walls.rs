//! Nobody reaches what belongs to another, in SQL alone and without the server.

use crate::world::*;

/// Who sees which drawings where. Written by hand from R-76, R-77, R-80 and R-81, never made from the file.
const SEEN: &[(&str, &str, &[&str])] = &[
    // The owner of a company sees everything in it, also what waits, and nothing outside.
    ("olga", "studio", &["plan adam", "plan carl", "plan mia", "plan passed", "plan waiting"]),
    ("olga", "rival", &[]),
    ("olga", "paul home", &[]),
    // An administrator never reads the drawing of a colleague.
    ("adam", "studio", &["plan adam"]),
    ("mia", "studio", &["plan mia", "plan passed"]),
    ("carl", "studio", &["plan carl"]),
    ("carl", "rival", &[]),
    // One account in two workspaces: each shows its own.
    ("mia", "mia home", &["plan home"]),
    ("mia", "rival", &[]),
    // Whoever has no seat reads nothing, the owner excepted. Whoever left reads nothing.
    ("nina", "studio", &[]),
    ("fred", "studio", &[]),
    ("rita", "rival", &["plan rita", "plan ron"]),
    ("ron", "rival", &["plan ron"]),
    ("ron", "studio", &[]),
    ("paul", "paul home", &["plan paul"]),
    ("paul", "studio", &[]),
    // Whoever stopped paying still opens what is theirs.
    ("lena", "lapsed", &["plan luis"]),
    ("luis", "lapsed", &["plan luis"]),
    ("gina", "gina home", &["plan gina"]),
    // Never paid.
    ("pia", "pia home", &[]),
];

/// The tables of content, and the column that names the drawing.
const CONTENT: &[(&str, &str)] = &[
    ("drawings", "id"),
    ("drawing_ops", "drawing_id"),
    ("drawing_versions", "drawing_id"),
    ("version_files", "drawing_id"),
    ("blobs", "drawing_id"),
];

/// Every person in every workspace, against every table of content.
pub async fn wall_inside_company(w: &World) -> Found {
    for &(who, tenant, seen) in SEEN {
        let mut db = w.app(asks(who, tenant)).await;
        for (table, column) in CONTENT {
            let sql = format!("select distinct a.word from bidcad.{table} t join test.names a on a.id = t.{column} order by 1");
            same(format!("{who} in {tenant}, {table}"), words(&mut db, &sql).await.map_err(say)?, seen.iter().map(|s| s.to_string()).collect())?;
        }
        // Pens are seen with the drawing; blocks of older records too, unless they lie before the beginning of the holder.
        for table in ["drawing_leases", "drawing_history"] {
            let sql = format!("select distinct a.word from bidcad.{table} t join test.names a on a.id = t.drawing_id order by 1");
            for word in words(&mut db, &sql).await.map_err(say)? {
                if !seen.contains(&word.as_str()) {
                    return Err(format!("{who} in {tenant} sees {word} in {table}"));
                }
            }
        }
    }
    Ok(())
}

/// The other end of the same: naming the thing itself gives nothing either, and nothing can be changed or put in.
pub async fn an_id_of_somebody_else_does_nothing(w: &World) -> Found {
    for &(who, tenant, seen) in SEEN {
        for other in
            ["plan adam", "plan mia", "plan carl", "plan waiting", "plan passed", "plan rita", "plan ron", "plan paul", "plan home", "plan luis"]
        {
            if seen.contains(&other) {
                continue;
            }
            let mut db = w.app(asks(who, tenant)).await;
            let id = format!("test.id('{other}')");
            for sql in [
                format!("select name from bidcad.drawings where id = {id}"),
                format!("select command from bidcad.drawing_ops where drawing_id = {id}"),
                format!("select key from bidcad.blobs where drawing_id = {id}"),
            ] {
                same(format!("{who} in {tenant}: {sql}"), words(&mut db, &sql).await.map_err(say)?.len(), 0)?;
            }
            let sql = format!("update bidcad.drawings set name = 'mine' where id = {id}");
            same(format!("{who} in {tenant}: {sql}"), touch(&mut db, &sql).await.map_err(say)?, 0)?;
            let sql = format!("select bidcad.bin_drawing({id}, true)::text");
            same(format!("{who} in {tenant}: {sql}"), words(&mut db, &sql).await.map_err(say)?, vec!["false".into()])?;
        }
    }
    Ok(())
}

/// What each kind of person may do with a drawing they see: change its name, make one.
pub async fn only_who_may_edit_changes_a_drawing(w: &World) -> Found {
    for (who, tenant, drawing, may) in [
        ("olga", "studio", "plan mia", false), // an owner without a seat only looks
        ("rita", "rival", "plan ron", true),   // with a seat they edit too
        ("mia", "studio", "plan mia", true),
        ("adam", "studio", "plan adam", true),
        ("paul", "paul home", "plan paul", true),
        ("gina", "gina home", "plan gina", true), // the 7 days after a failed payment
        ("lena", "lapsed", "plan luis", false),
        ("luis", "lapsed", "plan luis", false),
    ] {
        let mut db = w.app(asks(who, tenant)).await;
        let sql = format!("update bidcad.drawings set name = 'new' where id = test.id('{drawing}')");
        same(format!("{who} renames {drawing}"), touch(&mut db, &sql).await.map_err(say)?, u64::from(may))?;
    }
    // Without a condition no column is read, so the policy for reading is not asked: only the one for changes is left.
    for (who, tenant, own) in [("mia", "studio", 2), ("adam", "studio", 1), ("olga", "studio", 0), ("rita", "rival", 2), ("nina", "studio", 0)] {
        let mut db = w.app(asks(who, tenant)).await;
        same(format!("{who} renames everything"), touch(&mut db, "update bidcad.drawings set name = 'new'").await.map_err(say)?, own)?;
    }
    for (who, tenant, may) in [
        ("mia", "studio", true),
        ("paul", "paul home", true),
        ("olga", "studio", false),
        ("nina", "studio", false),
        ("fred", "studio", false),
        ("luis", "lapsed", false),
        ("pia", "pia home", false),
        ("mia", "rival", false),
    ] {
        let mut db = w.app(asks(who, tenant)).await;
        let sql = format!(
            "insert into bidcad.drawings (tenant_id, name, holder_id, created_by) values (test.id('{tenant}'), 'new', test.id('{who}'), test.id('{who}'))"
        );
        let got = refused(touch(&mut db, &sql).await);
        same(format!("{who} makes a drawing in {tenant}"), got, (!may).then(|| NO_RIGHT.to_owned()))?;
    }
    // Not for a colleague, not in the name of one, and not in another workspace of one's own.
    for (tenant, holder, maker) in [("studio", "carl", "mia"), ("studio", "mia", "carl"), ("mia home", "mia", "mia")] {
        let mut db = w.app(asks("mia", "studio")).await;
        let sql = format!(
            "insert into bidcad.drawings (tenant_id, name, holder_id, created_by) values (test.id('{tenant}'), 'new', test.id('{holder}'), test.id('{maker}'))"
        );
        same(format!("a drawing in {tenant} for {holder} by {maker}"), refused(touch(&mut db, &sql).await), Some(NO_RIGHT.to_owned()))?;
    }
    Ok(())
}

/// Whoever left reads nothing, even if seat and drawings were left behind, and a seat somewhere else does not count here.
pub async fn who_left_reads_nothing(w: &World) -> Found {
    let read = "select name from bidcad.drawings";
    w.admin("delete from bidcad.seats where id = test.id('seat studio mia')").await?;
    same("a seat at home only, in the company", words(&mut *w.app(asks("mia", "studio")).await, read).await.map_err(say)?.len(), 0)?;
    same("a seat at home only, at home", words(&mut *w.app(asks("mia", "mia home")).await, read).await.map_err(say)?.len(), 1)?;
    w.admin("update bidcad.memberships set ended_at = now() where account_id in (test.id('adam'), test.id('rita'))").await?;
    for (who, tenant) in [("adam", "studio"), ("rita", "rival")] {
        same(format!("{who}, drawings"), words(&mut *w.app(asks(who, tenant)).await, read).await.map_err(say)?.len(), 0)?;
        let log = "select action from bidcad.audit_log";
        same(format!("{who}, log"), words(&mut *w.app(asks(who, tenant)).await, log).await.map_err(say)?.len(), 0)?;
    }
    Ok(())
}

/// The wall between workspaces alone: Mia belongs to two, so the wall inside the company would let both through.
pub async fn the_wall_between_workspaces_holds_alone(w: &World) -> Found {
    let all = "select a.word from bidcad.drawings d join test.names a on a.id = d.id order by 1";
    for (tenant, want) in [("studio", vec!["plan mia", "plan passed"]), ("mia home", vec!["plan home"])] {
        let mut db = w.app(asks("mia", tenant)).await;
        same(format!("mia in {tenant}"), words(&mut db, all).await.map_err(say)?, want.into_iter().map(str::to_owned).collect())?;
    }
    Ok(())
}

/// Nothing set, or only a part of it: no rows, in every table, for both roles, and no error that somebody could swallow.
pub async fn a_missing_setting_shows_nothing(w: &World) -> Found {
    let tables: Vec<String> = {
        let mut db = w.db.admin.acquire().await.map_err(say)?;
        words(
            &mut db,
            "select c.table_name::text from information_schema.columns c join pg_class k on k.oid = ('bidcad.' || c.table_name)::regclass \
                        where c.table_schema = 'bidcad' and c.column_name = 'tenant_id' and k.relkind = 'r' order by 1",
        )
        .await
        .map_err(say)?
    };
    if tables.len() < 14 {
        return Err(format!("only {tables:?}"));
    }
    for who in [
        Asks { tenant: "", account: "", session: "" },
        Asks { tenant: "", account: "olga", session: "olga" },
        Asks { tenant: "studio", account: "", session: "" },
        Asks { tenant: "studio", account: "olga", session: "" },
        Asks { tenant: "studio", account: "", session: "olga" },
        // Set, but it does not fit: the session of somebody else, a workspace that does not exist.
        Asks { tenant: "studio", account: "olga", session: "mia" },
        Asks { tenant: "nowhere", account: "olga", session: "olga" },
    ] {
        let mut read = 0;
        for table in &tables {
            let mut db = w.app(who).await;
            match words(&mut db, &format!("select tenant_id::text from bidcad.{table}")).await {
                Ok(rows) => {
                    read += 1;
                    same(format!("{who:?} in {table}"), rows.len(), 0)?;
                }
                // Tables of companies and payments are no business of this role at all.
                Err(e) => same(table, refused::<()>(Err(e)), Some(NO_RIGHT.to_owned()))?,
            }
        }
        same("tables the role for content reads", read, 9)?;
    }
    // The role for accounts reads by workspace or by account. Without both there is nothing.
    for table in ["memberships", "seats", "invites", "subscriptions", "payment_orders", "accepted_texts", "payment_reminders"] {
        let mut db = w.auth(Asks { tenant: "", account: "", session: "" }).await;
        same(
            format!("accounts, nothing set, {table}"),
            words(&mut db, &format!("select tenant_id::text from bidcad.{table}")).await.map_err(say)?.len(),
            0,
        )?;
    }
    same(
        "accounts, nothing set, tenants",
        words(&mut *w.auth(Asks { tenant: "", account: "", session: "" }).await, "select name from bidcad.tenants").await.map_err(say)?.len(),
        0,
    )?;
    // A connection that goes back to the pool takes nothing along.
    let mut db = w.db.app.acquire().await.map_err(say)?;
    for _ in 0..2 {
        touch(&mut db, "begin").await.map_err(say)?;
        touch(&mut db, "select set_config('bidcad.tenant', test.id('studio')::text, true), set_config('bidcad.account', test.id('olga')::text, true), set_config('bidcad.session', test.id('session olga')::text, true)").await.map_err(say)?;
        same("inside", words(&mut db, "select name from bidcad.drawings").await.map_err(say)?.len(), 5)?;
        touch(&mut db, "commit").await.map_err(say)?;
        same("after it", words(&mut db, "select name from bidcad.drawings").await.map_err(say)?.len(), 0)?;
    }
    Ok(())
}

/// A request in which the server forgot who asks: the workspace alone opens nothing and changes nothing. Only a job says
/// that nobody asks, and a person is never nobody.
pub async fn a_forgotten_person_opens_nothing(w: &World) -> Found {
    w.admin(
        "insert into bidcad.action_keys (actor, key, operation, fingerprint) values ('provider', 'k', 'payments.event', test.hash('x'));
         insert into bidcad.action_keys (actor, key, operation, fingerprint, expires_at) values ('provider', 'old', 'x', test.hash('x'), now() - interval '1 day');
         insert into bidcad.payment_reminders (tenant_id, period_end, kind, days_before, account_id) values (test.id('studio'), now(), 'renewal', 10, test.id('olga'))",
    )
    .await?;
    let changes = [
        ("tenants", "name = 'mine'"),
        ("memberships", "role = 'member'"),
        ("seats", "ends_at = now()"),
        ("invites", "void_at = now()"),
        ("subscriptions", "seats = 99"),
        ("payment_orders", "bill_name = null"),
        ("payment_reminders", "sent_at = now()"),
        ("action_keys", "answer = '{}'"),
    ];
    for (table, change) in changes {
        let (look, change) = (format!("select 'row' from bidcad.{table}"), format!("update bidcad.{table} set {change}"));
        same(&look, words(&mut *w.forgot("studio").await, &look).await.map_err(say)?.len(), 0)?;
        same(&change, touch(&mut *w.forgot("studio").await, &change).await.map_err(say)?, 0)?;
        // The rows are there: a job reaches them.
        if words(&mut *w.auth(asks("", "studio")).await, &look).await.map_err(say)?.is_empty() {
            return Err(format!("a job: {look}: nothing"));
        }
    }
    for table in ["seats", "action_keys"] {
        let sql = format!("delete from bidcad.{table}");
        same(&sql, touch(&mut *w.forgot("studio").await, &sql).await.map_err(say)?, 0)?;
    }
    for sql in ["select account_id::text from bidcad.accepted_texts", "select mail from bidcad.invites where tenant_id = test.id('studio')"] {
        same(sql, words(&mut *w.forgot("studio").await, sql).await.map_err(say)?.len(), 0)?;
    }
    for sql in [
        "insert into bidcad.memberships (tenant_id, account_id, role) values (test.id('studio'), test.id('ron'), 'member')",
        "insert into bidcad.seats (tenant_id) values (test.id('studio'))",
        "insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at) values (test.hash('n'), test.id('studio'), 'x@example.test', 'member', test.id('olga'), now())",
        "insert into bidcad.subscriptions (tenant_id) values (test.id('studio'))",
        "insert into bidcad.payment_orders (tenant_id, purpose, price_id, seats, net_cents, currency, period_start, period_end, payable_until) values (test.id('studio'), 'seats', 'x', 1, 1, 'USD', now(), now() + interval '1 day', now())",
        "insert into bidcad.payment_reminders (tenant_id, period_end, kind, days_before, account_id) values (test.id('studio'), now(), 'renewal', 3, test.id('olga'))",
        "insert into bidcad.audit_log (tenant_id, kind, action, outcome) values (test.id('studio'), 'people', 'x', 'done')",
        "insert into bidcad.action_keys (actor, key, operation, fingerprint) values ('visitor', 'k', 'x', test.hash('x'))",
        "select bidcad.lock_people(array[test.id('mia')])",
    ] {
        same(sql, refused(touch(&mut *w.forgot("studio").await, sql).await), Some(NO_RIGHT.to_owned()))?;
    }
    let founds = "insert into bidcad.tenants (id, kind, name) values (test.id('new firm'), 'company', 'x')";
    same(founds, refused(touch(&mut *w.forgot("new firm").await, founds).await), Some(NO_RIGHT.to_owned()))?;
    // A person stays that person, whatever else was set.
    for sql in
        ["update bidcad.tenants set name = 'mine'", "update bidcad.subscriptions set seats = 99", "update bidcad.action_keys set answer = '{}'"]
    {
        let sql = format!("select set_config('bidcad.nobody', 'on', true); {sql}");
        same(format!("mia: {sql}"), touch(&mut *w.auth(asks("mia", "studio")).await, &sql).await.map_err(say)?, 0)?;
    }
    Ok(())
}

/// Whoever gets a drawing sees it as it is now and everything from then on, also in the files underneath (finding 6).
pub async fn receiver_sees_no_past(w: &World) -> Found {
    let seen = |name: &str| {
        [
            ("records", format!("select seq::text from bidcad.drawing_ops where drawing_id = test.id('{name}') order by seq")),
            ("blocks", format!("select from_seq::text from bidcad.drawing_history where drawing_id = test.id('{name}')")),
            ("versions", format!("select at_seq || ' ' || kind from bidcad.drawing_versions where drawing_id = test.id('{name}') order by 1")),
            (
                "files",
                format!("select a.word from bidcad.blobs b join test.names a on a.id = b.id where b.drawing_id = test.id('{name}') order by 1"),
            ),
            ("pictures", format!("select version_id::text from bidcad.version_files where drawing_id = test.id('{name}')")),
        ]
    };
    let count = |rows: &[(&str, Vec<String>)]| rows.iter().map(|(_, r)| r.len()).collect::<Vec<_>>();
    let look = async |who: &str, name: &str| -> Result<Vec<(&str, Vec<String>)>, String> {
        let mut db = w.app(asks(who, "studio")).await;
        let mut all = Vec::new();
        for (what, sql) in seen(name) {
            all.push((what, words(&mut db, &sql).await.map_err(say)?));
        }
        Ok(all)
    };
    let mia = look("mia", "plan passed").await?;
    same("records of the receiver", mia[0].1.clone(), vec!["4".into(), "5".into()])?;
    same("versions of the receiver", mia[2].1.clone(), vec!["3 hand_over".into(), "5 between".into()])?;
    same("files of the receiver", mia[3].1.clone(), vec!["plan passed five".into(), "plan passed picture".into(), "plan passed three".into()])?;
    same("everything of the receiver", count(&mia), vec![2, 0, 2, 3, 1])?;
    same("everything of the owner", count(&look("olga", "plan passed").await?), vec![5, 1, 4, 7, 2])?;
    same("everything of a drawing of one's own", count(&look("mia", "plan mia").await?), vec![5, 1, 4, 7, 2])
}

/// The place was closed: from that moment on the database shows nothing, whatever the server believes.
pub async fn a_closed_place_reads_nothing(w: &World) -> Found {
    let read = "select name from bidcad.drawings";
    let mut open = w.app(asks("mia", "studio")).await;
    same("before", words(&mut open, read).await.map_err(say)?.len(), 2)?;
    let mut auth = w.auth(asks("", "")).await;
    touch(&mut auth, "select bidcad.end_session(test.id('session mia'), 'logged_out')").await.map_err(say)?;
    auth.commit().await.map_err(say)?;
    // The same transaction, which began before the end.
    same("after", words(&mut open, read).await.map_err(say)?.len(), 0)?;
    same("the owner still reads", words(&mut *w.app(asks("olga", "studio")).await, read).await.map_err(say)?.len(), 5)
}

/// The role for content writes no records, versions, files or pens, and the one for accounts reads no content.
pub async fn the_roles_have_no_other_way(w: &World) -> Found {
    for table in ["drawing_ops", "drawing_history", "drawing_versions", "version_files", "blobs", "uploads", "drawing_leases"] {
        for sql in [
            format!("insert into bidcad.{table} default values"),
            format!("update bidcad.{table} set tenant_id = null"),
            format!("delete from bidcad.{table}"),
        ] {
            let mut db = w.app(asks("rita", "rival")).await;
            same(&sql, refused(touch(&mut db, &sql).await), Some(NO_RIGHT.to_owned()))?;
        }
    }
    for sql in [
        "delete from bidcad.drawings",
        "update bidcad.drawings set holder_id = test.id('rita')",
        "update bidcad.drawings set holder_from_seq = 0",
        "update bidcad.drawings set head_seq = 0",
        "update bidcad.drawings set tenant_id = test.id('studio')",
        "update bidcad.drawings set deleted_at = now()",
        "insert into bidcad.drawings (id, tenant_id, name, holder_id, created_by) values (test.id('mine'), test.id('rival'), 'x', test.id('rita'), test.id('rita'))",
        // The number of a session is nobody else's business.
        "select session_id from bidcad.drawing_leases",
        "select session_id from bidcad.drawing_ops",
        "select session_id from bidcad.drawing_versions",
        "select pen_hash from bidcad.drawing_leases",
        "select ticket_hash from bidcad.uploads",
        "select mail from bidcad.accounts",
        "select cookie_hash from bidcad.sessions",
        "select hash from bidcad.ai_tokens",
        "select name from bidcad.tenants",
        "select role from bidcad.memberships",
        "update bidcad.drawing_rights set seat = false",
        "select bidcad.end_session(test.id('session ron'), 'by_us')",
        "select bidcad.close_pens(test.id('rival'), null, null, interval '0')",
        "set role bidcad_rules",
        "set role bidcad_owner",
        "create table bidcad.mine (a int)",
        "create temporary table mine (a int)",
        "create function bidcad.mine() returns int language sql as 'select 1'",
    ] {
        let mut db = w.app(asks("rita", "rival")).await;
        same(sql, refused(touch(&mut db, sql).await), Some(NO_RIGHT.to_owned()))?;
    }
    for sql in [
        "select name from bidcad.drawings",
        "select seq from bidcad.drawing_ops",
        "select id from bidcad.drawing_versions",
        "select path from bidcad.version_files",
        "select key from bidcad.blobs",
        "select state from bidcad.drawing_leases",
        "select state from bidcad.uploads",
        "select from_seq from bidcad.drawing_history",
        "select action from bidcad.audit_log",
        "update bidcad.sessions set ended_at = now(), end_reason = 'by_us'",
        "update bidcad.sessions set ended_at = null, end_reason = null",
        "delete from bidcad.sessions",
        "select bidcad.may('look', 'owner')",
        "select bidcad.close_pens(test.id('rival'), null, null, interval '0')",
        "set role bidcad_rules",
        "set role bidcad_owner",
        "create temporary table mine (a int)",
    ] {
        let mut db = w.auth(asks("rita", "rival")).await;
        same(sql, refused(touch(&mut db, sql).await), Some(NO_RIGHT.to_owned()))?;
    }
    Ok(())
}

/// The role for accounts reads by workspace or account, and changes by workspace alone.
pub async fn companies_are_apart_too(w: &World) -> Found {
    let people = "select a.word from bidcad.memberships m join test.names a on a.id = m.account_id where m.tenant_id = test.id('studio') order by 1";
    let read = async |who: Asks<'_>, sql: &str| words(&mut *w.auth(who).await, sql).await.map_err(say);
    same("inside", read(asks("olga", "studio"), people).await?.len(), 6)?;
    same("from another company", read(asks("rita", "rival"), people).await?.len(), 0)?;
    same("oneself, before a workspace is chosen", read(asks("mia", ""), people).await?, vec!["mia".into()])?;
    for (table, who, want) in [("payment_orders", "rita", 1), ("payment_orders", "mia", 0), ("subscriptions", "mia", 2), ("subscriptions", "fred", 0)]
    {
        let tenant = if who == "rita" { "rival" } else { "" };
        same(format!("{who}, {table}"), read(asks(who, tenant), &format!("select tenant_id::text from bidcad.{table}")).await?.len(), want)?;
    }
    // An invitation is seen by its company and by the one address it was written to, however that is spelled.
    let invites = "select role from bidcad.invites";
    same("the invited", read(asks("paul", ""), invites).await?.len(), 1)?;
    same("somebody else", read(asks("ron", "rival"), invites).await?.len(), 0)?;
    // The name of a company: its people, and nobody by naming its number.
    let names = "select name from bidcad.tenants order by name";
    same("one's own workspaces", read(asks("mia", ""), names).await?, vec!["mia home".into(), "studio".into()])?;
    same("where one belongs", read(asks("mia", "studio"), names).await?, vec!["mia home".into(), "studio".into()])?;
    same("who left", read(asks("fred", "studio"), names).await?.len(), 0)?;
    // A workspace that somebody only names shows nothing and takes nothing, in every table.
    for table in ["memberships", "seats", "invites", "subscriptions", "payment_orders", "payment_reminders", "accepted_texts"] {
        for who in ["ron", "fred"] {
            let sql = format!(
                "select tenant_id::text from bidcad.{table} where tenant_id = test.id('studio') and {}",
                if table == "memberships" { "account_id <> test.id('fred')" } else { "true" }
            );
            same(format!("{who} names studio, {table}"), read(asks(who, "studio"), &sql).await?.len(), 0)?;
        }
    }
    // Nobody asks and it is said: a message of the payment provider.
    same(
        "the payment",
        read(Asks { tenant: "studio", account: "", session: "" }, "select status from bidcad.subscriptions").await?,
        vec!["active".into()],
    )?;
    for sql in [
        "update bidcad.tenants set name = 'mine'",
        "update bidcad.subscriptions set status = 'read_only'",
        "update bidcad.subscriptions set seats = 99",
        "update bidcad.payment_orders set net_cents = 1",
        "update bidcad.payment_reminders set sent_at = now()",
    ] {
        // Somebody of another company, somebody who left, and people of the company who are not its owner.
        for who in ["ron", "fred", "mia", "adam"] {
            same(format!("{who}: {sql}"), touch(&mut *w.auth(asks(who, "studio")).await, sql).await.map_err(say)?, 0)?;
        }
    }
    same("the owner renames", touch(&mut *w.auth(asks("olga", "studio")).await, "update bidcad.tenants set name = 'new'").await.map_err(say)?, 1)?;
    let sql = "insert into bidcad.tenants (id, kind, name) values (test.id('other'), 'company', 'x')";
    same("a workspace of another number", refused(touch(&mut *w.auth(asks("ron", "rival")).await, sql).await), Some(NO_RIGHT.to_owned()))?;
    // Being named in a row of another workspace gives no right to change it.
    for sql in [
        "update bidcad.memberships set role = 'administrator'",
        "update bidcad.seats set account_id = null",
        "delete from bidcad.seats",
        "update bidcad.subscriptions set seats = 99",
        "update bidcad.invites set accepted_at = now()",
    ] {
        let mut db = w.auth(asks("mia", "paul home")).await;
        touch(&mut db, sql).await.map_err(say)?;
        db.commit().await.map_err(say)?;
    }
    same("changed elsewhere", w.truth::<i64>("select (select count(*) from bidcad.memberships where role = 'administrator' and tenant_id <> test.id('paul home')) \
        + (select count(*) from bidcad.seats where account_id = test.id('mia')) + (select count(*) from bidcad.subscriptions where seats = 99 and tenant_id <> test.id('paul home')) \
        + (select count(*) from bidcad.invites where accepted_at is not null)").await, 3)?;
    let sql = "insert into bidcad.memberships (tenant_id, account_id, role) values (test.id('studio'), test.id('ron'), 'administrator')";
    same("joining by oneself", refused(touch(&mut *w.auth(asks("ron", "rival")).await, sql).await), Some(NO_RIGHT.to_owned()))
}

/// The owner reads the whole log, an administrator the lines about people, nobody else anything (§6).
pub async fn the_log_tells_each_what_is_theirs(w: &World) -> Found {
    let read = "select kind from bidcad.audit_log order by kind";
    for (who, tenant, want) in [
        ("olga", "studio", 7), // and the line that one of us opened a drawing
        ("adam", "studio", 1),
        ("mia", "studio", 0),
        ("nina", "studio", 0),
        ("fred", "studio", 0),
        ("rita", "studio", 0),
        ("rita", "rival", 2),
    ] {
        let rows = words(&mut *w.app(asks(who, tenant)).await, read).await.map_err(say)?;
        same(format!("{who} in {tenant}"), rows.len(), want)?;
        if who == "adam" {
            same("administrator", rows, vec!["people".into()])?;
        }
    }
    let line = |actor: &str, kind: &str, drawing: &str| {
        format!(
            "insert into bidcad.audit_log (tenant_id, kind, actor, drawing_id, action, outcome) values (test.id('studio'), '{kind}', test.id('{actor}'), {drawing}, 'x', 'done')"
        )
    };
    for (sql, may) in [
        (line("mia", "drawings", "test.id('plan mia')"), true),
        (line("carl", "drawings", "test.id('plan mia')"), false),
        (line("mia", "drawings", "test.id('plan carl')"), false),
        (line("mia", "people", "null"), false),
    ] {
        same(&sql, refused(touch(&mut *w.app(asks("mia", "studio")).await, &sql).await), (!may).then(|| NO_RIGHT.to_owned()))?;
    }
    // The server writes in the name of the person who asks, never of another, and without a person of nobody.
    for (who, tenant, actor, may) in [
        ("olga", "studio", "test.id('olga')", true),
        ("olga", "studio", "test.id('mia')", false),
        ("olga", "studio", "null", false),
        ("", "studio", "null", true),
        ("", "studio", "test.id('olga')", false),
        ("ron", "studio", "test.id('ron')", false),
    ] {
        let sql = format!(
            "insert into bidcad.audit_log (tenant_id, kind, actor, action, outcome) values (test.id('studio'), 'people', {actor}, 'x', 'done')"
        );
        same(format!("{who} as {actor}"), refused(touch(&mut *w.auth(asks(who, tenant)).await, &sql).await), (!may).then(|| NO_RIGHT.to_owned()))?;
    }
    // A line of kind `support` is written by the command of ours alone, never by the server, and always says why.
    let support = |reason: &str| {
        format!(
            "insert into bidcad.audit_log (tenant_id, kind, actor, drawing_id, action, outcome, reason) values (test.id('studio'), 'support', test.id('olga'), test.id('plan mia'), 'x', 'done', {reason})"
        )
    };
    let ours = "insert into bidcad.audit_log (tenant_id, kind, actor, drawing_id, action, outcome) values (test.id('studio'), 'support', test.id('olga'), test.id('plan mia'), 'x', 'done')";
    same("the server writes support", refused(touch(&mut *w.auth(asks("olga", "studio")).await, ours).await), Some(NO_RIGHT.to_owned()))?;
    let mut db = w.db.admin.acquire().await.map_err(say)?;
    same("support without a reason", refused(touch(&mut db, &support("null")).await), Some(NEVER.to_owned()))?;
    // A line about people that names a drawing is refused by the table itself.
    same(
        "a drawing in a line about people",
        refused(touch(&mut *w.auth(asks("olga", "studio")).await, &line("olga", "people", "test.id('plan mia')")).await),
        Some(NEVER.to_owned()),
    )
}

/// What somebody agreed to, and that a reminder went out: written once, seen by whom it concerns, never changed or removed.
pub async fn proofs_stay(w: &World) -> Found {
    let texts = "select text from bidcad.accepted_texts order by text";
    for (who, tenant, want) in [("mia", "", 1), ("mia", "studio", 1), ("rita", "rival", 2), ("ron", "", 1), ("paul", "paul home", 1)] {
        same(format!("{who} in {tenant}"), words(&mut *w.auth(asks(who, tenant)).await, texts).await.map_err(say)?.len(), want)?;
    }
    for sql in [
        "update bidcad.accepted_texts set version = 'x'",
        "delete from bidcad.accepted_texts",
        "update bidcad.payment_reminders set period_end = now()",
        "delete from bidcad.payment_reminders",
        // The time is ours, not the one of a mistaken program.
        "insert into bidcad.accepted_texts (account_id, text, version, locale, accepted_at) values (test.id('rita'), 'terms', '2', 'en', now() - interval '1 year')",
        "insert into bidcad.payment_reminders (tenant_id, period_end, kind, days_before, account_id, sent_at) values (test.id('rival'), now(), 'renewal', 10, test.id('rita'), now())",
    ] {
        same(sql, refused(touch(&mut *w.auth(asks("rita", "rival")).await, sql).await), Some(NO_RIGHT.to_owned()))?;
    }
    // Somebody with nothing but a consent: that line alone keeps the account.
    w.admin(
        "insert into bidcad.accounts (id, mail, password_hash, name, country, state, vault_salt) values (test.id('sam'), 'sam@example.test', '$argon2id$none', 'sam', 'US', 'CA', test.hash('sam'));
         insert into bidcad.accepted_texts (account_id, text, version, locale) values (test.id('sam'), 'terms', '2026-12', 'en')",
    )
    .await?;
    let gone = touch(&mut *w.auth(asks("sam", "")).await, "delete from bidcad.accounts where id = test.id('sam')").await;
    let by = gone.err().and_then(|e| e.as_database_error().and_then(|d| d.constraint().map(str::to_owned)));
    same("deleting an account that agreed to something", by, Some("accepted_texts_account_id_fkey".to_owned()))?;
    // A reminder that waits is marked as sent once. After that nobody touches it.
    w.admin("insert into bidcad.payment_reminders (tenant_id, period_end, kind, days_before, account_id) values (test.id('rival'), now(), 'renewal', 10, test.id('rita'))").await?;
    let sent = "update bidcad.payment_reminders set sent_at = now()";
    let mut db = w.auth(asks("rita", "rival")).await;
    same("sent", touch(&mut db, sent).await.map_err(say)?, 1)?;
    same("sent again", touch(&mut db, sent).await.map_err(say)?, 0)?;
    drop(db);
    let agrees = |who: &str, tenant: &str| {
        format!(
            "insert into bidcad.accepted_texts (account_id, tenant_id, text, version, locale) values (test.id('{who}'), {tenant}, 'terms', '2', 'en')"
        )
    };
    for (sql, may) in [
        (agrees("ron", "null"), true),
        (agrees("ron", "test.id('rival')"), true),
        (agrees("rita", "null"), false),
        (agrees("ron", "test.id('studio')"), false),
    ] {
        same(&sql, refused(touch(&mut *w.auth(asks("ron", "rival")).await, &sql).await), (!may).then(|| NO_RIGHT.to_owned()))?;
    }
    let too_early = "insert into bidcad.payment_reminders (tenant_id, period_end, kind, days_before, account_id, sent_at) values (test.id('rival'), now(), 'renewal', 3, test.id('rita'), now() - interval '1 day')";
    let mut db = w.db.admin.acquire().await.map_err(say)?;
    same("sent before it was written", refused(touch(&mut db, too_early).await), Some(NEVER.to_owned()))?;
    // The same reminder is never sent twice.
    let again = "insert into bidcad.payment_reminders (tenant_id, period_end, kind, days_before, account_id) select tenant_id, period_end, kind, days_before, account_id from bidcad.payment_reminders";
    same("a reminder again", refused(touch(&mut *w.auth(asks("rita", "rival")).await, again).await), Some(NOT_UNIQUE.to_owned()))
}

/// Keys of actions and the list of what a new browser opened: each account its own.
pub async fn keys_and_openings_are_ones_own(w: &World) -> Found {
    let key = |who: &str| {
        format!(
            "insert into bidcad.action_keys (actor, key, operation, fingerprint) values (test.id('{who}')::text, 'k', 'drawings.create', test.hash('x')) on conflict do nothing"
        )
    };
    for who in ["mia", "carl"] {
        let mut db = w.app(asks(who, "studio")).await;
        same("first time", touch(&mut db, &key(who)).await.map_err(say)?, 1)?;
        same("again", touch(&mut db, &key(who)).await.map_err(say)?, 0)?;
        db.commit().await.map_err(say)?;
    }
    let mut db = w.app(asks("mia", "studio")).await;
    same("read", words(&mut db, "select actor from bidcad.action_keys").await.map_err(say)?.len(), 1)?;
    same("in the name of another", refused(touch(&mut db, &key("ron")).await), Some(NO_RIGHT.to_owned()))?;
    // The role for accounts: one's own, or, without a person, only words that are no account, and what is over.
    w.admin(
        "insert into bidcad.action_keys (actor, key, operation, fingerprint) values ('provider', 'k', 'payments.event', test.hash('x'));
         insert into bidcad.action_keys (actor, key, operation, fingerprint, expires_at) values (test.id('ron')::text, 'old', 'x', test.hash('x'), now() - interval '1 day')",
    )
    .await?;
    let keys = "select key from bidcad.action_keys where expires_at > now()";
    let count = async |who: &str, sql: &str| touch(&mut *w.auth(asks(who, "")).await, sql).await.map_err(say);
    same("mia's keys", count("mia", keys).await?, 1)?;
    same("mia's keys, and what is over", count("mia", "select key from bidcad.action_keys").await?, 1)?;
    same("mia clears what is over", count("mia", "delete from bidcad.action_keys").await?, 1)?;
    same("without a person: the provider's alone", count("", keys).await?, 1)?;
    same("without a person, changed", count("", "update bidcad.action_keys set answer = '{}'").await?, 1)?;
    same("without a person, removed", count("", "delete from bidcad.action_keys").await?, 2)?;
    same("in the name of an account", refused(touch(&mut *w.auth(asks("", "")).await, &key("ron")).await), Some(NO_RIGHT.to_owned()))?;
    let mut db = w.app(asks("mia", "studio")).await;
    let open =
        |who: &str, plan: &str| format!("insert into bidcad.new_browser_opens (account_id, drawing_id) values (test.id('{who}'), test.id('{plan}'))");
    same("own", touch(&mut db, &open("mia", "plan mia")).await.map_err(say)?, 1)?;
    db.commit().await.map_err(say)?;
    for sql in [open("mia", "plan carl"), open("carl", "plan mia")] {
        same(&sql, refused(touch(&mut *w.app(asks("mia", "studio")).await, &sql).await), Some(NO_RIGHT.to_owned()))?;
    }
    same(
        "of another",
        words(&mut *w.app(asks("carl", "studio")).await, "select drawing_id::text from bidcad.new_browser_opens").await.map_err(say)?.len(),
        0,
    )
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! {
    wall_inside_company an_id_of_somebody_else_does_nothing only_who_may_edit_changes_a_drawing the_wall_between_workspaces_holds_alone
    who_left_reads_nothing a_missing_setting_shows_nothing receiver_sees_no_past a_closed_place_reads_nothing the_roles_have_no_other_way
    a_forgotten_person_opens_nothing proofs_stay companies_are_apart_too the_log_tells_each_what_is_theirs keys_and_openings_are_ones_own
}
