//! Who may change who belongs, with which role and which seat (ADR-0009 §6). As the role of the server, with the workspace
//! set, which is all that a mistake in a route would leave.

use crate::world::*;

const NEW: &str = "insert into bidcad.memberships (tenant_id, account_id, role)";

/// Puts Olga's company back.
async fn as_before(w: &World) -> Found {
    w.admin(
        "delete from bidcad.memberships where tenant_id = test.id('studio') and account_id in (test.id('paul'), test.id('ron'));
         update bidcad.memberships set ended_at = null, role = 'owner' where tenant_id = test.id('studio') and account_id = test.id('olga');
         update bidcad.memberships set ended_at = null where tenant_id = test.id('studio') and account_id = test.id('adam');
         update bidcad.invites set accepted_at = null, void_at = null, expires_at = now() + interval '7 days', invited_by = test.id('olga'), role = 'member'",
    )
    .await
}

/// Each line: who asks, in the studio, what, and whether it goes through. `None` is a refusal.
pub async fn only_the_right_people_change_people(w: &World) -> Found {
    let role = |who: &str, role: &str| {
        format!("update bidcad.memberships set role = '{role}' where tenant_id = test.id('studio') and account_id = test.id('{who}')")
    };
    let ends =
        |who: &str| format!("update bidcad.memberships set ended_at = now() where tenant_id = test.id('studio') and account_id = test.id('{who}')");
    let takes =
        |who: &str| format!("update bidcad.seats set account_id = null where tenant_id = test.id('studio') and account_id = test.id('{who}')");
    let gives = |who: &str| format!("update bidcad.seats set account_id = test.id('{who}') where id = test.id('free seat')");
    let invites = |who: &str, role: &str| {
        format!(
            "insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at) values (test.hash('new'), test.id('studio'), 'x@example.test', '{role}', test.id('{who}'), now() + interval '7 days')"
        )
    };
    w.admin(
        "insert into bidcad.seats (id, tenant_id) values (test.id('free seat'), test.id('studio'));
         update bidcad.payment_orders set state = 'applied', provider_payment = 'p', seats = 9 where id = test.id('order studio')",
    )
    .await?;
    let seat = "insert into bidcad.seats (tenant_id, order_id, account_id) values (test.id('studio'), test.id('order studio'), ";
    let no = Some(NO_RIGHT);
    let cases: Vec<(&str, String, Option<&str>)> = vec![
        // Roles: the owner alone, and never the role of the owner.
        ("mia", role("mia", "administrator"), no),
        ("mia", role("mia", "owner"), no),
        ("adam", role("mia", "administrator"), no),
        ("adam", role("adam", "owner"), no),
        ("olga", role("mia", "administrator"), None),
        ("olga", role("adam", "member"), None),
        ("olga", role("mia", "owner"), no),
        ("olga", role("olga", "member"), no),
        ("", role("mia", "administrator"), no),
        // Goodbyes.
        ("mia", ends("carl"), no),
        ("mia", ends("mia"), no),
        ("adam", ends("mia"), None),
        ("adam", ends("adam"), None),
        ("adam", ends("olga"), no),
        ("olga", ends("adam"), None),
        ("olga", ends("olga"), no), // while others are there
        // Seats.
        ("mia", takes("carl"), no),
        ("mia", takes("mia"), no),
        ("mia", gives("nina"), no),
        ("nina", gives("nina"), no),
        ("adam", takes("mia"), None),
        ("adam", takes("adam"), None),
        ("adam", gives("nina"), None),
        ("adam", gives("olga"), no),
        ("olga", gives("olga"), None),
        ("olga", takes("adam"), None),
        ("olga", gives("fred"), no), // who left
        ("olga", gives("ron"), no),  // of another company
        (
            "adam",
            "update bidcad.seats set account_id = test.id('nina') where account_id = test.id('mia') and tenant_id = test.id('studio')".into(),
            None,
        ),
        ("adam", "update bidcad.seats set ends_at = now() where id = test.id('free seat')".into(), no),
        ("olga", "update bidcad.seats set ends_at = now() where id = test.id('free seat')".into(), None),
        ("adam", "delete from bidcad.seats where id = test.id('free seat')".into(), no),
        ("", "delete from bidcad.seats where id = test.id('free seat')".into(), no), // its time is not over
        ("adam", format!("{seat}null)"), no),
        ("olga", format!("{seat}null)"), None),
        ("", format!("{seat}test.id('olga'))"), None),
        ("", format!("{seat}test.id('nina'))"), no),
        ("", gives("olga"), None),
        ("", gives("nina"), no), // a job gives nobody but the owner a seat
        ("olga", "insert into bidcad.seats (tenant_id) values (test.id('studio'))".into(), Some(NEVER)), // nobody paid for it
        // Invitations.
        ("mia", invites("mia", "member"), no),
        ("adam", invites("adam", "member"), None),
        ("adam", invites("adam", "administrator"), no),
        ("adam", invites("olga", "member"), no), // in the name of somebody else
        ("olga", invites("olga", "administrator"), None),
        ("olga", invites("olga", "member").replace("7 days", "8 days"), Some(NEVER)),
        ("mia", "update bidcad.invites set void_at = now()".into(), no),
        ("adam", "update bidcad.invites set void_at = now()".into(), None),
        ("adam", "update bidcad.invites set accepted_at = now()".into(), no), // written to Paul
    ];
    all_of(w, cases).await?;
    // Between two administrators, and with invitations that are over or for an administrator. The order is not paid yet.
    let y = "insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at) values (test.hash('new'), test.id('studio'), 'Y@example.test', 'member', ";
    let x = "insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at, accepted_at) values (test.hash('new'), test.id('studio'), 'x@example.test', 'member', test.id('olga'), now(), now())";
    w.admin(
        "update bidcad.memberships set role = 'administrator' where tenant_id = test.id('studio') and account_id in (test.id('carl'), test.id('nina'));
         update bidcad.payment_orders set state = 'open', provider_payment = null where id = test.id('order studio');
         insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at, void_at)
           values (test.hash('chief'), test.id('studio'), 'y@example.test', 'administrator', test.id('olga'), now() + interval '7 days', null),
                  (test.hash('void'), test.id('studio'), 'z@example.test', 'member', test.id('olga'), now() + interval '7 days', now())",
    )
    .await?;
    all_of(
        w,
        vec![
            ("adam", ends("carl"), no),
            ("adam", takes("carl"), no),
            ("adam", gives("nina"), no),
            ("olga", ends("carl"), None),
            ("olga", takes("carl"), None),
            ("olga", gives("nina"), None),
            ("olga", format!("{seat}null)"), Some(NEVER)),
            ("olga", "update bidcad.invites set void_at = null where hash = test.hash('void')".into(), no),
            ("olga", x.into(), no),
            ("adam", "update bidcad.invites set void_at = now() where hash = test.hash('chief')".into(), no),
            ("olga", "update bidcad.invites set void_at = now() where hash = test.hash('chief')".into(), None),
            // A newer invitation withdraws the older one, so it needs the same right.
            ("adam", format!("{y}test.id('adam'), now() + interval '7 days')"), no),
            ("olga", format!("{y}test.id('olga'), now() + interval '7 days')"), None),
        ],
    )
    .await?;
    w.admin(
        "update bidcad.memberships set role = 'member' where tenant_id = test.id('studio') and account_id in (test.id('carl'), test.id('nina'));
         delete from bidcad.invites where hash in (test.hash('chief'), test.hash('void'))",
    )
    .await?;
    // Somebody of another company, or who left, reaches no row at all, and puts none in.
    for who in ["ron", "fred"] {
        for sql in [
            role("mia", "member"),
            ends("mia"),
            takes("mia"),
            gives("nina"),
            "update bidcad.invites set void_at = now() where tenant_id = test.id('studio')".into(),
        ] {
            same(format!("{who}: {sql}"), touch(&mut *w.people(asks(who, "studio")).await, &sql).await.map_err(say)?, 0)?;
        }
        for sql in [invites(who, "member"), format!("{seat}null)"), format!("{NEW} values (test.id('studio'), test.id('{who}'), 'member')")] {
            same(format!("{who}: {sql}"), refused(touch(&mut *w.people(asks(who, "studio")).await, &sql).await), Some(NO_RIGHT.to_owned()))?;
        }
    }
    // An ended membership never comes back, not even for the owner of the company.
    let back = "update bidcad.memberships set ended_at = null where account_id = test.id('fred')";
    same("Fred comes back", refused(touch(&mut *w.people(asks("olga", "studio")).await, back).await), Some(NO_RIGHT.to_owned()))?;
    // Not even a function of ours gets around it.
    let mut db = w.db.admin.begin().await.map_err(say)?;
    touch(&mut db, "grant update on bidcad.memberships to bidcad_rules").await.map_err(say)?;
    touch(&mut db, &format!("select set_config('bidcad.tenant', test.id('studio')::text, true); {PRETEND}; set local role bidcad_rules"))
        .await
        .map_err(say)?;
    same("a function makes an owner", refused(touch(&mut db, &role("mia", "owner")).await), Some(NO_RIGHT.to_owned()))
}

/// Each line: who asks, in the studio, with everybody locked, what, and the code of the refusal.
async fn all_of(w: &World, cases: Vec<(&str, String, Option<&str>)>) -> Found {
    for (who, sql, want) in cases {
        let mut db = w.people(asks(who, "studio")).await;
        let done = touch(&mut db, &sql).await;
        if let Ok(rows) = done {
            same(format!("{who}, rows of {sql}"), rows, 1)?;
        }
        same(format!("{who}: {sql}"), refused(done), want.map(str::to_owned))?;
    }
    Ok(())
}

/// Whoever changes people, seats, invitations or the holder of a drawing locks everybody first. A forgotten lock is refused
/// each time, and does not wait for the day on which two of them meet.
pub async fn a_forgotten_lock_is_refused(w: &World) -> Found {
    w.admin("insert into bidcad.seats (id, tenant_id) values (test.id('free seat'), test.id('studio'))").await?;
    let changes = [
        "update bidcad.memberships set role = 'administrator' where account_id = test.id('mia')",
        "update bidcad.memberships set ended_at = now() where account_id = test.id('mia')",
        "update bidcad.seats set account_id = null where account_id = test.id('mia')",
        "update bidcad.seats set account_id = test.id('nina') where id = test.id('free seat')",
        "delete from bidcad.seats where account_id = test.id('mia')",
    ];
    let forgotten = || Some(FORGOTTEN.to_owned());
    for sql in changes {
        // Nobody locked, only oneself, and somebody else.
        for before in ["", &format!("{}; ", lock(&[])), &format!("{}; ", lock(&["carl"]))] {
            let sql = format!("{before}{sql}");
            same(&sql, refused(touch(&mut *w.auth(asks("olga", "studio")).await, &sql).await), forgotten())?;
        }
        let sql = format!("{}; {sql}", lock(&["mia", "nina"]));
        same(&sql, touch(&mut *w.auth(asks("olga", "studio")).await, &sql).await.map_err(say)?, 1)?;
    }
    for sql in [
        "update bidcad.invites set void_at = now()",
        "insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at) values (test.hash('new'), test.id('studio'), 'x@example.test', 'member', test.id('olga'), now())",
    ] {
        same(sql, refused(touch(&mut *w.auth(asks("olga", "studio")).await, sql).await), forgotten())?;
        let sql = format!("{}; {sql}", lock(&[]));
        same(&sql, touch(&mut *w.auth(asks("olga", "studio")).await, &sql).await.map_err(say)?, 1)?;
    }
    // A second call may repeat the first, and brings nobody new.
    for (second, want) in [(lock(&["mia"]), None), (lock(&["mia", "carl"]), forgotten())] {
        let sql = format!("{}; {second}", lock(&["nina", "mia"]));
        same(&sql, refused(touch(&mut *w.auth(asks("olga", "studio")).await, &sql).await), want)?;
    }
    // A session ends after that, and only the one of somebody who was locked. Alone it needs nothing.
    let end = "select bidcad.end_session(test.id('session mia'), 'by_us')";
    for (sql, want) in [
        (format!("{end}; {}", lock(&["mia"])), forgotten()),
        (format!("{}; {end}", lock(&["carl"])), forgotten()),
        (format!("{}; {end}", lock(&["mia"])), None),
        (end.to_owned(), None),
    ] {
        same(&sql, refused(touch(&mut *w.auth(asks("olga", "studio")).await, &sql).await), want)?;
    }
    // A drawing is passed on by functions of the database: only to somebody who was locked, and who is there.
    for (locked, receiver, want) in [("carl", "carl", None), ("mia", "carl", forgotten()), ("fred", "fred", Some(NO_RIGHT.to_owned()))] {
        let mut db = w.db.admin.begin().await.map_err(say)?;
        let sql = format!(
            "select set_config('bidcad.tenant', test.id('studio')::text, true), set_config('bidcad.account', test.id('olga')::text, true); set local role bidcad_rules; \
             {}; update bidcad.drawings set holder_id = test.id('{receiver}') where id = test.id('plan mia')",
            lock(&[locked])
        );
        same(format!("{locked} is locked, {receiver} receives"), refused(touch(&mut db, &sql).await), want)?;
    }
    // It says who is there, and with which role.
    let who = "select a.word || ' ' || l.its_role from bidcad.lock_people(array[test.id('mia'), test.id('fred'), test.id('ron')]) l join test.names a on a.id = l.person order by 1";
    same(who, words(&mut *w.auth(asks("adam", "studio")).await, who).await.map_err(say)?, vec!["adam administrator".into(), "mia member".into()])
}

/// Whoever was sent away comes back with a new invitation only: not with a second one, and not with an older one.
pub async fn a_goodbye_ends_every_invitation(w: &World) -> Found {
    let invites = |who: &str, word: &str| {
        format!(
            "{}; insert into bidcad.invites (hash, tenant_id, mail, role, invited_by, expires_at) values (test.hash('{word}'), test.id('studio'), 'paul@Example.test', 'member', test.id('{who}'), now() + interval '7 days')",
            lock(&[])
        )
    };
    let does = async |who: &str, sql: &str| -> Result<Option<String>, String> {
        let mut db = w.auth(asks(who, "studio")).await;
        let done = refused(touch(&mut db, sql).await);
        if done.is_none() { db.commit().await } else { db.rollback().await }.map_err(say)?;
        Ok(done)
    };
    let open = "select coalesce(string_agg(case hash when test.hash('invite') then 'first' when test.hash('second') then 'second' else 'third' end, ' '), 'none') from bidcad.invites where accepted_at is null and void_at is null";
    let joins = format!("{NEW} values (test.id('studio'), test.id('paul'), 'member')");
    let refusal = || Some(NO_RIGHT.to_owned());

    same("a newer one", does("olga", &invites("olga", "second")).await?, None)?;
    same("replaces the older one", w.truth::<String>(open).await, "second".to_owned())?;
    same("Paul joins", does("paul", &joins).await?, None)?;
    // He is a member, and somebody invites him once more. It is not used, and he is sent away.
    same("one too many", does("adam", &invites("adam", "third")).await?, None)?;
    let goodbye = format!(
        "{}; update bidcad.memberships set ended_at = now() - interval '1 day' where tenant_id = test.id('studio') and account_id = test.id('paul')",
        lock(&["paul"])
    );
    same("the goodbye", does("olga", &goodbye).await?, None)?;
    same("withdraws what was written to him", w.truth::<String>(open).await, "none".to_owned())?;
    same("coming back alone", does("paul", &joins).await?, refusal())?;
    // Even if one had been left: it is older than the goodbye, whose time nobody chooses.
    w.admin("update bidcad.invites set void_at = null where hash = test.hash('third')").await?;
    same("with an older one", does("paul", &joins).await?, refusal())?;
    // Nobody chooses the time of an invitation or a membership either.
    let dated =
        invites("olga", "fourth").replace("expires_at)", "expires_at, created_at)").replace("'7 days')", "'7 days', now() + interval '1 day')");
    same("an invitation of tomorrow", does("olga", &dated).await?, refusal())?;
    let dated = format!("{} values (test.id('studio'), test.id('paul'), 'member', now())", NEW.replace("role)", "role, created_at)"));
    same("a membership with a time", does("paul", &dated).await?, refusal())?;
    same("a new one", does("olga", &invites("olga", "fourth")).await?, None)?;
    same("brings him back", does("paul", &joins).await?, None)?;
    // What somebody wrote goes with them.
    same("written by adam", does("adam", &invites("adam", "by adam").replace("paul@Example.test", "x@example.test")).await?, None)?;
    same("adam leaves", does("adam", &goodbye.replace("'paul'", "'adam'")).await?, None)?;
    same("his invitation", w.truth::<bool>("select void_at is not null from bidcad.invites where hash = test.hash('by adam')").await, true)
}

/// Joining needs an invitation that counts, to this very address, for this very role, and uses it up.
pub async fn joining_needs_an_invitation(w: &World) -> Found {
    let join = |who: &str, role: &str| format!("{NEW} values (test.id('studio'), test.id('{who}'), '{role}')");
    let paul = join("paul", "member");
    for (what, before) in [
        ("withdrawn", "update bidcad.invites set void_at = now()"),
        ("used", "update bidcad.invites set accepted_at = now()"),
        ("too old", "update bidcad.invites set expires_at = now()"),
        ("written by somebody who left", "update bidcad.invites set invited_by = test.id('fred')"),
        (
            "written by an administrator who has left",
            "update bidcad.memberships set ended_at = now() where tenant_id = test.id('studio') and account_id = test.id('adam'); update bidcad.invites set invited_by = test.id('adam')",
        ),
        ("written by a member", "update bidcad.invites set invited_by = test.id('mia')"),
        ("for a role an administrator cannot give", "update bidcad.invites set invited_by = test.id('adam'), role = 'administrator'"),
        ("to another address", "update bidcad.invites set mail = 'paul@example.test.example'"),
        ("to an address that is not confirmed", "update bidcad.accounts set mail_confirmed_at = null where id = test.id('paul')"),
    ] {
        w.admin(before).await?;
        let role = if what.starts_with("for a role") { "administrator" } else { "member" };
        same(what, refused(touch(&mut *w.auth(asks("paul", "studio")).await, &join("paul", role)).await), Some(NO_RIGHT.to_owned()))?;
        as_before(w).await?;
        w.admin(
            "update bidcad.accounts set mail_confirmed_at = now() where id = test.id('paul'); update bidcad.invites set mail = 'Paul@Example.test'",
        )
        .await?;
    }
    for (who, sql) in [
        ("paul", join("paul", "administrator")),
        ("paul", join("paul", "owner")),
        ("ron", join("ron", "member")),
        ("ron", paul.clone()), // for somebody else
        ("", paul.clone()),
    ] {
        same(format!("{who}: {sql}"), refused(touch(&mut *w.auth(asks(who, "studio")).await, &sql).await), Some(NO_RIGHT.to_owned()))?;
    }
    // As it should be: he joins, takes the seat the invitation names, and the invitation is used up.
    w.admin(
        "insert into bidcad.seats (id, tenant_id) values (test.id('kept seat'), test.id('studio')), (test.id('other seat'), test.id('studio'));
         update bidcad.invites set seat_id = test.id('kept seat')",
    )
    .await?;
    let mut db = w.auth(asks("paul", "studio")).await;
    same(
        "nothing before",
        touch(&mut db, "update bidcad.seats set account_id = test.id('paul') where id = test.id('kept seat')").await.map_err(say)?,
        0,
    )?;
    same("joins", touch(&mut db, &paul).await.map_err(say)?, 1)?;
    same("the seat", touch(&mut db, "update bidcad.seats set account_id = test.id('paul') where id = test.id('kept seat')").await.map_err(say)?, 1)?;
    touch(&mut db, "savepoint s").await.map_err(say)?;
    let more = "update bidcad.seats set account_id = test.id('paul') where id = test.id('other seat')";
    same("another seat", refused(touch(&mut db, more).await), Some(NO_RIGHT.to_owned()))?;
    drop(db);
    // Only in the transaction in which he joins. After that he asks like everybody.
    let mut db = w.auth(asks("paul", "studio")).await;
    same("joins without the seat", touch(&mut db, &paul).await.map_err(say)?, 1)?;
    db.commit().await.map_err(say)?;
    let later = "update bidcad.seats set account_id = test.id('paul') where id = test.id('kept seat')";
    same("the seat, later", refused(touch(&mut *w.people(asks("paul", "studio")).await, later).await), Some(NO_RIGHT.to_owned()))?;
    same("used up", w.truth::<bool>("select accepted_at is not null from bidcad.invites").await, true)?;
    // He is sent away: the same invitation does not bring him back.
    let mut db = w.people(asks("adam", "studio")).await;
    touch(&mut db, "update bidcad.memberships set ended_at = now() where account_id = test.id('paul') and tenant_id = test.id('studio')")
        .await
        .map_err(say)?;
    db.commit().await.map_err(say)?;
    same("again", refused(touch(&mut *w.auth(asks("paul", "studio")).await, &paul).await), Some(NO_RIGHT.to_owned()))
}

/// Signing up, and founding a company: the first owner, and only the first.
pub async fn an_empty_workspace_gets_one_owner(w: &World) -> Found {
    let mut db = w.auth(asks("ron", "new firm")).await;
    for sql in [
        "insert into bidcad.tenants (id, kind, name) values (test.id('new firm'), 'company', 'New')",
        "insert into bidcad.memberships (tenant_id, account_id, role) values (test.id('new firm'), test.id('ron'), 'owner')",
        "insert into bidcad.subscriptions (tenant_id) values (test.id('new firm'))",
    ] {
        same(sql, touch(&mut db, sql).await.map_err(say)?, 1)?;
    }
    db.commit().await.map_err(say)?;
    // Also not in one that everybody has left.
    w.admin("update bidcad.memberships set ended_at = now() where tenant_id = test.id('new firm')").await?;
    let mine = "insert into bidcad.memberships (tenant_id, account_id, role) values (test.id('new firm'), test.id('mia'), 'owner')";
    same("a workspace that had one", refused(touch(&mut *w.auth(asks("mia", "new firm")).await, mine).await), Some(NO_RIGHT.to_owned()))?;
    // The owner leaves last.
    let mut db = w.people(asks("mia", "mia home")).await;
    let end = "update bidcad.memberships set ended_at = now() where tenant_id = test.id('mia home')";
    same("alone in it", touch(&mut db, end).await.map_err(say)?, 1)
}

/// A drawing is made while its maker is sent away: it is not made, or it waits with the others for the owner.
pub async fn no_drawing_for_somebody_who_leaves(w: &World) -> Found {
    let make = "insert into bidcad.drawings (tenant_id, name, holder_id, created_by) values (test.id('studio'), 'late', test.id('mia'), test.id('mia')) returning 'made'";
    let mut goodbye = w.people(asks("olga", "studio")).await;
    touch(&mut goodbye, "update bidcad.memberships set ended_at = now() where account_id = test.id('mia')").await.map_err(say)?;
    let made = At::once(w.app(asks("mia", "studio")).await, make.to_owned()).await;
    made.waits(w).await?;
    goodbye.commit().await.map_err(say)?;
    same("made after the goodbye", refused(made.end().await), Some(NO_RIGHT.to_owned()))?;
    same("drawings called late", w.truth::<i64>("select count(*) from bidcad.drawings where name = 'late'").await, 0)
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! {
    only_the_right_people_change_people a_forgotten_lock_is_refused a_goodbye_ends_every_invitation joining_needs_an_invitation
    an_empty_workspace_gets_one_owner no_drawing_for_somebody_who_leaves
}
