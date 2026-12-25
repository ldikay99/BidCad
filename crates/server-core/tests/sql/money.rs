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
    let states = ["open", "paid", "applied", "failed", "cancelled", "disputed", "given_back"];
    let goes: &[(&str, &[&str])] = &[
        ("open", &["paid", "failed", "cancelled"]),
        ("failed", &["open", "paid", "cancelled"]),
        ("cancelled", &[]),
        ("paid", &["applied", "given_back"]),
        ("applied", &["disputed", "given_back"]),
        ("disputed", &["applied", "given_back"]),
        ("given_back", &[]),
    ];
    for &(from, to) in goes {
        w.admin(&format!("update bidcad.payment_orders set state = '{from}', provider_payment = 'p', {SUMS} {ORDER}")).await?;
        for next in states {
            let may = next == from || to.contains(&next);
            same(format!("{from} to {next}"), set(&format!("state = '{next}'")).await, (!may).then(|| NEVER.to_owned()))?;
        }
    }
    for state in ["paid", "applied", "disputed", "given_back"] {
        w.admin(&format!("update bidcad.payment_orders set state = '{state}', given_back_cents = 100, {SUMS} {ORDER}")).await?;
        for other in [
            "purpose = 'seats'",
            "price_id = 'x'",
            "seats = 2",
            "net_cents = 24800, total_cents = 27010",
            "currency = 'EUR'",
            "period_start = period_start - interval '1 day'",
            "period_end = period_end + interval '1 day'",
            "provider_payment = 'q'",
            "created_at = now() + interval '1 day'",
            "id = test.id('x')",
            "tax_cents = 0, total_cents = 24900",
            "tax_cents = null, total_cents = null, given_back_cents = 100",
            "given_back_cents = 99",
        ] {
            same(format!("{state}: {other}"), set(other).await, Some(NEVER.to_owned()))?;
        }
        same(format!("{state}: more given back"), set("given_back_cents = 200").await, None)?;
    }
    // Tax that the provider says only afterwards is taken, once.
    w.admin(&format!("update bidcad.payment_orders set state = 'paid', given_back_cents = 0, tax_cents = null, total_cents = null {ORDER}")).await?;
    same("tax said later", set(SUMS).await, None)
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
tests! { the_sums_of_an_order_fit a_paid_order_is_not_rewritten a_period_is_paid_once blocked_is_lifted_by_nobody }
