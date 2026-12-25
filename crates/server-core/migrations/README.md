# Migrations of the BidCad database

Schema `bidcad`, PostgreSQL 18. They run as `bidcad_owner`, forward only; one that was merged is never edited.

- `NNNN_name.sql`: tables, indexes, policies, grants.
- `NNNN_<area>_rules.sql`: functions with `security definer`, and nowhere else (ADR-0009 §4.1).

## Locks

All transactions lock in one order (ADR-0009 §3.3):

> action key, company, payment (order, then subscription), account, session, membership, AI connection, sign-in request,
> invitation, seat, pen, upload, drawing

- **The goodbye, a seat taken back, a role, an invitation written or withdrawn, a drawing passed on:**
  `lock_people(everybody concerned)`, then `end_session` if there is one to end, then the change. `lock_people` locks
  accounts, sessions and memberships of these people and of the person who asks (for an invitation there is nobody else:
  `lock_people('{}')`), and gives back who belongs, with which role. It is called once. A transaction that calls it has
  not locked a session before.
  The database refuses the wrong order with 55000: a change without the call, a second call that brings somebody new,
  `end_session` before it, and `end_session` for somebody who was not in it. Ending a session alone, joining and founding
  need no call.
- **Putting seats in:** `lock_order(order)` first, then `lock_people`, then the seats. It gives back how the order stands,
  and everything about the payment of that workspace waits. The other way round is refused with 55000.
- Payment comes that early because a failed payment closes pens and `take_pen` reads it before it gives one.
- `close_pens` before any change of a drawing.
- "Go on" and "Allow" lock the session first (`for share`), then their own row.
- Passing drawings on (P15.5b, P15.10): `lock_people` with the old and the new holder, then the seat of the receiver
  (`for share`; whether they need one is for that function to say), then `close_pens`, then the drawing. A trigger refuses
  a receiver who was not locked or does not belong to the workspace.
- Whoever removes a seat locks its invitations first: they lose their `seat_id` with it.
- **Never `for update` on a row that foreign keys point to. Always `for no key update`.** An insert needs a key lock on
  every row it names, and a save names account, session and drawing.
- `tests/sql/deadlocks.rs` shows each of these rules with the wrong order, too.

## Guards

`0007_guard_rules.sql` says what a row may become, for the roles of the server and for every function of `bidcad_rules`:
memberships, seats, invitations, orders, the period of a workspace, the receiver of a
drawing, `blocked`. A function that needs more changes the guard in a migration of its own and says why.

- Signing up and founding a company: draw the id of the workspace, set `bidcad.tenant` and `bidcad.account`, then insert
  workspace, membership of the owner, subscription, in this order. While no account is set, the actor of `action_keys` is
  a word (never starting like a UUID); the answer is written with the actor under which the key was made.
- Joining: insert the membership. That uses the invitation up; the seat it names can be taken in the same transaction.
- **Nobody asks** (a job, a message of the payment provider, somebody who signs up and has no account yet): the
  transaction says so with `set_config('bidcad.nobody', 'on', true)`, and then the workspace counts as it is. Without an
  account and without that, nothing is seen or changed. With an account it has no effect.
- An address has one open invitation. A newer one withdraws the older, a goodbye withdraws it, and one that is older than
  the last goodbye never counts. So a new one after a goodbye is written in a transaction of its own.
- A workspace begins `pending`, without seats and period. It becomes `active`, and gets another period, only with an order
  (`first` or `renewal`, `paid` or `applied`) of exactly this period that is not over; `payment_failed` too, unless it was
  active. So the order is `paid` before the subscription changes.
- A seat is put in only while its order has seats left, and while the workspace has fewer seats than its `paid` and
  `applied` orders of today sum up to. Seats that are there stay when an order ends; taking them is P15.11's.
- An order begins `open`, without a payment, and never comes back to it:

  | From | To |
  |---|---|
  | `open` | `paid`, `failed`, `cancelled`, `expired` |
  | `failed` | `paid`, `cancelled`, `given_back` |
  | `expired` | `paid`, `given_back` |
  | `cancelled` | `given_back` |
  | `paid` | `applied`, `disputed`, `given_back` |
  | `applied` | `disputed`, `given_back` |
  | `disputed` | `applied` (not if all of it went back), `given_back` |
  | `given_back` | `disputed` |

  From the step that pays it on nothing in it changes but state, what was given back, and tax and total if they were not
  said before. `given_back` means all of it; a part that goes back leaves the state as it is. `open`, `paid` and `applied`
  hold their period. A number of a payment, once written, stays in every state: a charge that failed is not written into
  the order, or the next one has no place.
- Row security is forced for the owner of the tables too. A later migration that corrects data begins with
  `set local row_security = off`, so that it fails loudly instead of finding no rows, and stands between
  `alter table … no force row level security` and `alter table … force row level security`.

## Numbers

Each area has its own numbers, so that several people can work side by side:

| Numbers | Area | Task |
|---|---|---|
| 0001-0099 | Frame: all tables, walls, guards, `may`, `end_session`, what closes a pen | P15.2a |
| 0100-0199 | Accounts and mail | P15.3 |
| 0200-0299 | Drawings, pen, records, uploads, history (`*_saving_rules.sql`) | P15.5b |
| 0300-0399 | One place | P15.4 |
| 0400-0499 | Companies (`*_company_rules.sql`) | P15.10 |
| 0500-0599 | Memberships | P15.11 |
| 0600-0699 | Connection of an AI | P15.8 |
| 0700-0799 | Server base | P15.2b |
| 0800-0899 | Deleting, and our own help (`*_deleting_rules.sql`, ADR-0009 §6.1) | P15.20b |

Asked for by the law (`docs/legal/README.md`) and not here, because it is more than a column:

| What | Task |
|---|---|
| Sum of sales for each state (N8), reminders that are due and the alarm for a late one (N4): functions over all workspaces | P15.11 |
| A second charge for an order that is `applied` already has no place in it: a small table for such payments | P15.11 |
| A renewal copies `period_end` of the period before it and never calculates it in UTC: across the change of the clocks the two would overlap or leave a gap | P15.11 |
| A won dispute, or a late payment, whose period was bought again in between: the database answers 23P01, and it is given back in full | P15.11 |
| A payment for a workspace that is `blocked`: the database refuses to lift it, the money goes back | P15.11 |
| The place of a version in words (browser and system) for the list of versions: the role for content does not see the number of a session | P15.5b |
| Deleting after the times of the privacy text (N9), an account or company (N7); only then may a line of `accepted_texts` go | P15.20b |
| `open-for-customer` (N11), which writes the lines of kind `support`, and `affected` with the notices of a leak (N13) | P15.20b |

A file may use what stands in 0001-0099 and in its own area, and nothing of another area: a new database runs the files
by number, one that exists runs them as they arrive. From the first database with customers on, numbers simply go up
from 1000.
