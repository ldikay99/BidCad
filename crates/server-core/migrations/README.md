# Migrations of the BidCad database

Schema `bidcad`, PostgreSQL 18. They run as `bidcad_owner`, forward only; one that was merged is never edited.

- `NNNN_name.sql`: tables, indexes, policies, grants.
- `NNNN_<area>_rules.sql`: functions with `security definer`, and nowhere else (ADR-0009 §4.1).

## Locks

All transactions lock in one order (ADR-0009 §3.3):

> action key, company, payment (order, then subscription), account, session, AI connection, sign-in request, membership,
> invitation, seat, pen, upload, drawing

- Payment comes that early because a failed payment closes pens and `take_pen` reads it before it gives one.
- `end_session` before any change of a seat or a membership. `close_pens` before any change of a drawing.
- "Go on" and "Allow" lock the session first (`for share`), then their own row.
- Whoever gives drawings to somebody locks the membership and the seat of the receiver first.
- Whoever removes a seat locks its invitations first: they lose their `seat_id` with it.
- **Never `for update` on a row that foreign keys point to. Always `for no key update`.** An insert needs a key lock on
  every row it names, and a save names account, session and drawing.
- `tests/sql/deadlocks.rs` shows each of these rules with the wrong order, too.

## Guards

`0007_guard_rules.sql` says what a row may become, for the roles of the server and for every function of `bidcad_rules`:
memberships, seats, invitations, paid orders, `blocked`. A function that needs more changes the guard in a migration of
its own and says why.

- Signing up and founding a company: draw the id of the workspace, set `bidcad.tenant` and `bidcad.account`, then insert
  workspace, membership of the owner, subscription, in this order. While no account is set, the actor of `action_keys` is
  a word (never starting like a UUID); the answer is written with the actor under which the key was made.
- Joining: insert the membership. That uses the invitation up; the seat it names can be taken in the same transaction.
- Without an account the workspace counts as it is. That is for jobs and messages of the payment provider, so a request
  of a person always sets the account.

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

Asked for by the law (`docs/legal/README.md`) and not here, because it is more than a column:

| What | Task |
|---|---|
| Sum of sales for each state (N8), reminders that are due and the alarm for a late one (N4): functions over all workspaces | P15.11 |
| Whether an order that is `disputed` or `given_back` frees its period. Today it does, so a won dispute goes back to `applied` only if the period was not bought again | P15.11 |
| A payment for a workspace that is `blocked`: the database refuses to lift it, the money goes back | P15.11 |
| The place of a version in words (browser and system) for the list of versions: the role for content does not see the number of a session | P15.5b |
| Deleting after the times of the privacy text (N9), an account or company (N7); only then may a line of `accepted_texts` go | P15.20b |
| `open-for-customer` (N11), which writes the lines of kind `support`, and `affected` with the notices of a leak (N13) | P15.20b |

A file may use what stands in 0001-0099 and in its own area, and nothing of another area: a new database runs the files
by number, one that exists runs them as they arrive. From the first database with customers on, numbers simply go up
from 1000.
