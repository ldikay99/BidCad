//! The three files of values that can change (ADR-0009 §0): who may do what, the prices, the history.
//!
//! They are read strictly: an unknown field, an empty value or one outside its sensible range is an error, and the
//! server refuses to start with it. A slip of the finger in the number of steps would delete history for good.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sqlx::PgConnection;

/// `permissions.json`, as built into the program.
pub const PERMISSIONS: &str = include_str!("../permissions.json");
/// `prices.json`, as built into the program.
pub const PRICES: &str = include_str!("../prices.json");
/// `history.json`, as built into the program. The packer in the browser reads the same file.
pub const HISTORY: &str = include_str!("../history.json");

#[derive(Debug, thiserror::Error)]
pub enum ValuesError {
    #[error("{file}: {source}")]
    Unreadable { file: &'static str, source: serde_json::Error },
    /// Everything that is wrong, at once.
    #[error("{file}: {}", problems.join("; "))]
    Refused { file: &'static str, problems: Vec<String> },
}

fn read<'a, T: Deserialize<'a>>(file: &'static str, text: &'a str) -> Result<T, ValuesError> {
    serde_json::from_str(text).map_err(|source| ValuesError::Unreadable { file, source })
}

fn refuse<T>(file: &'static str, value: T, problems: Vec<String>) -> Result<T, ValuesError> {
    if problems.is_empty() { Ok(value) } else { Err(ValuesError::Refused { file, problems }) }
}

/// A map in which every name stands once. JSON itself would take the last one and say nothing.
fn once_each<'de, D: Deserializer<'de>, T: Deserialize<'de>>(from: D) -> Result<BTreeMap<String, T>, D::Error> {
    struct Names<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Names<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a map in which every name stands once")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut all = BTreeMap::new();
            while let Some((name, value)) = map.next_entry::<String, T>()? {
                if all.contains_key(&name) {
                    return Err(de::Error::custom(format_args!("{name} stands there twice")));
                }
                all.insert(name, value);
            }
            Ok(all)
        }
    }
    from.deserialize_map(Names(PhantomData))
}

// ---------------------------------------------------------------- permissions

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Active,
    PaymentFailed,
    ReadOnly,
    Disputed,
    /// We ended it: looking and downloading are left.
    Blocked,
}

/// How a person stands to a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Holder,
    Owner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Look,
    Download,
    Edit,
    Use,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Administrator,
    Member,
}

macro_rules! words {
    ($kind:ty { $($variant:ident => $word:literal),+ $(,)? }) => {
        impl $kind {
            /// The word in the files and in the database.
            pub fn word(self) -> &'static str {
                match self { $(Self::$variant => $word),+ }
            }
        }
    };
}
words!(Status { Pending => "pending", Active => "active", PaymentFailed => "payment_failed", ReadOnly => "read_only", Disputed => "disputed", Blocked => "blocked" });
words!(Relation { Holder => "holder", Owner => "owner" });
words!(Action { Look => "look", Download => "download", Edit => "edit", Use => "use" });
words!(Role { Owner => "owner", Administrator => "administrator", Member => "member" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Any {
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Seat {
    Exactly(bool),
    Any(#[allow(dead_code, reason = "only its presence counts")] Any),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    status: Vec<Status>,
    who: Relation,
    seat: Seat,
    may: Vec<Action>,
}

/// Who may start an operation that has to do with neither a drawing nor a role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Person {
    #[serde(rename = "anyone")]
    Anyone,
    #[serde(rename = "logged in")]
    LoggedIn,
    /// Belongs to the workspace, also without a seat.
    #[serde(rename = "member")]
    Member,
    /// Holds the ticket of an upload, also in the minutes after the end of its session (ADR-0009 §2.3).
    #[serde(rename = "ticket")]
    Ticket,
}

/// A further proof (ADR-0009 §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Extra {
    /// A signature over this very request.
    #[serde(rename = "key")]
    Key,
    #[serde(rename = "password")]
    Password,
    #[serde(rename = "password or key")]
    PasswordOrKey,
    /// A browser that is not new.
    #[serde(rename = "usual browser")]
    UsualBrowser,
}

/// What one operation, message of the socket or call of an AI needs.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub drawing: Option<Action>,
    pub role: Option<Vec<Role>>,
    pub person: Option<Person>,
    #[serde(default)]
    pub pen: bool,
    #[serde(default)]
    pub extra: Vec<Extra>,
    /// Runs under a key of the person's action (R-88).
    #[serde(default)]
    pub once: bool,
    /// It changes something and needs no such key, for this reason.
    pub not_once: Option<String>,
    /// The tables it touches.
    pub tables: Vec<String>,
    /// What each role reads, where the roles differ.
    pub fields: Option<BTreeMap<Role, Vec<String>>>,
    pub note: Option<String>,
}

/// One row of the table `drawing_rights`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DrawingRight {
    pub status: Status,
    pub relation: Relation,
    pub seat: bool,
    pub action: Action,
}

#[derive(Debug, Clone)]
pub struct Permissions {
    /// Who is in no row gets nothing.
    pub drawings: BTreeSet<DrawingRight>,
    pub operations: BTreeMap<String, Operation>,
}

impl Permissions {
    pub fn parse(text: &str) -> Result<Self, ValuesError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            drawings: Vec<Line>,
            #[serde(deserialize_with = "once_each")]
            operations: BTreeMap<String, Operation>,
        }
        let file: File = read("permissions.json", text)?;
        let mut problems = Vec::new();
        let mut drawings = BTreeSet::new();
        for line in &file.drawings {
            let seats: &[bool] = match line.seat {
                Seat::Exactly(true) => &[true],
                Seat::Exactly(false) => &[false],
                Seat::Any(_) => &[false, true],
            };
            for (&status, &seat, &action) in line.status.iter().flat_map(|s| seats.iter().flat_map(move |p| line.may.iter().map(move |a| (s, p, a))))
            {
                if !drawings.insert(DrawingRight { status, relation: line.who, seat, action }) {
                    problems.push(format!("said twice: {} {} {seat} {}", status.word(), line.who.word(), action.word()));
                }
            }
        }
        for (name, op) in &file.operations {
            if [op.drawing.is_some(), op.role.is_some(), op.person.is_some()].iter().filter(|given| **given).count() != 1 {
                problems.push(format!("{name}: exactly one of drawing, role and person says who"));
            }
            if op.role.as_ref().is_some_and(Vec::is_empty) {
                problems.push(format!("{name}: nobody has this role"));
            }
            if op.once && op.not_once.is_some() {
                problems.push(format!("{name}: once and not_once"));
            }
        }
        refuse("permissions.json", Self { drawings, operations: file.operations }, problems)
    }
}

/// The rows by which the table `drawing_rights` differs from the file, as words. The server refuses to start with any.
pub async fn rights_that_differ(db: &mut PgConnection, permissions: &Permissions) -> Result<Vec<String>, sqlx::Error> {
    let rows = sqlx::query!("select status, relation, seat, action from bidcad.drawing_rights").fetch_all(db).await?;
    let table: BTreeSet<_> = rows.into_iter().map(|r| (r.status, r.relation, r.seat, r.action)).collect();
    let file: BTreeSet<_> =
        permissions.drawings.iter().map(|r| (r.status.word().to_owned(), r.relation.word().to_owned(), r.seat, r.action.word().to_owned())).collect();
    let say =
        |(status, relation, seat, action): &(String, String, bool, String), place| format!("{status} {relation} {seat} {action}: only in {place}");
    Ok(file.difference(&table).map(|r| say(r, "the file")).chain(table.difference(&file).map(|r| say(r, "the database"))).collect())
}

// ---------------------------------------------------------------- prices

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Month,
    Quarter,
    Year,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    /// Never used again, so that a subscription keeps the price it was bought with.
    pub id: String,
    pub period: Period,
    /// For one person, without tax.
    pub cents: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prices {
    pub currency: String,
    /// The last entry of a period is the one that is sold.
    pub prices: Vec<Price>,
}

impl Prices {
    pub fn parse(text: &str) -> Result<Self, ValuesError> {
        let prices: Self = read("prices.json", text)?;
        let mut problems = Vec::new();
        if prices.currency != "USD" {
            problems.push("the currency is USD (R-71)".to_owned());
        }
        let mut ids = BTreeSet::new();
        for price in &prices.prices {
            if price.id.is_empty() || price.id.len() > 64 || !ids.insert(price.id.as_str()) {
                problems.push(format!("the id \"{}\" is empty, too long or used twice", price.id));
            }
            // From a dollar to 100,000 dollars: a slip by two digits is refused.
            if !(100..=10_000_000).contains(&price.cents) {
                problems.push(format!("{}: {} cents is no price", price.id, price.cents));
            }
        }
        for period in [Period::Month, Period::Quarter, Period::Year] {
            if !prices.prices.iter().any(|p| p.period == period) {
                problems.push(format!("no price for {period:?}"));
            }
        }
        refuse("prices.json", prices, problems)
    }
}

// ---------------------------------------------------------------- history

/// How the history is kept (ADR-0009 §3.6). It exists only when every value is there and within its range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    pub steps_kept: i64,
    pub mark_every_steps: i64,
    pub rows_mib_per_drawing: i64,
    pub rows_mib_per_account: i64,
    pub support_every_marks: i64,
    pub whole_every_supports: i64,
    pub whole_above_percent: i64,
    pub whole_only_above_mb: i64,
    pub zstd_level: i64,
}

impl History {
    /// An empty value (`null`) is still being measured. It is refused and never guessed.
    pub fn parse(text: &str) -> Result<Self, ValuesError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            steps_kept: Option<i64>,
            mark_every_steps: Option<i64>,
            rows_mib_per_drawing: Option<i64>,
            rows_mib_per_account: Option<i64>,
            support_every_marks: Option<i64>,
            whole_every_supports: Option<i64>,
            whole_above_percent: Option<i64>,
            whole_only_above_mb: Option<i64>,
            zstd_level: Option<i64>,
        }
        let file: File = read("history.json", text)?;
        let mut problems = Vec::new();
        let mut take = |name: &str, value: Option<i64>, from: i64, to: i64| match value {
            None => {
                problems.push(format!("{name} is empty: not measured yet"));
                0
            }
            Some(v) if !(from..=to).contains(&v) => {
                problems.push(format!("{name} is {v}, and must be {from} to {to}"));
                0
            }
            Some(v) => v,
        };
        let history = Self {
            // The two values of the owner: never fewer steps, and never a wider distance of what stays for good.
            steps_kept: take("steps_kept", file.steps_kept, 1000, 100_000),
            mark_every_steps: take("mark_every_steps", file.mark_every_steps, 20, 200),
            rows_mib_per_drawing: take("rows_mib_per_drawing", file.rows_mib_per_drawing, 1, 64),
            rows_mib_per_account: take("rows_mib_per_account", file.rows_mib_per_account, 1, 1024),
            support_every_marks: take("support_every_marks", file.support_every_marks, 1, 1000),
            whole_every_supports: take("whole_every_supports", file.whole_every_supports, 1, 1000),
            whole_above_percent: take("whole_above_percent", file.whole_above_percent, 1, 100),
            // The job that joins a difference has 300 MB of memory (ADR-0009 §8.6).
            whole_only_above_mb: take("whole_only_above_mb", file.whole_only_above_mb, 1, 100),
            zstd_level: take("zstd_level", file.zstd_level, 1, 22),
        };
        if history.rows_mib_per_account < history.rows_mib_per_drawing {
            problems.push("rows_mib_per_account is below rows_mib_per_drawing".to_owned());
        }
        refuse("history.json", history, problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prices_are_the_ones_of_the_owner() {
        let prices = Prices::parse(PRICES).expect("prices.json");
        let sold: Vec<_> = prices.prices.iter().map(|p| (p.id.as_str(), p.period, p.cents)).collect();
        assert_eq!(sold, [("2026-month", Period::Month, 24_900), ("2026-quarter", Period::Quarter, 69_000), ("2026-year", Period::Year, 249_000)]);
    }

    #[test]
    fn a_wrong_price_file_is_refused() {
        for (from, to) in [
            ("24900", "2"),
            ("USD", "EUR"),
            ("2026-quarter", "2026-month"),
            ("\"year\"", "\"month\""),
            ("\"cents\": 24900", "\"cents\": 24900, \"trial\": 1"),
        ] {
            let changed = PRICES.replacen(from, to, 1);
            assert_ne!(changed, PRICES);
            assert!(Prices::parse(&changed).is_err(), "{from} -> {to}");
        }
    }

    /// A value that is still being measured is `null`. The server cannot start with it and says which one it is.
    #[test]
    fn values_not_measured_yet_are_refused_by_name() {
        let changed = HISTORY.replace("\"zstd_level\": 9", "\"zstd_level\": null").replace("\"steps_kept\": 1000", "\"steps_kept\": null");
        let said = History::parse(&changed).expect_err("two values are missing").to_string();
        assert!(said.contains("steps_kept is empty") && said.contains("zstd_level is empty"), "{said}");
        assert_eq!(said.matches("not measured yet").count(), 2, "{said}");
    }

    /// The first two are the owner's, the others were measured (P15.23a).
    #[test]
    fn the_history_file_is_whole() {
        let h = History::parse(HISTORY).expect("history.json");
        assert_eq!((h.steps_kept, h.mark_every_steps), (1000, 200));
        assert_eq!((h.zstd_level, h.support_every_marks, h.whole_every_supports), (9, 5, 10));
        assert_eq!((h.rows_mib_per_drawing, h.rows_mib_per_account), (4, 8));
    }

    #[test]
    fn a_slip_of_the_finger_never_deletes_history() {
        for (from, to) in [
            ("1000", "100"),
            ("200", "2000"),
            ("\"rows_mib_per_drawing\": 4", "\"rows_mib_per_drawing\": 0"),
            ("\"rows_mib_per_account\": 8", "\"rows_mib_per_account\": 2"),
            ("\"whole_above_percent\": 50", "\"whole_above_percent\": 101"),
            ("1000", "1000.5"),
            ("steps_kept", "step_kept"),
        ] {
            let changed = HISTORY.replacen(from, to, 1);
            assert_ne!(changed, HISTORY);
            assert!(History::parse(&changed).is_err(), "{from} -> {to}");
        }
    }

    #[test]
    fn every_operation_says_who_and_how_it_happens_once() {
        let p = Permissions::parse(PERMISSIONS).expect("permissions.json");
        assert!(p.operations.len() > 60);
        for name in ["drawings.append", "versions.content", "ai.allow", "people.invite", "people.role"] {
            assert!(p.operations.contains_key(name), "{name} is in ADR-0009 §4.4");
        }
        // Stopping has to be as easy as buying (docs/legal/README.md, N2).
        for name in ["subscription.cancel", "subscription.resume"] {
            assert!(p.operations.get(name).is_some_and(|op| op.extra.is_empty() && op.role == Some(vec![Role::Owner])), "{name}");
        }
        for (name, op) in &p.operations {
            // Whatever writes the table of keys runs under one, and the other way round.
            assert_eq!(op.once, op.tables.iter().any(|t| t == "action_keys"), "{name}");
        }
    }

    #[test]
    fn a_wrong_file_of_permissions_is_refused() {
        for (from, to) in [
            ("\"seat\": false", "\"seat\": true"),
            ("\"holder\"", "\"everybody\""),
            ("\"drawing\": \"edit\", \"pen\"", "\"pen\""),
            ("\"person\": \"anyone\"", "\"person\": \"anyone\", \"role\": [\"owner\"]"),
            ("\"once\": true", "\"once\": true, \"not_once\": \"why\""),
            // The same operation twice: the weaker line would win without a word.
            ("\"auth.confirm\":", "\"auth.signup\":"),
        ] {
            let changed = PERMISSIONS.replacen(from, to, 1);
            assert_ne!(changed, PERMISSIONS);
            assert!(Permissions::parse(&changed).is_err(), "{from} -> {to}");
        }
    }
}
