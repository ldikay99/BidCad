-- Accounts, places and what belongs to them (ADR-0009 §1, §2, §8.1, §8.2).
-- Secrets (cookies, links, tickets) are stored as SHA-256 only. Identifiers are random and say nothing about time.

create table accounts (
  id                uuid primary key default gen_random_uuid(),
  mail              text not null check (length(mail) between 3 and 254),
  mail_confirmed_at timestamptz,
  password_hash     text not null check (starts_with(password_hash, '$argon2id$')),
  name              text not null check (length(name) between 1 and 200),
  locale            text not null default 'en' check (length(locale) between 2 and 35),
  -- Asked when signing up, also from people a company invites: which law applies, and how many people of a state a leak
  -- concerns (docs/legal/README.md, N10 and N13). The program lets in the United States only.
  country           text not null check (country ~ '^[A-Z]{2}$'),
  state             text not null check (state ~ '^[A-Z]{2}$'),
  -- "You may tell me of a leak by mail": since when. Voluntary, never a condition, and it can be taken back.
  leak_by_mail_at   timestamptz,
  vault_salt        bytea not null check (octet_length(vault_salt) = 32),
  -- Raised by recovery and a new password: every link, ticket and known browser with an older number is dead.
  epoch             bigint not null default 0,
  created_at        timestamptz not null default now()
);
create unique index accounts_mail on accounts (lower(mail));

create table known_browsers (
  hash        bytea primary key check (octet_length(hash) = 32),
  account_id  uuid not null references accounts (id) on delete cascade,
  since       timestamptz not null default now(),
  usual_from  timestamptz not null,
  epoch       bigint not null,
  failures    integer not null default 0 check (failures >= 0),
  struck_at   timestamptz,
  created_at  timestamptz not null default now()
);
create index known_browsers_account on known_browsers (account_id);

create table mail_tokens (
  hash        bytea primary key check (octet_length(hash) = 32),
  account_id  uuid not null references accounts (id) on delete cascade,
  purpose     text not null check (purpose in ('confirm', 'recover', 'undo_mail')),
  payload     jsonb not null default '{}',
  epoch       bigint not null,
  expires_at  timestamptz not null,
  used_at     timestamptz,
  created_at  timestamptz not null default now()
);
create index mail_tokens_account on mail_tokens (account_id);

-- `to` and `values` of the ADR are words of SQL: here they are `recipient` and `fields`.
create table mail_outbox (
  id          uuid primary key default gen_random_uuid(),
  recipient   text not null check (length(recipient) between 3 and 254),
  template    text not null check (length(template) between 1 and 64),
  fields      jsonb not null default '{}',
  attempts    integer not null default 0 check (attempts >= 0),
  next_at     timestamptz not null default now(),
  sent_at     timestamptz,
  -- It could not be delivered and is not tried again.
  given_up_at timestamptz,
  created_at  timestamptz not null default now(),
  constraint sent_or_given_up check (sent_at is null or given_up_at is null),
  -- A mail that waits carries its link. Once it is over, nothing of it may stay.
  constraint mail_that_is_over_keeps_no_link check ((sent_at is null and given_up_at is null) or fields = '{}')
);
create index mail_outbox_waiting on mail_outbox (next_at) where sent_at is null and given_up_at is null;

-- What is counted: an account, an address nobody has, a network, each over some time. Only as an HMAC with a secret of
-- the server, so that a copy of this table names neither people nor networks.
create table guess_counters (
  subject       bytea not null check (octet_length(subject) = 32),
  window_start  timestamptz not null,
  failures      integer not null default 0 check (failures >= 0),
  created_at    timestamptz not null default now(),
  primary key (subject, window_start)
);
create index guess_counters_age on guess_counters (window_start);

create table sessions (
  id              uuid primary key default gen_random_uuid(),
  account_id      uuid not null references accounts (id) on delete cascade,
  cookie_hash     bytea not null unique check (octet_length(cookie_hash) = 32),
  public_key      bytea not null check (octet_length(public_key) between 32 and 200),
  -- Room for keys in the hardware (ADR-0009 §2.1). Empty for now.
  binding         text,
  chain_hash      bytea not null check (octet_length(chain_hash) = 32),
  -- The last pairs of chain and number, each as two hashes of 32 bytes, newest first.
  recent_proofs   bytea[] not null default '{}' check (cardinality(recent_proofs) <= 8),
  -- IPv4 address or IPv6 /64, newest first.
  networks        text[] not null default '{}' check (cardinality(networks) <= 3),
  browser         text not null default '' check (length(browser) <= 100),
  system          text not null default '' check (length(system) <= 100),
  last_seen_at    timestamptz not null default now(),
  last_active_at  timestamptz not null default now(),
  -- A render, video or export under way (§2.4). The server notes itself when it first heard of the number.
  job_number      bigint,
  job_kind        text check (length(job_kind) <= 40),
  job_began_at    timestamptz,
  job_done        integer check (job_done >= 0),
  job_of          integer check (job_of >= 0),
  ai_page_at      timestamptz,
  ended_at        timestamptz,
  end_reason      text check (end_reason in ('taken_over', 'logged_out', 'idle', 'seat_taken', 'role_changed', 'left',
                                             'recovered', 'not_me', 'two_copies', 'by_us')),
  created_at      timestamptz not null default now(),
  constraint ended_with_reason check ((ended_at is null) = (end_reason is null)),
  constraint job_is_whole check (num_nonnulls(job_number, job_kind, job_began_at, job_done, job_of) in (0, 5)),
  unique (id, account_id)
);
-- The guarantee of "one place at a time" (R-63).
create unique index one_live_session on sessions (account_id) where ended_at is null;
create index sessions_account on sessions (account_id, created_at desc);
create index sessions_idle on sessions (last_active_at) where ended_at is null;

create table login_tickets (
  hash              bytea primary key check (octet_length(hash) = 32),
  account_id        uuid not null references accounts (id) on delete cascade,
  -- `factor` is skipped today. It is the room for a second factor (§1).
  stage             text not null check (stage in ('password', 'factor', 'place', 'session')),
  public_key        bytea not null check (octet_length(public_key) between 32 and 200),
  -- The session the person was shown. Confirming means this one and no other.
  expected_session  uuid,
  browser           text not null default '' check (length(browser) <= 100),
  system            text not null default '' check (length(system) <= 100),
  epoch             bigint not null,
  expires_at        timestamptz not null,
  used_at           timestamptz,
  created_at        timestamptz not null default now(),
  foreign key (expected_session, account_id) references sessions (id, account_id) on delete cascade
);
create index login_tickets_account on login_tickets (account_id);
create index login_tickets_expected on login_tickets (expected_session, account_id);

-- One key for each action of a person: nothing happens twice (R-88, §8.2).
create table action_keys (
  actor        text not null check (length(actor) between 1 and 200),
  key          text not null check (length(key) between 1 and 200),
  operation    text not null check (length(operation) between 1 and 100),
  fingerprint  bytea not null check (octet_length(fingerprint) = 32),
  answer       jsonb,
  expires_at   timestamptz not null default now() + interval '7 days',
  created_at   timestamptz not null default now(),
  primary key (actor, key)
);
create index action_keys_expired on action_keys (expires_at);
