//! Orders, periods and what was given back (ADR-0009 §7, docs/legal/README.md).

use crate::world::*;

const ORDER: &str = "where id = test.id('order rival')";
const SUMS: &str = "tax_cents = 2210, total_cents = 27110";

/// What is given back is never more than was paid, and the total is the sum that was shown.
pub async fn the_sums_of_an_order_fit(w: &World) -> Found {
    for (sql, wrong) in [
        ("update bidcad.payment_orders set tax_cents = 2210", true),
        ("update bidcad.payment_orders set tax_cents = 2210, total_cents = 27000", true),
        ("update bidcad.payment_orders set tax_cents = 2210, total_cents = 27110", false),
        ("update bidcad.payment_orders set given_back_cents = 100", true),
        (
            "update bidcad.payment_orders set state = 'paid', provider_payment = 'p', tax_cents = 2210, total_cents = 27110, given_back_cents = 100",
            false,
        ),
        (
            "update bidcad.payment_orders set state = 'paid', provider_payment = 'p', tax_cents = 2210, total_cents = 27110, given_back_cents = 27111",
            true,
        ),
        ("update bidcad.payment_orders set bill_state = 'NY'", true),
    ] {
        same(sql, refused(touch(&mut *w.auth(asks("rita", "rival")).await, sql).await), wrong.then(|| "23514".to_owned()))?;
    }
    Ok(())
}

/// Once it is paid, an order is a document: only its state goes on, and only forward.
pub async fn a_paid_order_is_not_rewritten(w: &World) -> Found {
    let set =
        async |sql: &str| refused(touch(&mut *w.auth(asks("rita", "rival")).await, &format!("update bidcad.payment_orders set {sql} {ORDER}")).await);
    // Every state and where it may go.
    let states = ["open", "paid", "applied", "failed", "cancelled", "expired", "disputed", "given_back"];
    let goes: &[(&str, &[&str])] = &[
        ("open", &["paid", "failed", "cancelled", "expired"]),
        ("failed", &["paid", "cancelled", "given_back"]),
        ("cancelled", &["given_back"]),
        ("expired", &["paid", "given_back"]), // paid late, or paid late and sent back
        ("paid", &["applied", "disputed", "given_back"]),
        ("applied", &["disputed", "given_back"]),
        ("disputed", &["applied", "given_back"]),
        ("given_back", &["disputed"]),
    ];
    for &(from, to) in goes {
        // Given back is all of it.
        let all = |state: &str| if state == "given_back" { 27110 } else { 0 };
        w.admin(&format!(
            "update bidcad.payment_orders set state = '{from}', provider_payment = 'p', given_back_cents = {}, {SUMS} {ORDER}",
            all(from)
        ))
        .await?;
        for next in states {
            let may = next == from || to.contains(&next);
            same(
                format!("{from} to {next}"),
                set(&format!("state = '{next}', given_back_cents = {}", all(next).max(all(from)))).await,
                (!may).then(|| NEVER.to_owned()),
            )?;
        }
    }
    // What was shown is what is paid: nothing of it changes from the step on that pays it.
    let shown = [
        "purpose = 'seats'",
        "price_id = 'x'",
        "seats = 2",
        "net_cents = 24800, total_cents = 27010",
        "currency = 'EUR'",
        "period_start = period_start - interval '1 day'",
        "period_end = period_end + interval '1 day'",
        "payable_until = payable_until - interval '1 minute'",
        "bill_name = 'x'",
        "bill_street = 'x'",
        "bill_city = 'x'",
        "bill_state = 'CA'",
        "bill_zip = '90001'",
        "bill_country = 'CA'",
        "created_at = now() + interval '1 day'",
        "id = test.id('x')",
        "tax_cents = 0, total_cents = 24900",
    ];
    let address = "bill_name = 'Rita', bill_street = 'Main 1', bill_city = 'Albany', bill_state = 'NY', bill_zip = '12201', bill_country = 'US'";
    for from in ["open", "failed", "expired"] {
        w.admin(&format!(
            "update bidcad.payment_orders set state = '{from}', provider_payment = null, given_back_cents = 0, {address}, {SUMS} {ORDER}"
        ))
        .await?;
        for other in shown {
            same(
                format!("{from}, paid with {other}"),
                set(&format!("state = 'paid', provider_payment = 'p', {other}")).await,
                Some(NEVER.to_owned()),
            )?;
        }
        same(format!("{from}, paid"), set("state = 'paid', provider_payment = 'p'").await, None)?;
    }
    // Before that it may.
    w.admin(&format!("update bidcad.payment_orders set state = 'open' {ORDER}")).await?;
    same("an open one", set("seats = 2, net_cents = 49800, total_cents = 52010").await, None)?;
    // A second charge that went back leaves its trace with its number, or none.
    for from in ["failed", "cancelled", "expired"] {
        w.admin(&format!("update bidcad.payment_orders set state = '{from}', provider_payment = null {ORDER}")).await?;
        same(format!("{from}, back without a number"), set("state = 'given_back', given_back_cents = 27110").await, Some(NEVER.to_owned()))?;
        same(format!("{from}, back"), set("state = 'given_back', given_back_cents = 27110, provider_payment = 'p2'").await, None)?;
    }
    // The number of a charge is neither erased nor replaced, also where nothing was paid.
    for state in ["open", "failed", "cancelled", "expired"] {
        w.admin(&format!("update bidcad.payment_orders set state = '{state}', provider_payment = 'p' {ORDER}")).await?;
        for other in ["provider_payment = 'q'", "provider_payment = null"] {
            same(format!("{state}: {other}"), set(other).await, Some(NEVER.to_owned()))?;
        }
    }
    // Given back is all of it. A part of it leaves the order as it is.
    w.admin(&format!("update bidcad.payment_orders set state = 'applied' {ORDER}")).await?;
    same("a part went back", set("given_back_cents = 100").await, None)?;
    same("a part, and given back", set("state = 'given_back', given_back_cents = 100").await, Some(NEVER.to_owned()))?;
    for state in ["paid", "applied", "disputed", "given_back"] {
        let back = if state == "given_back" { 27110 } else { 100 };
        w.admin(&format!("update bidcad.payment_orders set state = '{state}', provider_payment = 'p', given_back_cents = {back}, {SUMS} {ORDER}"))
            .await?;
        for other in shown.into_iter().chain([
            "provider_payment = 'q'",
            "provider_payment = null",
            "tax_cents = null, total_cents = null, given_back_cents = 100",
            "given_back_cents = 99",
        ]) {
            same(format!("{state}: {other}"), set(other).await, Some(NEVER.to_owned()))?;
        }
        if state != "given_back" {
            same(format!("{state}: more given back"), set("given_back_cents = 200").await, None)?;
        }
    }
    // What went back in full was not kept, whoever wins a dispute about it.
    w.admin(&format!("update bidcad.payment_orders set state = 'disputed', given_back_cents = 27110 {ORDER}")).await?;
    same("a won dispute about nothing", set("state = 'applied'").await, Some(NEVER.to_owned()))?;
    // Tax that the provider says only afterwards is taken, once.
    w.admin(&format!("update bidcad.payment_orders set state = 'paid', given_back_cents = 0, tax_cents = null, total_cents = null {ORDER}")).await?;
    same("tax said later", set(SUMS).await, None)
}

/// An order begins open, without a payment. One that was put in as paid would never have been shown to anybody.
pub async fn an_order_begins_open(w: &World) -> Found {
    let order = |columns: &str, values: &str| {
        format!(
            "insert into bidcad.payment_orders (tenant_id, purpose, price_id, seats, net_cents, currency, period_start, period_end, payable_until{columns}) \
             values (test.id('rival'), 'seats', '2026-month', 1, 24900, 'USD', now(), now() + interval '1 month', now() + interval '1 hour'{values})"
        )
    };
    w.admin(&format!("update bidcad.payment_orders set state = 'applied', provider_payment = 'p' {ORDER}")).await?;
    for (columns, values, wrong) in [
        ("", "", None),
        (", state, provider_payment", ", 'applied', 'q'", Some(NEVER)),
        (", state, provider_payment", ", 'paid', 'q'", Some(NEVER)),
        (", state", ", 'failed'", Some(NEVER)),
        (", provider_payment", ", 'q'", Some(NEVER)),
    ] {
        let sql = order(columns, values);
        same(&sql, refused(touch(&mut *w.auth(asks("rita", "rival")).await, &sql).await), wrong.map(str::to_owned))?;
    }
    // A payment stands in one order.
    let twice = format!("{}; update bidcad.payment_orders set state = 'paid', provider_payment = 'p' where state = 'open'", order("", ""));
    same("a payment in two orders", refused(touch(&mut *w.auth(asks("rita", "rival")).await, &twice).await), Some(NOT_UNIQUE.to_owned()))
}

/// An order gives as many seats as it was paid for, however they are put in.
pub async fn an_order_gives_the_seats_it_paid_for(w: &World) -> Found {
    // Three seats were bought before, for the same time. Two of them are there, so the workspace has room for three more.
    w.admin(&format!(
        "update bidcad.payment_orders set state = 'applied', provider_payment = 'p', seats = 2 {ORDER};
         insert into bidcad.payment_orders (id, tenant_id, purpose, price_id, seats, net_cents, currency, period_start, period_end, payable_until, state, provider_payment)
           values (test.id('before'), test.id('rival'), 'seats', 'x', 3, 1, 'USD', now(), now() + interval '1 month', now(), 'applied', 'before')"
    ))
    .await?;
    let seats = |n: i32| {
        format!(
            "{}; {}; insert into bidcad.seats (tenant_id, order_id) select test.id('rival'), test.id('order rival') from generate_series(1, {n}) returning 'in'",
            lock_order("order rival"),
            lock(&[])
        )
    };
    let never = || Some(NEVER.to_owned());
    for (sql, want) in [(seats(2), None), (seats(3), never()), (format!("{}; {}", seats(1), seats(2)), never())] {
        same(&sql, refused(touch(&mut *w.auth(asks("rita", "rival")).await, &sql).await), want)?;
    }
    // The order comes first, or this stands against a message of the provider.
    let forgotten = Some(FORGOTTEN.to_owned());
    let puts = "insert into bidcad.seats (tenant_id, order_id) values (test.id('rival'), test.id('order rival'))";
    for sql in [
        format!("{}; {puts}", lock(&[])),
        format!("{}; {}; {puts}", lock_order("before"), lock(&[])),
        format!("{}; {}; {puts}", lock(&[]), lock_order("order rival")),
    ] {
        same(&sql, refused(touch(&mut *w.auth(asks("rita", "rival")).await, &sql).await), forgotten.clone())?;
    }
    same("not the owner", refused(touch(&mut *w.auth(asks("ron", "rival")).await, &lock_order("order rival")).await), Some(NO_RIGHT.to_owned()))?;
    let state = "select bidcad.lock_order(test.id('order rival'))";
    same("how it stands", words(&mut *w.auth(asks("rita", "rival")).await, state).await.map_err(say)?, vec!["applied".into()])?;
    // Not more in the whole workspace than is paid for today: not after a dispute, and not from a period that is over or
    // has not begun. The seats that are there stay.
    for not_today in [
        "state = 'disputed'",
        "period_start = now() - interval '2 days', payable_until = now() - interval '1 day', period_end = now() - interval '1 hour'",
        "period_start = now() + interval '1 day'",
    ] {
        w.admin(&format!("update bidcad.payment_orders set {not_today} where id = test.id('before')")).await?;
        same(format!("the seats before: {not_today}"), refused(touch(&mut *w.auth(asks("rita", "rival")).await, &seats(1)).await), never())?;
        let moves = "update bidcad.seats set account_id = null where id = test.id('seat rival ron')";
        same(moves, touch(&mut *w.people(asks("rita", "rival")).await, moves).await.map_err(say)?, 1)?;
        w.admin("update bidcad.payment_orders set state = 'applied', period_start = now(), period_end = now() + interval '1 month' where id = test.id('before')").await?;
    }
    // Two messages of the provider at the same moment.
    let mut first = w.auth(asks("", "rival")).await;
    same("the first", touch(&mut first, &seats(1)).await.map_err(say)?, 1)?;
    let second = At::once(w.auth(asks("", "rival")).await, seats(2)).await;
    second.waits(w).await?;
    first.commit().await.map_err(say)?;
    same("the second", refused(second.end().await), never())?;
    // A seat does not change the order that paid for it.
    let moved = "update bidcad.seats set order_id = null where order_id is not null";
    same(moved, refused(touch(&mut *w.people(asks("rita", "rival")).await, moved).await), Some(NO_RIGHT.to_owned()))
}

/// Two purchases that share a day are one too many, however their periods begin.
pub async fn a_period_is_paid_once(w: &World) -> Found {
    let order = |purpose: &str, from: &str, to: &str| {
        format!(
            "insert into bidcad.payment_orders (tenant_id, purpose, price_id, seats, net_cents, currency, period_start, period_end, payable_until) \
                 values (test.id('rival'), '{purpose}', '2026-month', 1, 24900, 'USD', now() + interval '{from}', now() + interval '{to}', now() + interval '{from}')"
        )
    };
    w.admin(&format!("update bidcad.payment_orders set state = 'applied', provider_payment = 'p' {ORDER}")).await?;
    for (sql, wrong) in [
        (order("renewal", "1 day", "32 days"), true),
        (order("renewal", "10 days", "20 days"), true),
        (order("first", "1 day", "2 months"), true),
        (order("renewal", "1 month", "2 months"), false), // begins where the first one ends
        (order("seats", "1 day", "1 month"), false),      // seats bought in between
    ] {
        same(&sql, refused(touch(&mut *w.auth(asks("rita", "rival")).await, &sql).await), wrong.then(|| "23P01".to_owned()))?;
    }
    // Paid late, or a dispute won, when the period was bought again in between: it goes back. Else it counts.
    for (from, to) in [("expired", "paid"), ("disputed", "applied")] {
        w.admin(&format!("update bidcad.payment_orders set state = '{from}' {ORDER}")).await?;
        let counts = format!("update bidcad.payment_orders set state = '{to}' {ORDER}");
        let again = format!("{}; {counts}", order("first", "1 day", "1 month"));
        same(format!("{from}, the period is free"), refused(touch(&mut *w.auth(asks("rita", "rival")).await, &counts).await), None)?;
        same(
            format!("{from}, the period was bought again"),
            refused(touch(&mut *w.auth(asks("rita", "rival")).await, &again).await),
            Some("23P01".to_owned()),
        )?;
    }
    Ok(())
}

/// A workspace is active for a period that an order paid for, and not because somebody writes it down.
pub async fn active_is_paid_for(w: &World) -> Found {
    let never = || Some(NEVER.to_owned());
    let set = async |sql: &str| {
        let sql = format!("update bidcad.subscriptions set {sql} where tenant_id = test.id('rival')");
        refused(touch(&mut *w.auth(asks("", "rival")).await, &sql).await)
    };
    let period = "(period_start, period_end) = (select period_start, period_end from bidcad.payment_orders where id = test.id('order rival'))";
    let begin = |status: &str| {
        format!("update bidcad.subscriptions set status = '{status}', period_start = null, period_end = null where tenant_id = test.id('rival')")
    };
    let ten_years = "period_start = now(), period_end = now() + interval '10 years'";
    for from in ["pending", "read_only", "disputed"] {
        w.admin(&format!("{}; update bidcad.payment_orders set state = 'open', provider_payment = null, purpose = 'first' {ORDER}", begin(from)))
            .await?;
        for status in ["active", "payment_failed"] {
            same(format!("{from}: {status} alone"), set(&format!("status = '{status}'")).await, never())?;
            same(format!("{from}: {status}, ten years"), set(&format!("status = '{status}', {ten_years}")).await, never())?;
            same(format!("{from}: {status}, not paid"), set(&format!("status = '{status}', {period}")).await, never())?;
        }
        for state in ["paid", "applied"] {
            w.admin(&format!("update bidcad.payment_orders set state = '{state}', provider_payment = 'p' {ORDER}")).await?;
            same(format!("{from}: active, {state}"), set(&format!("status = 'active', {period}")).await, None)?;
            same(format!("{from}: active, a day more"), set(&format!("status = 'active', {ten_years}")).await, never())?;
        }
        w.admin(&format!("update bidcad.payment_orders set purpose = 'seats' {ORDER}")).await?;
        same(format!("{from}: active, seats only"), set(&format!("status = 'active', {period}")).await, never())?;
    }
    // While it is active: the period changes with an order, and a payment that fails needs none.
    w.admin(&format!("{}; update bidcad.payment_orders set purpose = 'renewal' {ORDER}", begin("active"))).await?;
    same("another period", set(ten_years).await, never())?;
    same("the period of the order", set(period).await, None)?;
    same("a payment fails", set("status = 'payment_failed'").await, None)?;
    same("a payment fails, with ten years", set(&format!("status = 'payment_failed', {ten_years}")).await, never())?;
    w.admin(&begin("payment_failed")).await?;
    same("active again, unpaid", set("status = 'active'").await, never())?;
    same("active again", set(&format!("status = 'active', {period}")).await, None)?;
    // An order whose time is over pays for nothing.
    w.admin(&format!("update bidcad.payment_orders set period_start = now() - interval '2 days', payable_until = now() - interval '1 day', period_end = now() - interval '1 hour' {ORDER}")).await?;
    same("a period that is over", set(&format!("status = 'active', {period}")).await, never())?;
    // A new workspace has nothing yet.
    for (columns, values, want) in [
        ("", "", None),
        (", status", ", 'active'", never()),
        (", seats", ", 9", never()),
        (", period_start, period_end", ", now(), now() + interval '10 years'", never()),
    ] {
        let sql = format!(
            "insert into bidcad.tenants (id, kind, name) values (test.id('new firm'), 'company', 'x'); \
             insert into bidcad.memberships (tenant_id, account_id, role) values (test.id('new firm'), test.id('ron'), 'owner'); \
             insert into bidcad.subscriptions (tenant_id{columns}) values (test.id('new firm'){values})"
        );
        same(&sql, refused(touch(&mut *w.auth(asks("ron", "new firm")).await, &sql).await), want)?;
    }
    Ok(())
}

/// What we ended stays ended, for the owner, for a payment and for every function.
pub async fn blocked_is_lifted_by_nobody(w: &World) -> Found {
    // It was paid for, so nothing else stands in the way.
    w.admin(&format!(
        "update bidcad.payment_orders set state = 'applied', provider_payment = 'p' {ORDER};
         update bidcad.subscriptions s set status = 'blocked', period_start = o.period_start, period_end = o.period_end from bidcad.payment_orders o
           where s.tenant_id = test.id('rival') and o.id = test.id('order rival')"
    ))
    .await?;
    let lift = "update bidcad.subscriptions set status = 'active' where tenant_id = test.id('rival')";
    for who in ["rita", ""] {
        same(format!("{who} lifts it"), refused(touch(&mut *w.auth(asks(who, "rival")).await, lift).await), Some(NO_RIGHT.to_owned()))?;
        // Everything else of it goes on: the period, a stopped renewal.
        let other = "update bidcad.subscriptions set cancelled_at = now(), status = 'blocked'";
        same("the rest", touch(&mut *w.auth(asks(who, "rival")).await, other).await.map_err(say)?, 1)?;
    }
    w.admin("grant update (status) on bidcad.subscriptions to bidcad_rules").await?;
    let mut db = w.db.admin.begin().await.map_err(say)?;
    touch(&mut db, "set local role bidcad_rules").await.map_err(say)?;
    same("a function lifts it", refused(touch(&mut db, lift).await), Some(NO_RIGHT.to_owned()))?;
    drop(db);
    w.admin(lift).await
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! {
    the_sums_of_an_order_fit a_paid_order_is_not_rewritten an_order_begins_open an_order_gives_the_seats_it_paid_for a_period_is_paid_once
    active_is_paid_for blocked_is_lifted_by_nobody
}
