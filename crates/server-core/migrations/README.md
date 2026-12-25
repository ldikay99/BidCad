# Migrations of the BidCad database

Schema `bidcad`, PostgreSQL 18. They run as `bidcad_owner`, forward only; one that was merged is never edited.

- `NNNN_name.sql`: tables, indexes, policies, grants.
- `NNNN_<area>_rules.sql`: functions with `security definer`, and nowhere else (ADR-0009 §4.1).

Each area has its own numbers, so that several people can work side by side:

| Numbers | Area | Task |
|---|---|---|
| 0001-0099 | Frame: all tables, walls, `may`, `end_session`, what closes a pen | P15.2a |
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
| `apply_order` never lifts the status `blocked` | P15.11 |
| Deleting after the times of the privacy text (N9), an account or company (N7); only then may a line of `accepted_texts` go | P15.20b |
| `open-for-customer` (N11), which writes the lines of kind `support`, and `affected` with the notices of a leak (N13) | P15.20b |

A file may use what stands in 0001-0099 and in its own area, and nothing of another area: a new database runs the files
by number, one that exists runs them as they arrive. From the first database with customers on, numbers simply go up
from 1000.
