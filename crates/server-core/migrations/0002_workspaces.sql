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
  state             text not null default 'open' check (state in ('open', 'paid', 'applied', 'failed', 'cancelled')),
  provider_payment  text unique check (length(provider_payment) between 1 and 200),
  created_at        timestamptz not null default now(),
  constraint period_has_length check (period_end > period_start),
  constraint not_payable_past_its_period check (payable_until <= period_end),
  constraint paid_by_a_payment check (state not in ('paid', 'applied') or provider_payment is not null),
  unique (tenant_id, id)
);
-- A period is paid once.
create unique index one_order_per_period on payment_orders (tenant_id, period_start)
  where purpose in ('first', 'renewal') and state in ('open', 'paid', 'applied');
-- Two pages with a purchase show the same one.
create unique index one_open_purchase on payment_orders (tenant_id) where purpose in ('first', 'seats') and state = 'open';
create index payment_orders_open on payment_orders (created_at) where state in ('open', 'paid');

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
create index invites_tenant on invites (tenant_id, created_at desc);
create index invites_seat on invites (tenant_id, seat_id);
create index invites_mail on invites (lower(mail));
create index invites_by on invites (invited_by);

create table subscriptions (
  tenant_id     uuid primary key references tenants (id) on delete restrict,
  status        text not null default 'pending' check (status in ('pending', 'active', 'payment_failed', 'read_only', 'disputed')),
  -- The price it was bought with. Ids are never used again (prices.json).
  price_id      text check (length(price_id) between 1 and 64),
  seats         integer not null default 0 check (seats >= 0),
  period_start  timestamptz,
  period_end    timestamptz,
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
create table drawing_rights (
  status      text not null check (status in ('pending', 'active', 'payment_failed', 'read_only', 'disputed')),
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
    (array['read_only', 'disputed'],    'holder', true,  array['look', 'download']),
    (array['read_only', 'disputed'],    'owner',  true,  array['look', 'download']),
    (array['read_only', 'disputed'],    'owner',  false, array['look', 'download'])
  ) as line (statuses, relation, seat, actions),
  unnest(line.statuses) as status,
  unnest(line.actions) as action;
