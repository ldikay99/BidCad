//! Who may change who belongs, with which role and which seat (ADR-0009 §6). As the role of the server, with the workspace
//! set, which is all that a mistake in a route would leave.

use crate::world::*;

const NEW: &str = "insert into bidcad.memberships (tenant_id, account_id, role)";

/// Puts Olga's company back.
async fn as_before(w: &World) -> Found {
    w.admin(
        "delete from bidcad.memberships where tenant_id = test.id('studio') and account_id in (test.id('paul'), test.id('ron'));
         update bidcad.memberships set ended_at = null, role = 'owner' where tenant_id = test.id('studio') and account_id = test.id('olga');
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
         update bidcad.payment_orders set state = 'applied', provider_payment = 'p' where id = test.id('order studio')",
    )
    .await?;
    let seat = "insert into bidcad.seats (tenant_id, order_id, account_id) values (test.id('studio'), test.id('order studio'), ";
    let no = Some(NO_RIGHT);
    let cases: Vec<(&str, String, Option<&str>)> = vec![
        // Roles: the owner alone, and never the role of the owner.
        ("mia", role("mia", "owner"), no),
        ("mia", role("mia", "administrator"), no),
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
    for (who, sql, want) in cases {
        let mut db = w.auth(asks(who, "studio")).await;
        let done = touch(&mut db, &sql).await;
        if let Ok(rows) = done {
            same(format!("{who}, rows of {sql}"), rows, 1)?;
        }
        same(format!("{who}: {sql}"), refused(done), want.map(str::to_owned))?;
    }
    // Somebody of another company, or who left, reaches no row at all, and puts none in.
    for who in ["ron", "fred"] {
        for sql in [
            role("mia", "member"),
            ends("mia"),
            takes("mia"),
            gives("nina"),
            "update bidcad.invites set void_at = now() where tenant_id = test.id('studio')".into(),
        ] {
            same(format!("{who}: {sql}"), touch(&mut *w.auth(asks(who, "studio")).await, &sql).await.map_err(say)?, 0)?;
        }
        for sql in [invites(who, "member"), format!("{seat}null)"), format!("{NEW} values (test.id('studio'), test.id('{who}'), 'member')")] {
            same(format!("{who}: {sql}"), refused(touch(&mut *w.auth(asks(who, "studio")).await, &sql).await), Some(NO_RIGHT.to_owned()))?;
        }
    }
    // An ended membership never comes back, not even for the owner of the company.
    let back = "update bidcad.memberships set ended_at = null where account_id = test.id('fred')";
    same("Fred comes back", refused(touch(&mut *w.auth(asks("olga", "studio")).await, back).await), Some(NO_RIGHT.to_owned()))?;
    // Not even a function of ours gets around it.
    let mut db = w.db.admin.begin().await.map_err(say)?;
    touch(&mut db, "grant update on bidcad.memberships to bidcad_rules").await.map_err(say)?;
    touch(&mut db, "set local role bidcad_rules").await.map_err(say)?;
    same("a function makes an owner", refused(touch(&mut db, &role("mia", "owner")).await), Some(NO_RIGHT.to_owned()))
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
    touch(&mut db, "rollback to s").await.map_err(say)?;
    db.commit().await.map_err(say)?;
    same("used up", w.truth::<bool>("select accepted_at is not null from bidcad.invites").await, true)?;
    // He is sent away: the same invitation does not bring him back.
    let mut db = w.auth(asks("adam", "studio")).await;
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
    let mut db = w.auth(asks("mia", "mia home")).await;
    let end = "update bidcad.memberships set ended_at = now() where tenant_id = test.id('mia home')";
    same("alone in it", touch(&mut db, end).await.map_err(say)?, 1)
}

/// A drawing is made while its maker is sent away: it is not made, or it waits with the others for the owner.
pub async fn no_drawing_for_somebody_who_leaves(w: &World) -> Found {
    let make = "insert into bidcad.drawings (tenant_id, name, holder_id, created_by) values (test.id('studio'), 'late', test.id('mia'), test.id('mia')) returning 'made'";
    let mut goodbye = w.auth(asks("olga", "studio")).await;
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
tests! { only_the_right_people_change_people joining_needs_an_invitation an_empty_workspace_gets_one_owner no_drawing_for_somebody_who_leaves }
