//! One place at a time, and what the end of a session takes with it (ADR-0009 §2).

use crate::world::*;

const END: &str = "select ended::text from bidcad.end_session(test.id('session mia'), ";

/// Ends Mia's session for a reason, in a transaction of its own.
async fn end(w: &World, reason: &str) -> Result<bool, String> {
    let mut db = w.auth(asks("", "")).await;
    let ended = words(&mut db, &format!("{END}'{reason}')")).await.map_err(say)?;
    db.commit().await.map_err(say)?;
    Ok(ended == ["true"])
}

/// Seconds the pen and the upload of Mia have left; `None` when nothing is taken any more.
async fn left(w: &World) -> (Option<i32>, Option<i32>) {
    (
        w.truth(
            "select case when state = 'closing' and closes_at > clock_timestamp() then extract(epoch from closes_at - clock_timestamp())::int \
                 when state = 'open' then 999999 end from bidcad.drawing_leases where drawing_id = test.id('plan mia')",
        )
        .await,
        w.truth(
            "select case when state = 'open' and finish_by > clock_timestamp() then extract(epoch from finish_by - clock_timestamp())::int end \
                 from bidcad.uploads where id = test.id('upload plan mia')",
        )
        .await,
    )
}

/// Another place took over, somebody left, 12 hours went by: seconds for what is on its way, and nothing else.
pub async fn an_end_takes_everything_pending(w: &World) -> Found {
    for reason in ["taken_over", "logged_out", "idle", "seat_taken", "role_changed", "left"] {
        w.admin(&revive()).await?;
        same(reason, end(w, reason).await?, true)?;
        let (pen, upload) = left(w).await;
        if !pen.is_some_and(|s| s <= 5) || !upload.is_some_and(|s| (300..=600).contains(&s)) {
            return Err(format!("{reason}: pen {pen:?} s, upload {upload:?} s"));
        }
        nothing_else_stays(w, reason).await?;
    }
    Ok(())
}

/// Whoever sits there may be a thief: not one second.
pub async fn an_end_for_safety_leaves_no_seconds(w: &World) -> Found {
    for reason in ["recovered", "not_me", "two_copies", "by_us"] {
        w.admin(&revive()).await?;
        same(reason, end(w, reason).await?, true)?;
        same(format!("{reason}: time left"), left(w).await, (None, None))?;
        same(reason, w.truth::<String>("select state from bidcad.uploads where id = test.id('upload plan mia')").await, "refused".into())?;
        nothing_else_stays(w, reason).await?;
    }
    // Also when the place had been closed a moment ago for a harmless reason.
    w.admin(&revive()).await?;
    end(w, "taken_over").await?;
    same("ended before", end(w, "recovered").await?, false)?;
    same("time left", left(w).await, (None, None))?;
    same(
        "the first reason stays",
        w.truth::<String>("select end_reason from bidcad.sessions where id = test.id('session mia')").await,
        "taken_over".into(),
    )
}

async fn nothing_else_stays(w: &World, reason: &str) -> Found {
    same(
        format!("{reason}: active AI"),
        w.truth::<i64>("select count(*) from bidcad.ai_connections where active_session = test.id('session mia')").await,
        0,
    )?;
    same(
        format!("{reason}: sign-in of an AI"),
        w.truth::<i64>(
            "select count(*) from bidcad.oauth_requests where session_id = test.id('session mia') and used_at is null and expires_at > now()",
        )
        .await,
        0,
    )?;
    same(format!("{reason}: other places"), w.truth::<i64>("select count(*) from bidcad.sessions where ended_at is null").await, 12)?;
    same(format!("{reason}: other pens"), w.truth::<i64>("select count(*) from bidcad.drawing_leases where state = 'open'").await, 3)?;
    same(
        format!("{reason}: other uploads"),
        w.truth::<i64>("select count(*) from bidcad.uploads where state = 'open' and finish_by > now() + interval '30 minutes'").await,
        3,
    )
}

/// Mia's place as `world.sql` made it.
fn revive() -> String {
    "update bidcad.sessions set ended_at = null, end_reason = null where id = test.id('session mia');
     update bidcad.drawing_leases set state = 'open', closes_at = null where drawing_id = test.id('plan mia');
     update bidcad.uploads set state = 'open', finish_by = now() + interval '1 hour' where id = test.id('upload plan mia');
     update bidcad.ai_connections set active_session = test.id('session mia') where id = test.id('ai mia');
     update bidcad.oauth_requests set expires_at = now() + interval '1 minute' where id = test.id('sign-in mia')"
        .to_owned()
}

/// A second end does nothing: neither another reason nor more time.
pub async fn a_session_ends_once(w: &World) -> Found {
    end(w, "logged_out").await?;
    let state = "select concat_ws(' ', s.ended_at, s.end_reason, l.closes_at, u.finish_by) from bidcad.sessions s, bidcad.drawing_leases l, bidcad.uploads u \
                 where s.id = test.id('session mia') and l.session_id = s.id and u.session_id = s.id";
    let before: String = w.truth(state).await;
    same("again", end(w, "taken_over").await?, false)?;
    same("state", w.truth::<String>(state).await, before)?;
    let mut db = w.auth(asks("", "")).await;
    same(
        "a session nobody has",
        words(&mut db, "select ended::text from bidcad.end_session(test.id('nobody'), 'idle')").await.map_err(say)?,
        vec!["false".into()],
    )?;
    let bad = refused(words(&mut db, "select ended::text from bidcad.end_session(test.id('session ron'), 'because')").await);
    same("an unknown reason", bad, Some("23514".to_owned()))
}

/// Ten confirm at the same moment, each having been shown the same place: one is in, nine are asked again.
pub async fn ten_logins_one_live(w: &World) -> Found {
    let mut tasks = Vec::new();
    for n in 0..10 {
        let pool = w.db.auth.clone();
        tasks.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.map_err(say)?;
            touch(&mut tx, "select 1 from bidcad.accounts where id = test.id('paul') for no key update").await.map_err(say)?;
            let live = words(&mut tx, "select (id = test.id('session paul'))::text from bidcad.sessions where account_id = test.id('paul') and ended_at is null").await.map_err(say)?;
            if live != ["true"] {
                return Ok::<bool, String>(false);
            }
            touch(&mut tx, "select bidcad.end_session(test.id('session paul'), 'taken_over')").await.map_err(say)?;
            touch(&mut tx, &format!("insert into bidcad.sessions (account_id, cookie_hash, public_key, chain_hash) values (test.id('paul'), test.hash('c{n}'), test.hash('k{n}'), test.hash('n{n}'))"))
                .await
                .map_err(say)?;
            tx.commit().await.map_err(say)?;
            Ok(true)
        }));
    }
    let mut inside = 0;
    for task in tasks {
        inside += i32::from(task.await.map_err(say)??);
    }
    same("got in", inside, 1)?;
    same("live", w.truth::<i64>("select count(*) from bidcad.sessions where account_id = test.id('paul') and ended_at is null").await, 1)
}

/// The index alone, without the lock of the account: the second waits for the first and then fails.
pub async fn two_live_sessions_are_impossible(w: &World) -> Found {
    w.admin("update bidcad.sessions set ended_at = now(), end_reason = 'logged_out' where account_id = test.id('paul')").await?;
    let insert = |n: i32| {
        format!(
            "insert into bidcad.sessions (account_id, cookie_hash, public_key, chain_hash) values (test.id('paul'), test.hash('c{n}'), test.hash('k{n}'), test.hash('n{n}'))"
        )
    };
    let mut first = w.auth(asks("", "")).await;
    touch(&mut first, &insert(1)).await.map_err(say)?;
    let second = At::once(w.auth(asks("", "")).await, insert(2)).await;
    second.waits(w).await?;
    first.commit().await.map_err(say)?;
    same("the second", refused(second.end().await), Some(NOT_UNIQUE.to_owned()))
}

/// One upload may still finish after the end of its session (§2.3), not two.
pub async fn one_last_upload_and_not_two(w: &World) -> Found {
    let late = |n: i32| {
        format!(
            "insert into bidcad.uploads (tenant_id, drawing_id, account_id, session_id, at_seq, named, ticket_hash, finish_by, state, late) \
                 values (test.id('studio'), test.id('plan mia'), test.id('mia'), test.id('session mia'), 5, '{{}}', test.hash('late {n}'), now(), 'finished', true)"
        )
    };
    w.admin(&late(1)).await?;
    if w.admin(&late(2)).await.is_ok() {
        return Err("two uploads finished after the end".into());
    }
    Ok(())
}

/// "Go on" and "Allow" are pressed while the session ends, or after it.
pub async fn nothing_is_allowed_in_an_ended_session(w: &World) -> Found {
    let go_on = "update bidcad.ai_connections set active_session = test.id('session mia') where id = test.id('ai mia') returning 'on'";
    let allow = "update bidcad.oauth_requests set account_id = test.id('mia'), session_id = test.id('session mia'), epoch = 0, code_hash = test.hash('new code') \
                 where id = test.id('new sign-in') returning 'allowed'";
    w.admin(
        "insert into bidcad.oauth_requests (id, client_id, redirect_uri, challenge, resource, expires_at) \
             values (test.id('new sign-in'), 'https://ai.example.test/client', 'https://ai.example.test/back', repeat('c', 43), 'https://bidcad.example.test/mcp', now() + interval '1 minute')",
    )
    .await?;
    for (what, press) in [("go on", go_on), ("allow", allow)] {
        // Not active yet, so that the end of the session has nothing of it to lock.
        w.admin("update bidcad.ai_connections set active_session = null; update bidcad.sessions set ended_at = null, end_reason = null where id = test.id('session mia')")
            .await?;
        // Alive: it works.
        same(what, words(&mut *w.auth(asks("mia", "")).await, press).await.map_err(say)?.len(), 1)?;
        // At the same moment, and without the lock of the caller: the guard alone has to see it.
        let mut ending = w.auth(asks("mia", "")).await;
        touch(&mut ending, "select bidcad.end_session(test.id('session mia'), 'not_me')").await.map_err(say)?;
        let pressed = At::once(w.auth(asks("mia", "")).await, press.to_owned()).await;
        pressed.waits(w).await?;
        ending.commit().await.map_err(say)?;
        same(format!("{what} while the session ends"), refused(pressed.end().await), Some(NO_RIGHT.to_owned()))?;
        same(format!("{what} after its end"), refused(touch(&mut *w.auth(asks("mia", "")).await, press).await), Some(NO_RIGHT.to_owned()))?;
    }
    Ok(())
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! {
    an_end_takes_everything_pending an_end_for_safety_leaves_no_seconds a_session_ends_once ten_logins_one_live
    two_live_sessions_are_impossible one_last_upload_and_not_two nothing_is_allowed_in_an_ended_session
}
