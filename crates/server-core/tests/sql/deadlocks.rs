//! The one order of all locks (ADR-0009 §3.3, migrations/README.md). Each test runs two transactions into each other twice:
//! in the right order both get through, in the wrong one PostgreSQL has to kill one of them.

use crate::world::*;

/// `first` begins, `second` begins and waits for it, `first` goes on. The code of the error of either, if there was one.
async fn meet(
    w: &World,
    mut first: sqlx::Transaction<'static, sqlx::Postgres>,
    begins: &str,
    second: (sqlx::Transaction<'static, sqlx::Postgres>, &str),
    goes_on: &str,
) -> Result<Option<String>, String> {
    words(&mut first, begins).await.map_err(say)?;
    let second = At::once(second.0, second.1.to_owned()).await;
    if let Err(e) = second.waits(w).await {
        return Err(format!("{e}: it gave {:?}", second.end().await));
    }
    let went_on = words(&mut first, goes_on).await;
    let first_failed = went_on.is_err();
    if first_failed { first.rollback().await } else { first.commit().await }.map_err(say)?;
    let ended = second.end().await;
    Ok(refused(went_on).or(refused(ended)))
}

/// Mia's pen, session and seat as they were.
async fn as_before(w: &World) -> Found {
    w.admin(
        "update bidcad.sessions set ended_at = null, end_reason = null where id = test.id('session mia');
         update bidcad.drawing_leases set state = 'open', closes_at = null;
         update bidcad.uploads set state = 'open', finish_by = now() + interval '1 hour';
         update bidcad.drawings set holder_id = test.id('mia'), deleted_at = null where id = test.id('plan mia');
         update bidcad.memberships set ended_at = null where account_id = test.id('mia');
         update bidcad.drawing_leases set state = 'open', closes_at = null;
         update bidcad.seats set account_id = test.id('mia') where id = test.id('seat studio mia')",
    )
    .await
}

const PEN: &str = "select stand_in.hold_pen(test.id('plan mia'))::text";
const UPLOAD: &str = "select stand_in.hold_upload(test.id('upload plan mia'))::text";
const END: &str = "select ended::text from bidcad.end_session(test.id('session mia'), 'taken_over')";

async fn save(w: &World) -> String {
    let head: i32 = w.truth("select head_seq::int from bidcad.drawings where id = test.id('plan mia')").await;
    // Nothing saved is null, which is no text and counts as a failure.
    format!("select stand_in.append(test.id('plan mia'), 'pen plan mia', {head})::text")
}

/// Somebody takes over the place while its last record is being saved. The record names account and session, so a login
/// that holds one of them more tightly than it needs stands against it.
pub async fn a_take_over_never_stands_against_a_save(w: &World) -> Found {
    for (row, lock, want) in [
        ("accounts where id = test.id('mia')", "no key update", None),
        ("sessions where id = test.id('session mia')", "no key update", None),
        ("accounts where id = test.id('mia')", "update", Some(DEADLOCK)),
        ("sessions where id = test.id('session mia')", "update", Some(DEADLOCK)),
    ] {
        let login = format!(
            "with held as materialized (select test.id('session mia') as session from bidcad.{row} for {lock}) select e.ended::text from held, bidcad.end_session(held.session, 'taken_over') e"
        );
        let got = meet(w, w.app(asks("mia", "studio")).await, PEN, (w.auth(asks("mia", "")).await, &login), &save(w).await).await?;
        same(format!("{row} for {lock}"), got, want.map(str::to_owned))?;
        as_before(w).await?;
    }
    Ok(())
}

/// An upload ends while its session ends: pen first, then the upload.
pub async fn an_upload_locks_the_pen_first(w: &World) -> Found {
    for (begins, goes_on, want) in [(PEN, UPLOAD, None), (UPLOAD, PEN, Some(DEADLOCK))] {
        let got = meet(w, w.app(asks("mia", "studio")).await, begins, (w.auth(asks("", "")).await, END), goes_on).await?;
        same(format!("{begins}, then {goes_on}"), got, want.map(str::to_owned))?;
        as_before(w).await?;
    }
    Ok(())
}

/// A seat is taken back while its person asks for a pen: the session is locked before the seat, by lock_people().
pub async fn a_session_ends_before_its_seat_goes(w: &World) -> Found {
    let seat = "update bidcad.seats set account_id = null where id = test.id('seat studio mia') returning 'gone'";
    let (locks, end_and_seat, pretends) = (lock(&["mia"]), format!("{END}; {seat}"), format!("{PRETEND}; {seat}"));
    let pen = "select stand_in.take_pen(test.id('plan mia'), 'pen')::text";
    for (begins, goes_on, want) in [(&locks, end_and_seat.as_str(), None), (&pretends, END, Some(DEADLOCK))] {
        let got = meet(w, w.auth(asks("olga", "studio")).await, begins, (w.app(asks("mia", "studio")).await, pen), goes_on).await?;
        same(format!("{begins}, then {goes_on}"), got, want.map(str::to_owned))?;
        as_before(w).await?;
    }
    Ok(())
}

/// A drawing is passed on while it is being saved: its pen first, then the drawing.
pub async fn passing_on_closes_the_pen_first(w: &World) -> Found {
    for (pen_first, want) in [(true, None), (false, Some(DEADLOCK))] {
        let pass = format!("select stand_in.pass_on(test.id('plan mia'), test.id('carl'), {pen_first})");
        let got = meet(w, w.app(asks("mia", "studio")).await, PEN, (w.auth(asks("olga", "studio")).await, &pass), &save(w).await).await?;
        same(format!("pen first: {pen_first}"), got, want.map(str::to_owned))?;
        as_before(w).await?;
    }
    Ok(())
}

/// Two change people at the same moment, each with the rows in the order of the README. The guards look at memberships while
/// they hold the seat or the invitation, so everybody concerned is locked at once and first. The one who only pretends to
/// have done that stands against the other.
pub async fn everybody_concerned_is_locked_at_once(w: &World) -> Found {
    w.admin("insert into bidcad.seats (id, tenant_id) values (test.id('free seat'), test.id('studio'))").await?;
    let ends =
        |who: &str| format!("update bidcad.memberships set ended_at = now() where account_id = test.id('{who}') and tenant_id = test.id('studio')");
    let withdraws = "update bidcad.invites set void_at = now() where hash = test.hash('invite') returning 'done'";
    let gives_back = "update bidcad.seats set account_id = null where id = test.id('seat studio adam') returning 'done'";
    let gives = |who: &str| format!("update bidcad.seats set account_id = test.id('{who}') where id = test.id('free seat') returning 'done'");
    for (what, concerned, goes_on, second) in [
        ("an administrator who withdraws an invitation", ["adam", "nina"], format!("{}; {withdraws}", ends("adam")), withdraws.to_owned()),
        ("an administrator who gives back their seat", ["adam", "nina"], format!("{}; {gives_back}", ends("adam")), gives_back.to_owned()),
        ("a member who is given a seat", ["carl", "nina"], format!("{}; {}", ends("carl"), gives("nina")), gives("carl")),
    ] {
        // Whoever waited finds out that they, or the one they wanted to give something to, are gone.
        for (locks, want) in [(lock(&["carl", "nina"]), NO_RIGHT), (PRETEND.to_owned(), DEADLOCK)] {
            let owner = w.auth(asks("olga", "studio")).await;
            let second = format!("{locks}; {second}");
            let got = meet(w, owner, &lock(&concerned), (w.auth(asks("adam", "studio")).await, &second), &goes_on).await?;
            same(format!("the owner ends {what}: {locks}"), got, Some(want.to_owned()))?;
            w.admin(
                "update bidcad.seats set account_id = null where id = test.id('free seat');
                 update bidcad.memberships set ended_at = null where tenant_id = test.id('studio') and account_id in (test.id('adam'), test.id('carl'));
                 update bidcad.seats set account_id = test.id('adam') where id = test.id('seat studio adam');
                 update bidcad.invites set void_at = null",
            )
            .await?;
        }
    }
    Ok(())
}

/// Mia is sent away, or loses her seat, while she puts her open drawing in the bin, or while the owner passes it on. Both
/// want her session, her membership and her pen.
pub async fn a_goodbye_meets_the_work_of_that_person(w: &World) -> Found {
    let bin = "select bidcad.bin_drawing(test.id('plan mia'), true)::text";
    let pass = "select stand_in.pass_on(test.id('plan mia'), test.id('carl'), true)";
    let ends = "update bidcad.memberships set ended_at = now() where account_id = test.id('mia') and tenant_id = test.id('studio') returning 'done'";
    let takes = "update bidcad.seats set account_id = null where id = test.id('seat studio mia') returning 'done'";
    let locks = lock(&["mia"]);
    for change in [ends, takes] {
        // The seat itself, or the end of the session before it: either way the other one waits at the first lock.
        for (begins, goes_on) in [(locks.clone(), format!("{END}; {change}")), (format!("{locks}; {END}"), change.to_owned())] {
            for (who, does) in [("mia", bin), ("olga", pass)] {
                let other = if who == "mia" { w.app(asks(who, "studio")).await } else { w.auth(asks(who, "studio")).await };
                let got = meet(w, w.auth(asks("adam", "studio")).await, &begins, (other, does), &goes_on).await?;
                same(format!("{begins}, meanwhile {does}, then {goes_on}"), got, None)?;
                as_before(w).await?;
            }
        }
        // The change before the end, by somebody who only pretends to have locked her.
        let begins = format!("{PRETEND}; {change}");
        let got = meet(w, w.auth(asks("adam", "studio")).await, &begins, (w.app(asks("mia", "studio")).await, bin), END).await?;
        same(format!("{change}, then the end"), got, Some(DEADLOCK.to_owned()))?;
        as_before(w).await?;
    }
    // Nobody of them logs in meanwhile: that would be a session nobody locked.
    let mut goodbye = w.auth(asks("adam", "studio")).await;
    touch(&mut goodbye, &locks).await.map_err(say)?;
    let login = At::once(w.auth(asks("mia", "")).await, "select mail from bidcad.accounts where id = test.id('mia') for no key update".into()).await;
    login.waits(w).await.map_err(|e| format!("a login: {e}"))?;
    drop(goodbye);
    login.end().await.map(drop).map_err(say)
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! {
    a_take_over_never_stands_against_a_save an_upload_locks_the_pen_first a_session_ends_before_its_seat_goes
    passing_on_closes_the_pen_first everybody_concerned_is_locked_at_once
    a_goodbye_meets_the_work_of_that_person
}
