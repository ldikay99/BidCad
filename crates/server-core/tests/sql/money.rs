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
        w.admin(&format!("update bidcad.payment_orders set state = '{from}', provider_payment = 'p', {SUMS} {ORDER}")).await?;
        for next in states {
            let may = next == from || to.contains(&next);
            same(format!("{from} to {next}"), set(&format!("state = '{next}'")).await, (!may).then(|| NEVER.to_owned()))?;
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
        w.admin(&format!("update bidcad.payment_orders set state = '{from}', provider_payment = null, {address}, {SUMS} {ORDER}")).await?;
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
    for state in ["paid", "applied", "disputed", "given_back"] {
        w.admin(&format!("update bidcad.payment_orders set state = '{state}', provider_payment = 'p', given_back_cents = 100, {SUMS} {ORDER}"))
            .await?;
        for other in shown.into_iter().chain([
            "provider_payment = 'q'",
            "provider_payment = null",
            "tax_cents = null, total_cents = null, given_back_cents = 100",
            "given_back_cents = 99",
        ]) {
            same(format!("{state}: {other}"), set(other).await, Some(NEVER.to_owned()))?;
        }
        same(format!("{state}: more given back"), set("given_back_cents = 200").await, None)?;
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
    w.admin(&format!("update bidcad.payment_orders set state = 'applied', provider_payment = 'p', seats = 2 {ORDER}")).await?;
    let seats = |n: i32| {
        format!(
            "{}; insert into bidcad.seats (tenant_id, order_id) select test.id('rival'), test.id('order rival') from generate_series(1, {n}) returning 'in'",
            lock(&[])
        )
    };
    let never = || Some(NEVER.to_owned());
    for (sql, want) in [(seats(2), None), (seats(3), never()), (format!("{}; {}", seats(1), seats(2)), never())] {
        same(&sql, refused(touch(&mut *w.auth(asks("rita", "rival")).await, &sql).await), want)?;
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

/// What we ended stays ended, for the owner, for a payment and for every function.
pub async fn blocked_is_lifted_by_nobody(w: &World) -> Found {
    w.admin("update bidcad.subscriptions set status = 'blocked' where tenant_id = test.id('rival')").await?;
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
    same("a function lifts it", refused(touch(&mut db, "update bidcad.subscriptions set status = 'active'").await), Some(NO_RIGHT.to_owned()))?;
    drop(db);
    w.admin(lift).await
}

macro_rules! tests {
    ($($name:ident)+) => { mod tests { use super::*; $(#[tokio::test] async fn $name() { holds(check!(super::$name)).await; })+ } };
}
tests! {
    the_sums_of_an_order_fit a_paid_order_is_not_rewritten an_order_begins_open an_order_gives_the_seats_it_paid_for a_period_is_paid_once
    blocked_is_lifted_by_nobody
}
