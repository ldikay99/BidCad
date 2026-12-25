-- Workspaces, people, seats and payments (ADR-0009 §4.4, §6, §7, §8.1).
-- Every key to a table of a workspace contains the workspace: keys are checked without row security.

create table tenants (
  id            uuid primary key default gen_random_uuid(),
  kind          text not null check (kind in ('person', 'company')),
  name          text not null check (length(name) between 1 and 200),
  -- For our own list of high use. Never a quota (§3.6).
  storage_used  bigint not null default 0,
  created_at    timestamptz not null default now()
);

create table storage_growth (
  account_id  uuid not null references accounts (id) on delete cascade,
  hour        timestamptz not null check (hour = date_trunc('hour', hour, 'UTC')),
  bytes       bigint not null default 0 check (bytes >= 0),
  created_at  timestamptz not null default now(),
  primary key (account_id, hour)
);
create index storage_growth_hour on storage_growth (hour);

create table memberships (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenants (id) on delete restrict,
  account_id  uuid not null references accounts (id) on delete restrict,
  role        text not null check (role in ('owner', 'administrator', 'member')),
  ended_at    timestamptz,
  created_at  timestamptz not null default now(),
  unique (tenant_id, id)
);
create unique index one_membership on memberships (tenant_id, account_id) where ended_at is null;
create unique index one_owner on memberships (tenant_id) where role = 'owner' and ended_at is null;
create index memberships_account on memberships (account_id);

create table payment_orders (
  id                uuid primary key default gen_random_uuid(),
  tenant_id         uuid not null references tenants (id) on delete restrict,
  purpose           text not null check (purpose in ('first', 'seats', 'renewal')),
  price_id          text not null check (length(price_id) between 1 and 64),
  seats             integer not null check (seats > 0),
  -- Without tax, in whole cents. The provider adds the tax.
  net_cents         bigint not null check (net_cents >= 0),
  currency          text not null check (currency ~ '^[A-Z]{3}$'),
  period_start      timestamptz not null,
  period_end        timestamptz not null,
  payable_until     timestamptz not null,
  state             text not null default 'open' check (state in ('open', 'paid', 'applied', 'failed', 'cancelled', 'expired', 'disputed', 'given_back')),
  provider_payment  text check (length(provider_payment) between 1 and 200),
  -- Asked before paying, because the tax depends on it (docs/legal/README.md, N8). Either all of it or nothing.
  bill_name         text check (length(bill_name) between 1 and 200),
  bill_street       text check (length(bill_street) between 1 and 300),
  bill_city         text check (length(bill_city) between 1 and 200),
  bill_state        text check (bill_state ~ '^[A-Z]{2}$'),
  bill_zip          text check (length(bill_zip) between 1 and 20),
  bill_country      text check (bill_country ~ '^[A-Z]{2}$'),
  -- Shown before the button. Empty until the provider has said them.
  tax_cents         bigint check (tax_cents >= 0),
  total_cents       bigint,
  -- Given back so far. It can be a part (N6).
  given_back_cents  bigint not null default 0 check (given_back_cents >= 0),
  created_at        timestamptz not null default now(),
  constraint address_is_whole check (num_nonnulls(bill_name, bill_street, bill_city, bill_state, bill_zip, bill_country) in (0, 6)),
  constraint total_is_the_sum check (num_nonnulls(tax_cents, total_cents) in (0, 2) and (total_cents is null or total_cents = net_cents + tax_cents)),
  constraint not_more_back_than_paid check (given_back_cents = 0
    or (state not in ('open', 'failed', 'cancelled', 'expired') and given_back_cents <= coalesce(total_cents, 0))),
  constraint all_of_it_went_back check (state <> 'given_back' or (total_cents is not null and given_back_cents = total_cents)),
  constraint period_has_length check (period_end > period_start),
  constraint not_payable_past_its_period check (payable_until <= period_end),
  constraint paid_by_a_payment check (state in ('open', 'failed', 'cancelled', 'expired') or provider_payment is not null),
  -- A period is paid once: the first purchase and the renewals of a workspace never overlap. Seats bought in between do.
  -- An order that is disputed or given back holds none.
  constraint one_payment_per_period exclude using gist (tenant_id with =, tstzrange(period_start, period_end) with &&)
    where (purpose in ('first', 'renewal') and state in ('open', 'paid', 'applied')),
  unique (tenant_id, id)
);
create unique index one_order_per_payment on payment_orders (provider_payment) where provider_payment is not null;
-- Two pages with a purchase show the same one.
create unique index one_open_purchase on payment_orders (tenant_id) where purpose in ('first', 'seats') and state = 'open';
create index payment_orders_open on payment_orders (created_at) where state in ('open', 'paid');

-- What somebody agreed to: the proof (docs/legal/README.md, N1). The server adds lines and can neither change nor
-- remove one. It stays 3 years, or 1 year after the end of the membership if that is longer; removing it afterwards is
-- a function of P15.20b. Until then an account with such a line cannot be deleted.
create table accepted_texts (
  id           uuid primary key default gen_random_uuid(),
  account_id   uuid not null references accounts (id) on delete restrict,
  -- With a purchase: for which workspace and which order.
  tenant_id    uuid references tenants (id) on delete restrict,
  order_id     uuid,
  -- 'terms', 'privacy', 'renewal', 'of_age' and so on. The words themselves stand in docs/legal, by version.
  text         text not null check (length(text) between 1 and 64),
  version      text not null check (length(version) between 1 and 64),
  -- The language in which it was shown.
  locale       text not null check (length(locale) between 2 and 35),
  accepted_at  timestamptz not null default now(),
  created_at   timestamptz not null default now(),
  constraint order_with_its_workspace check (order_id is null or tenant_id is not null),
  foreign key (tenant_id, order_id) references payment_orders (tenant_id, id) on delete restrict
);
create index accepted_texts_account on accepted_texts (account_id);
create index accepted_texts_order on accepted_texts (tenant_id, order_id);

-- Mails that the law wants before money is taken (N4, N5): each one once, and the proof that it went out. Kept 3 years.
create table payment_reminders (
  tenant_id    uuid not null references tenants (id) on delete restrict,
  -- The end of the period it speaks of.
  period_end   timestamptz not null,
  kind         text not null check (kind in ('renewal', 'new_price')),
  days_before  integer not null check (days_before between 1 and 366),
  -- To whom. The mail itself is gone after 30 days.
  account_id   uuid not null references accounts (id) on delete restrict,
  mail_id      uuid references mail_outbox (id) on delete set null,
  sent_at      timestamptz,
  created_at   timestamptz not null default now(),
  constraint sent_after_it_was_written check (sent_at >= created_at),
  primary key (tenant_id, period_end, kind, days_before)
);
create index payment_reminders_account on payment_reminders (account_id);
create index payment_reminders_mail on payment_reminders (mail_id);

create table seats (
  id             uuid primary key default gen_random_uuid(),
  tenant_id      uuid not null references tenants (id) on delete restrict,
  -- Whose seat it is. Empty: free.
  account_id     uuid references accounts (id) on delete restrict,
  order_id       uuid,
  last_given_to  uuid references accounts (id) on delete restrict,
  last_given_at  timestamptz,
  -- Given up: it goes at the next renewal. Time alone changes no right, only whoever removes the seat does, so that
  -- the pen closes in the same transaction.
  ends_at        timestamptz,
  created_at     timestamptz not null default now(),
  foreign key (tenant_id, order_id) references payment_orders (tenant_id, id) on delete restrict,
  unique (tenant_id, id)
);
create unique index one_seat_per_person on seats (tenant_id, account_id) where account_id is not null;
create index seats_account on seats (account_id);
create index seats_last_given_to on seats (last_given_to);
create index seats_order on seats (tenant_id, order_id);

create table invites (
  hash         bytea primary key check (octet_length(hash) = 32),
  tenant_id    uuid not null references tenants (id) on delete restrict,
  seat_id      uuid,
  mail         text not null check (length(mail) between 3 and 254),
  role         text not null check (role in ('administrator', 'member')),
  invited_by   uuid not null references accounts (id) on delete restrict,
  expires_at   timestamptz not null,
  accepted_at  timestamptz,
  void_at      timestamptz,
  created_at   timestamptz not null default now(),
  constraint not_both_accepted_and_void check (accepted_at is null or void_at is null),
  -- A seat that goes takes nothing else of the invitation with it.
  foreign key (tenant_id, seat_id) references seats (tenant_id, id) on delete set null (seat_id)
);
-- The newest invitation to an address is the only one that counts.
create unique index one_open_invite on invites (tenant_id, lower(mail)) where accepted_at is null and void_at is null;
create index invites_tenant on invites (tenant_id, created_at desc);
create index invites_seat on invites (tenant_id, seat_id);
create index invites_mail on invites (lower(mail));
create index invites_by on invites (invited_by);

create table subscriptions (
  tenant_id     uuid primary key references tenants (id) on delete restrict,
  status        text not null default 'pending' check (status in ('pending', 'active', 'payment_failed', 'read_only', 'disputed', 'blocked')),
  -- The price it was bought with. Ids are never used again (prices.json).
  price_id      text check (length(price_id) between 1 and 64),
  seats         integer not null default 0 check (seats >= 0),
  period_start  timestamptz,
  period_end    timestamptz,
  -- The renewal was stopped. The status stays until the period ends, and until then it can be taken back.
  cancelled_at  timestamptz,
  -- Set by the first failure only: a new try does not start the days again.
  failed_at     timestamptz,
  provider      text check (length(provider) between 1 and 64),
  provider_id   text check (length(provider_id) between 1 and 200),
  -- Raised before the provider is asked. Only the answer to the newest question counts.
  asking_no     bigint not null default 0,
  created_at    timestamptz not null default now(),
  unique (provider, provider_id)
);
create index subscriptions_period on subscriptions (period_end);

-- Copy of `drawings` in permissions.json (§4.4). Changed by a migration only; the server compares both at start.
-- 'blocked': we ended it. Looking and downloading stay (docs/legal/README.md, N10). No payment may lift it.
create table drawing_rights (
  status      text not null check (status in ('pending', 'active', 'payment_failed', 'read_only', 'disputed', 'blocked')),
  relation    text not null check (relation in ('holder', 'owner')),
  seat        boolean not null,
  action      text not null check (action in ('look', 'download', 'edit', 'use')),
  created_at  timestamptz not null default now(),
  primary key (status, relation, seat, action)
);
insert into drawing_rights (status, relation, seat, action)
select status, line.relation, line.seat, action
  from (values
    (array['active', 'payment_failed'], 'holder', true,  array['look', 'download', 'edit', 'use']),
    (array['active', 'payment_failed'], 'owner',  true,  array['look', 'download', 'edit', 'use']),
    (array['active', 'payment_failed'], 'owner',  false, array['look']),
    (array['read_only', 'disputed', 'blocked'], 'holder', true,  array['look', 'download']),
    (array['read_only', 'disputed', 'blocked'], 'owner',  true,  array['look', 'download']),
    (array['read_only', 'disputed', 'blocked'], 'owner',  false, array['look', 'download'])
  ) as line (statuses, relation, seat, actions),
  unnest(line.statuses) as status,
  unnest(line.actions) as action;
