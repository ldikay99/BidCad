-- The connection of an AI (ADR-0009 §5, §8.1).

create table oauth_clients (
  -- The address of the document in which the program describes itself.
  id             text primary key check (length(id) between 1 and 2000),
  name           text not null check (length(name) between 1 and 40),
  redirect_uris  text[] not null check (cardinality(redirect_uris) between 1 and 50),
  fetched_at     timestamptz not null default now(),
  created_at     timestamptz not null default now()
);

create table oauth_requests (
  id            uuid primary key default gen_random_uuid(),
  client_id     text not null references oauth_clients (id) on delete cascade,
  redirect_uri  text not null check (length(redirect_uri) between 1 and 2000),
  challenge     text not null check (length(challenge) between 43 and 128),
  resource      text not null check (length(resource) between 1 and 2000),
  state         text check (length(state) <= 2000),
  expires_at    timestamptz not null,
  -- Set by "Allow", all together.
  account_id    uuid references accounts (id) on delete cascade,
  session_id    uuid,
  epoch         bigint,
  code_hash     bytea unique check (octet_length(code_hash) = 32),
  used_at       timestamptz,
  created_at    timestamptz not null default now(),
  constraint allowed_as_a_whole check (num_nonnulls(account_id, session_id, epoch, code_hash) in (0, 4)),
  foreign key (session_id, account_id) references sessions (id, account_id) on delete cascade
);
create index oauth_requests_client on oauth_requests (client_id);
create index oauth_requests_account on oauth_requests (account_id);
create index oauth_requests_session on oauth_requests (session_id, account_id);
create index oauth_requests_expired on oauth_requests (expires_at);

create table ai_connections (
  id              uuid primary key default gen_random_uuid(),
  account_id      uuid not null references accounts (id) on delete cascade,
  client_id       text not null references oauth_clients (id) on delete restrict,
  -- The session in which the person said "Go on". Emptied when that session ends.
  active_session  uuid,
  last_used_at    timestamptz not null default now(),
  revoked_at      timestamptz,
  reason          text check (length(reason) <= 100),
  created_at      timestamptz not null default now(),
  constraint revoked_is_not_active check (revoked_at is null or active_session is null),
  foreign key (active_session, account_id) references sessions (id, account_id) on delete set null (active_session)
);
create unique index one_ai_per_account on ai_connections (account_id) where revoked_at is null;
create index ai_connections_client on ai_connections (client_id);
create index ai_connections_session on ai_connections (active_session, account_id) where active_session is not null;

create table ai_tokens (
  id             uuid primary key default gen_random_uuid(),
  hash           bytea not null unique check (octet_length(hash) = 32),
  connection_id  uuid not null references ai_connections (id) on delete cascade,
  kind           text not null check (kind in ('access', 'refresh')),
  parent_id      uuid references ai_tokens (id) on delete cascade,
  first_used_at  timestamptz,
  dead           boolean not null default false,
  expires_at     timestamptz not null,
  created_at     timestamptz not null default now()
);
create index ai_tokens_connection on ai_tokens (connection_id);
create index ai_tokens_parent on ai_tokens (parent_id);
create index ai_tokens_expired on ai_tokens (expires_at);
