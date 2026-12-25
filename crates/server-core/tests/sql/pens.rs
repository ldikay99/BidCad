//! One pen, and nobody writes late (ADR-0009 §3.3).

use crate::world::*;

const STATES: &str = "select string_agg(a.word || case when l.state = 'open' then '' else ' ' || greatest(0, ceil(extract(epoch from l.closes_at - clock_timestamp())))::int end, ', ' order by a.word) \
                      from bidcad.drawing_leases l join test.names a on a.id = l.drawing_id";

/// Whatever takes away the right to write closes the pen in the same transaction, with 5 seconds, and no other pen.
/// Each line is a plain change by the role of the server: nobody has to remember the pen.
pub async fn losing_the_right_closes_the_pen(w: &World) -> Found {
    let open = "plan carl, plan mia, plan paul, plan ron";
    let closed = "plan carl, plan mia 5, plan paul, plan ron";
    for (tenant, sql, want) in [
        ("studio", "update bidcad.seats set account_id = null where account_id = test.id('mia')", closed),
        ("studio", "update bidcad.seats set account_id = test.id('nina') where account_id = test.id('mia')", closed),
        ("studio", "delete from bidcad.seats where account_id = test.id('mia')", closed),
        ("studio", "update bidcad.memberships set role = 'administrator' where account_id = test.id('mia')", closed),
        ("studio", "update bidcad.memberships set ended_at = now() where account_id = test.id('mia')", closed),
        ("studio", "update bidcad.subscriptions set status = 'read_only'", "plan carl 5, plan mia 5, plan paul, plan ron"),
        ("rival", "update bidcad.subscriptions set status = 'disputed'", "plan carl, plan mia, plan paul, plan ron 5"),
        ("rival", "update bidcad.subscriptions set status = 'blocked'", "plan carl, plan mia, plan paul, plan ron 5"),
        // What takes no right away leaves the pen alone.
        ("studio", "update bidcad.subscriptions set status = 'payment_failed'", open),
        ("studio", "update bidcad.subscriptions set seats = 7", open),
        ("studio", "update bidcad.seats set last_given_at = now()", open),
        ("mia home", "delete from bidcad.seats", open),
    ] {
        // Always the owner of that workspace: nobody else may do all of this.
        let owner = match tenant {
            "studio" => "olga",
            "rival" => "rita",
            _ => "mia",
        };
        let mut db = w.people(asks(owner, tenant)).await;
        if touch(&mut db, sql).await.map_err(say)? == 0 {
            return Err(format!("changed nothing: {sql}"));
        }
        db.commit().await.map_err(say)?;
        same(sql, w.truth::<String>(STATES).await, want.to_owned())?;
        w.admin("alter table bidcad.memberships disable trigger user; alter table bidcad.seats disable trigger user; alter table bidcad.subscriptions disable trigger user;
                 update bidcad.drawing_leases set state = 'open', closes_at = null;
                 delete from bidcad.seats where id = test.id('seat studio mia') or account_id = test.id('nina');
                 insert into bidcad.seats (id, tenant_id, account_id) values (test.id('seat studio mia'), test.id('studio'), test.id('mia'));
                 update bidcad.memberships set role = 'member', ended_at = null where tenant_id = test.id('studio') and account_id = test.id('mia');
                 update bidcad.subscriptions set status = 'active' where tenant_id in (test.id('studio'), test.id('rival'));
                 alter table bidcad.memberships enable trigger user; alter table bidcad.seats enable trigger user; alter table bidcad.subscriptions enable trigger user")
            .await?;
    }
    // Who holds a drawing is changed by functions of the database only, so here the administrator does it.
    w.admin("update bidcad.drawings set holder_id = test.id('carl') where id = test.id('plan mia')").await?;
    same("another holder", w.truth::<String>(STATES).await, closed.to_owned())?;
    // A pen that closes already gets no more time.
    w.admin(
        "update bidcad.drawing_leases set closes_at = clock_timestamp() + interval '1 second' where drawing_id = test.id('plan mia');
             update bidcad.drawings set holder_id = null where id = test.id('plan mia')",
    )
    .await?;
    same("again", w.truth::<String>(STATES).await, "plan carl, plan mia 1, plan paul, plan ron".to_owned())
}

/// Two tabs of one place ask for the pen of two drawings at the same moment.
pub async fn one_pen_for_one_session(w: &World) -> Found {
    w.admin("select test.drawing('rival', 'plan two', 'rita', 'rita', 0)").await?;
    let take = |d: &str| format!("select stand_in.take_pen(test.id('{d}'), 'pen')::text");
    let mut first = w.app(asks("rita", "rival")).await;
    same("the first", words(&mut first, &take("plan rita")).await.map_err(say)?, vec!["true".into()])?;
    let second = At::once(w.app(asks("rita", "rival")).await, take("plan two")).await;
    second.waits(w).await?;
    first.commit().await.map_err(say)?;
    same("the second", refused(second.end().await), Some(NOT_UNIQUE.to_owned()))?;
    same("open pens", w.truth::<i64>("select count(*) from bidcad.drawing_leases where session_id = test.id('session rita')").await, 1)
}

/// The pen is given and the session ends, or the seat goes, at the same moment. Whoever comes second sees the first.
pub async fn a_pen_never_outlives_its_right(w: &World) -> Found {
    let take = "select stand_in.take_pen(test.id('plan adam'), 'pen')::text";
    let state = "select coalesce((select state from bidcad.drawing_leases where drawing_id = test.id('plan adam')), 'none')";
    for takes_away in [
        "select ended::text from bidcad.end_session(test.id('session adam'), 'taken_over')",
        &format!("{}; update bidcad.seats set account_id = null where account_id = test.id('adam') returning 'done'", lock(&["adam"])),
        &format!("{}; update bidcad.memberships set role = 'member' where account_id = test.id('adam') returning 'done'", lock(&["adam"])),
        "update bidcad.subscriptions set status = 'read_only' returning 'done'",
    ] {
        // The pen first: its end finds it and closes it.
        let mut pen = w.app(asks("adam", "studio")).await;
        same("pen", words(&mut pen, take).await.map_err(say)?, vec!["true".into()])?;
        let end = At::once(w.auth(asks("olga", "studio")).await, takes_away.to_owned()).await;
        end.waits(w).await?;
        pen.commit().await.map_err(say)?;
        end.end().await.map_err(say)?;
        same(format!("pen first, then {takes_away}"), w.truth::<String>(state).await, "closing".to_owned())?;
        reset(w).await?;
    }
    for takes_away in [
        "select ended::text from bidcad.end_session(test.id('session adam'), 'taken_over')",
        &format!("{}; update bidcad.seats set account_id = null where account_id = test.id('adam') returning 'done'", lock(&["adam"])),
        &format!("{}; update bidcad.memberships set ended_at = now() where account_id = test.id('adam') returning 'done'", lock(&["adam"])),
        "update bidcad.subscriptions set status = 'read_only' returning 'done'",
    ] {
        // The end first: no pen is given any more.
        let mut end = w.auth(asks("olga", "studio")).await;
        words(&mut end, takes_away).await.map_err(say)?;
        let pen = At::once(w.app(asks("adam", "studio")).await, take.to_owned()).await;
        pen.waits(w).await?;
        end.commit().await.map_err(say)?;
        same("pen", pen.end().await.map_err(say)?, vec![Some("false".to_owned())])?;
        same(format!("{takes_away}, then the pen"), w.truth::<String>(state).await, "none".to_owned())?;
        reset(w).await?;
    }
    // Another holder, both ways round. Functions of the database do this, so here the administrator.
    let pass_on = "update bidcad.drawings set holder_id = test.id('carl') where id = test.id('plan adam') returning 'done'";
    let mut pen = w.app(asks("adam", "studio")).await;
    same("pen", words(&mut pen, take).await.map_err(say)?, vec!["true".into()])?;
    let passed = At::once(w.db.admin.begin().await.map_err(say)?, pass_on.to_owned()).await;
    passed.waits(w).await?;
    pen.commit().await.map_err(say)?;
    passed.end().await.map_err(say)?;
    same("pen first, then another holder", w.truth::<String>(state).await, "closing".to_owned())?;
    reset(w).await?;
    let mut passed = w.db.admin.begin().await.map_err(say)?;
    words(&mut passed, pass_on).await.map_err(say)?;
    let pen = At::once(w.app(asks("adam", "studio")).await, take.to_owned()).await;
    pen.waits(w).await?;
    passed.commit().await.map_err(say)?;
    same("pen of a drawing passed on", refused(pen.end().await), Some(NO_RIGHT.to_owned()))?;
    same("another holder, then the pen", w.truth::<String>(state).await, "none".to_owned())?;
    Ok(())
}

async fn reset(w: &World) -> Found {
    w.admin(
        "delete from bidcad.drawing_leases where drawing_id = test.id('plan adam');
             update bidcad.sessions set ended_at = null, end_reason = null where id = test.id('session adam');
             update bidcad.seats set account_id = test.id('adam') where id = test.id('seat studio adam');
             update bidcad.memberships set role = 'administrator', ended_at = null where account_id = test.id('adam');
             update bidcad.subscriptions set status = 'active' where tenant_id = test.id('studio');
             update bidcad.drawings set holder_id = test.id('adam') where id = test.id('plan adam')",
    )
    .await
}

/// A record on its way and the end of the session, at the same moment: it is in completely, or not at all.
pub async fn a_record_and_the_end_at_once(w: &World) -> Found {
    let append = |base: i32| format!("select stand_in.append(test.id('plan mia'), 'pen plan mia', {base})::text");
    let head = "select head_seq::int from bidcad.drawings where id = test.id('plan mia')";
    let end = |reason: &str| format!("select ended::text from bidcad.end_session(test.id('session mia'), '{reason}')");

    let mut record = w.app(asks("mia", "studio")).await;
    same("the record", words(&mut record, &append(5)).await.map_err(say)?, vec!["6".into()])?;
    let ending = At::once(w.auth(asks("", "")).await, end("recovered")).await;
    ending.waits(w).await?;
    record.commit().await.map_err(say)?;
    ending.end().await.map_err(say)?;
    same("it is in", w.truth::<i32>(head).await, 6)?;
    let late = At::once(w.app(asks("mia", "studio")).await, append(6)).await;
    same("one more", late.end().await.map_err(say)?, vec![None])?;
    same("head", w.truth::<i32>(head).await, 6)?;

    // The end first, for each of the two kinds.
    for (reason, taken) in [("not_me", None), ("taken_over", Some("7".to_owned()))] {
        w.admin(
            "update bidcad.sessions set ended_at = null, end_reason = null where id = test.id('session mia');
                 update bidcad.drawing_leases set state = 'open', closes_at = null where drawing_id = test.id('plan mia')",
        )
        .await?;
        let mut ending = w.auth(asks("", "")).await;
        touch(&mut ending, &end(reason)).await.map_err(say)?;
        let record = At::once(w.app(asks("mia", "studio")).await, append(6)).await;
        record.waits(w).await?;
        ending.commit().await.map_err(say)?;
        same(format!("a record while the session ends: {reason}"), record.end().await.map_err(say)?, vec![taken])?;
    }
    // When the 5 seconds are over, nothing more.
    w.admin("update bidcad.drawing_leases set closes_at = clock_timestamp() where drawing_id = test.id('plan mia')").await?;
    let late = At::once(w.app(asks("mia", "studio")).await, append(7)).await;
    same("after the 5 seconds", late.end().await.map_err(say)?, vec![None])
}

/// A drawing in the bin takes no record, its pen is free, and it comes back as it was.
pub async fn the_bin_closes_the_pen(w: &World) -> Found {
    let bin = |d: &str, away: bool| format!("select bidcad.bin_drawing(test.id('{d}'), {away})::text");
    let state = "select concat_ws(' ', (select state from bidcad.drawing_leases where drawing_id = d.id), d.deleted_at is not null, d.head_seq) from bidcad.drawings d where d.id = test.id('plan mia')";
    // Not by whoever may not: a colleague, an owner without a seat, somebody of another company.
    for (who, tenant) in [("carl", "studio"), ("adam", "studio"), ("olga", "studio"), ("ron", "rival"), ("mia", "mia home")] {
        same(
            format!("{who} in {tenant}"),
            words(&mut *w.app(asks(who, tenant)).await, &bin("plan mia", true)).await.map_err(say)?,
            vec!["false".into()],
        )?;
    }
    same("untouched", w.truth::<String>(state).await, "open f 5".into())?;

    // A save on its way: the bin waits for it, and does not stand against it.
    let mut save = w.app(asks("mia", "studio")).await;
    same("pen", words(&mut save, "select stand_in.hold_pen(test.id('plan mia'))::text").await.map_err(say)?, vec!["true".into()])?;
    let away = At::once(w.app(asks("mia", "studio")).await, bin("plan mia", true)).await;
    away.waits(w).await?;
    same("the save", words(&mut save, "select stand_in.append(test.id('plan mia'), 'pen plan mia', 5)::text").await.map_err(say)?, vec!["6".into()])?;
    save.commit().await.map_err(say)?;
    same("in the bin", away.end().await.map_err(say)?, vec![Some("true".into())])?;
    same("pen closed", w.truth::<String>(state).await, "closing t 6".into())?;
    same(
        "no second left",
        w.truth::<bool>("select closes_at <= clock_timestamp() from bidcad.drawing_leases where drawing_id = test.id('plan mia')").await,
        true,
    )?;

    // Whoever writes the column by another way closes the pen too, and `append` looks at the bin by itself.
    w.admin("update bidcad.drawing_leases set state = 'open', closes_at = null where drawing_id = test.id('plan mia')").await?;
    let late = At::once(w.app(asks("mia", "studio")).await, "select stand_in.append(test.id('plan mia'), 'pen plan mia', 6)::text".into()).await;
    same("a record for the bin", late.end().await.map_err(say)?, vec![None])?;
    let mut back = w.app(asks("mia", "studio")).await;
    same("back", words(&mut back, &bin("plan mia", false)).await.map_err(say)?, vec!["true".into()])?;
    back.commit().await.map_err(say)?;
    w.admin("update bidcad.drawings set deleted_at = now() where id = test.id('plan mia')").await?;
    same("another way", w.truth::<String>(state).await, "closing t 6".into())
}

/// Mia puts a drawing away while she loses the right to: the bin waits for that, and then says no.
pub async fn the_bin_asks_when_the_right_is_settled(w: &World) -> Found {
    let member = "where account_id = test.id('mia') and tenant_id = test.id('studio')";
    let seat = "where id = test.id('seat studio mia')";
    let session = "where id = test.id('session mia')";
    let payment = "where tenant_id = test.id('studio')";
    for (takes_away, gives_back, which) in [
        ("update bidcad.memberships set ended_at = now()", "update bidcad.memberships set ended_at = null", member),
        ("update bidcad.seats set account_id = null", "update bidcad.seats set account_id = test.id('mia')", seat),
        (
            "update bidcad.sessions set ended_at = now(), end_reason = 'not_me'",
            "update bidcad.sessions set ended_at = null, end_reason = null",
            session,
        ),
        ("update bidcad.subscriptions set status = 'read_only'", "update bidcad.subscriptions set status = 'active'", payment),
    ] {
        // By the administrator, who locks this one row and nothing before it.
        let mut goodbye = w.db.admin.begin().await.map_err(say)?;
        // The pen is not what it waits for.
        touch(&mut goodbye, "set local session_replication_role = replica").await.map_err(say)?;
        same(takes_away, touch(&mut goodbye, &format!("{takes_away} {which}")).await.map_err(say)?, 1)?;
        let away = At::once(w.app(asks("mia", "studio")).await, "select bidcad.bin_drawing(test.id('plan mia'), true)::text".into()).await;
        away.waits(w).await.map_err(|e| format!("{takes_away}: {e}"))?;
        goodbye.commit().await.map_err(say)?;
        same(format!("the bin after {takes_away}"), away.end().await.map_err(say)?, vec![Some("false".into())])?;
        w.admin(&format!("{gives_back} {which}")).await?;
    }
    Ok(())
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! { losing_the_right_closes_the_pen one_pen_for_one_session a_pen_never_outlives_its_right a_record_and_the_end_at_once the_bin_closes_the_pen the_bin_asks_when_the_right_is_settled }
