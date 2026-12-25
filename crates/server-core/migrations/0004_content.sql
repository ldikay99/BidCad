-- Drawings and everything that belongs to one (ADR-0009 §3, §4.2, §8.1).
--
-- Every key to another table of a workspace contains the workspace, and inside a drawing the drawing too, so a row can
-- never lean on something of another person. Content is written by functions of the database only (§3.3).
-- `removed_at`: our jobs mark first, and the bytes go 30 days later, because there is no copy (S1).

create table drawings (
  id               uuid primary key default gen_random_uuid(),
  tenant_id        uuid not null references tenants (id) on delete restrict,
  name             text not null check (length(name) between 1 and 200),
  -- Who the drawing is with. Empty while it waits with the owner of the company.
  holder_id        uuid references accounts (id) on delete restrict,
  -- What the holder sees begins here: the version of this place, and the records after it (§6).
  holder_from_seq  bigint not null default 0 check (holder_from_seq >= 0),
  created_by       uuid not null references accounts (id) on delete restrict,
  head_seq         bigint not null default 0 check (head_seq >= 0),
  head_step        bigint not null default 0 check (head_step >= 0),
  -- 64 bits (§3.1). Empty until the version of the start is there.
  head_digest      bytea check (octet_length(head_digest) = 8),
  -- In the bin since then.
  deleted_at       timestamptz,
  removed_at       timestamptz,
  created_at       timestamptz not null default now(),
  constraint holder_starts_inside check (holder_from_seq <= head_seq),
  unique (tenant_id, id)
);
create index drawings_list on drawings (tenant_id, created_at desc, id desc);
create index drawings_holder on drawings (holder_id, tenant_id);
create index drawings_created_by on drawings (created_by);
create index drawings_bin on drawings (deleted_at) where deleted_at is not null;

-- The first 30 drawings a new browser opens in 24 hours, for the account over all its new browsers together (§1).
create table new_browser_opens (
  account_id  uuid not null references accounts (id) on delete cascade,
  drawing_id  uuid not null references drawings (id) on delete cascade,
  opened_at   timestamptz not null default now(),
  created_at  timestamptz not null default now(),
  primary key (account_id, drawing_id)
);
create index new_browser_opens_drawing on new_browser_opens (drawing_id);
create index new_browser_opens_time on new_browser_opens (account_id, opened_at);

-- The pen. One row for each drawing that somebody writes or wrote last.
create table drawing_leases (
  tenant_id   uuid not null,
  drawing_id  uuid not null,
  account_id  uuid not null,
  session_id  uuid not null,
  tab         text not null check (length(tab) between 1 and 64),
  pen_hash    bytea not null check (octet_length(pen_hash) = 32),
  state       text not null default 'open' check (state in ('open', 'closing')),
  -- Until then what is on its way is still taken.
  closes_at   timestamptz,
  created_at  timestamptz not null default now(),
  constraint closing_has_an_end check ((state = 'closing') = (closes_at is not null)),
  primary key (tenant_id, drawing_id),
  foreign key (tenant_id, drawing_id) references drawings (tenant_id, id) on delete cascade,
  foreign key (session_id, account_id) references sessions (id, account_id) on delete cascade
);
create unique index one_pen_per_session on drawing_leases (session_id) where state = 'open';
create index drawing_leases_session on drawing_leases (session_id, account_id);

-- Files, as bytes. Equal ones are stored once inside one drawing and never compared outside of it (§4.2).
create table blobs (
  id               uuid not null default gen_random_uuid(),
  tenant_id        uuid not null,
  drawing_id       uuid not null,
  -- Counted by the server over what is stored.
  sha256           bytea not null check (octet_length(sha256) = 32),
  size             bigint not null check (size >= 0),
  -- Named by the browser. At most 256 MB, which is what the engine takes for one file on the web.
  unpacked_sha256  bytea check (octet_length(unpacked_sha256) = 32),
  unpacked_size    bigint check (unpacked_size between 0 and 268435456),
  -- The file this one is a difference to. Empty: whole.
  base_id          uuid,
  key              text not null unique,
  removed_at       timestamptz,
  created_at       timestamptz not null default now(),
  constraint key_of_the_workspace check (starts_with(key, 't/' || tenant_id::text || '/')),
  constraint not_its_own_base check (base_id <> id),
  primary key (tenant_id, drawing_id, id),
  unique (tenant_id, drawing_id, sha256),
  foreign key (tenant_id, drawing_id) references drawings (tenant_id, id) on delete restrict,
  foreign key (tenant_id, drawing_id, base_id) references blobs (tenant_id, drawing_id, id) on delete restrict
);
create index blobs_base on blobs (tenant_id, drawing_id, base_id) where base_id is not null;
create index blobs_removed on blobs (removed_at) where removed_at is not null;

-- Recent records (§3.1). The server checks the head; the body is kept as it came.
create table drawing_ops (
  tenant_id   uuid not null,
  drawing_id  uuid not null,
  seq         bigint not null check (seq > 0),
  step        bigint not null check (step > 0),
  -- A step, or an undo or redo that went so many steps.
  kind        text not null default 'step' check (kind in ('step', 'undo', 'redo')),
  times       integer not null default 1 check (times > 0),
  format      integer not null check (format > 0),
  before      bytea not null check (octet_length(before) = 8),
  after       bytea not null check (octet_length(after) = 8),
  command     text not null check (length(command) <= 100),
  label       text not null check (length(label) <= 200),
  author      uuid not null references accounts (id) on delete restrict,
  session_id  uuid references sessions (id) on delete set null,
  -- Which connection made it. Empty: the person's hand.
  ai          uuid references ai_connections (id) on delete set null,
  journal     uuid not null,
  position    bigint not null check (position >= 0),
  -- Empty for a record whose version stands for it.
  body        bytea check (octet_length(body) <= 262144),
  made_at     timestamptz not null,
  created_at  timestamptz not null default now(),
  primary key (tenant_id, drawing_id, seq),
  -- The same batch twice counts once.
  unique (tenant_id, drawing_id, journal, position),
  foreign key (tenant_id, drawing_id) references drawings (tenant_id, id) on delete restrict
);
create index drawing_ops_author on drawing_ops (author, created_at);
create index drawing_ops_session on drawing_ops (session_id);
create index drawing_ops_ai on drawing_ops (ai) where ai is not null;

-- Older records, a block of them in one file (§3.6).
create table drawing_history (
  tenant_id   uuid not null,
  drawing_id  uuid not null,
  from_seq    bigint not null check (from_seq > 0),
  to_seq      bigint not null,
  from_step   bigint not null check (from_step > 0),
  to_step     bigint not null,
  blob_id     uuid not null,
  removed_at  timestamptz,
  created_at  timestamptz not null default now(),
  constraint block_goes_forward check (to_seq >= from_seq and to_step >= from_step),
  primary key (tenant_id, drawing_id, from_seq),
  foreign key (tenant_id, drawing_id) references drawings (tenant_id, id) on delete restrict,
  foreign key (tenant_id, drawing_id, blob_id) references blobs (tenant_id, drawing_id, id) on delete restrict
);
create index drawing_history_blob on drawing_history (tenant_id, drawing_id, blob_id);

create table drawing_versions (
  id              uuid not null default gen_random_uuid(),
  tenant_id       uuid not null,
  drawing_id      uuid not null,
  at_seq          bigint not null check (at_seq >= 0),
  at_step         bigint not null check (at_step >= 0),
  kind            text not null check (kind in ('start', 'mark', 'between', 'separate', 'before_ai', 'hand_over')),
  rank            text not null check (rank in ('whole', 'support', 'other')),
  format          integer not null check (format > 0),
  blob_id         uuid not null,
  drawing_digest  bytea not null check (octet_length(drawing_digest) = 8),
  -- When the server unpacked it once and compared.
  checked_at      timestamptz,
  author          uuid not null references accounts (id) on delete restrict,
  -- Where it was made ("Work from Firefox on Linux"), and by which connection.
  session_id      uuid references sessions (id) on delete set null,
  ai              uuid references ai_connections (id) on delete set null,
  -- For the owner of the company alone, whatever `at_seq` says: work of a former holder that arrived or lay at the
  -- place where the new holder begins (§3.3, §6, S4).
  owner_only      boolean not null default false,
  removed_at      timestamptz,
  created_at      timestamptz not null default now(),
  primary key (tenant_id, drawing_id, id),
  foreign key (tenant_id, drawing_id) references drawings (tenant_id, id) on delete restrict,
  foreign key (tenant_id, drawing_id, blob_id) references blobs (tenant_id, drawing_id, id) on delete restrict
);
create unique index one_start on drawing_versions (tenant_id, drawing_id) where kind = 'start';
create unique index one_mark_per_step on drawing_versions (tenant_id, drawing_id, at_step) where kind = 'mark';
create index drawing_versions_place on drawing_versions (tenant_id, drawing_id, at_seq desc);
create index drawing_versions_blob on drawing_versions (tenant_id, drawing_id, blob_id);
create index drawing_versions_author on drawing_versions (author);
create index drawing_versions_session on drawing_versions (session_id);
create index drawing_versions_ai on drawing_versions (ai) where ai is not null;

-- Files a version uses: placed pictures, fonts of the person, the small picture for the list.
create table version_files (
  tenant_id   uuid not null,
  drawing_id  uuid not null,
  version_id  uuid not null,
  path        text not null check (length(path) between 1 and 500),
  blob_id     uuid not null,
  created_at  timestamptz not null default now(),
  primary key (tenant_id, drawing_id, version_id, path),
  foreign key (tenant_id, drawing_id, version_id) references drawing_versions (tenant_id, drawing_id, id) on delete cascade,
  foreign key (tenant_id, drawing_id, blob_id) references blobs (tenant_id, drawing_id, id) on delete restrict
);
create index version_files_blob on version_files (tenant_id, drawing_id, blob_id);

create table uploads (
  id           uuid primary key default gen_random_uuid(),
  tenant_id    uuid not null,
  drawing_id   uuid not null,
  account_id   uuid not null,
  session_id   uuid not null,
  -- Who held the drawing when the upload began. Somebody else at its end: it is for the owner of the company alone.
  holder_id    uuid references accounts (id) on delete restrict,
  at_seq       bigint not null check (at_seq >= 0),
  -- What the browser announced: reference, sizes, digests, kind.
  named        jsonb not null check (jsonb_typeof(named) = 'object' and pg_column_size(named) <= 65536),
  ticket_hash  bytea not null unique check (octet_length(ticket_hash) = 32),
  finish_by    timestamptz not null,
  state        text not null default 'open' check (state in ('open', 'finished', 'refused')),
  -- Finished after its session had ended.
  late         boolean not null default false,
  created_at   timestamptz not null default now(),
  foreign key (tenant_id, drawing_id) references drawings (tenant_id, id) on delete restrict,
  foreign key (session_id, account_id) references sessions (id, account_id) on delete restrict
);
-- An ended session may finish one last upload (§2.3), and not one more.
create unique index one_last_upload on uploads (session_id) where late and state = 'finished';
create index uploads_drawing on uploads (tenant_id, drawing_id);
create index uploads_session on uploads (session_id, account_id);
create index uploads_holder on uploads (holder_id);
create index uploads_open on uploads (finish_by) where state = 'open';

-- What happened, without any content. No key to the drawing: the line stays when the drawing goes.
create table audit_log (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenants (id) on delete restrict,
  kind        text not null check (kind in ('people', 'drawings', 'account', 'support')),
  actor       uuid references accounts (id) on delete set null,
  person      uuid references accounts (id) on delete set null,
  drawing_id  uuid,
  -- The name of the program of an AI, when one acted.
  ai          text check (length(ai) <= 40),
  action      text not null check (length(action) between 1 and 100),
  outcome     text not null check (length(outcome) between 1 and 100),
  count       integer not null default 1 check (count > 0),
  -- Why one of us opened a drawing, and who had asked for it.
  reason      text check (length(reason) between 1 and 500),
  created_at  timestamptz not null default now(),
  -- An administrator reads the lines about people. They must not name a drawing.
  constraint only_drawings_name_a_drawing check (kind in ('drawings', 'support') or drawing_id is null),
  -- We never open a drawing without saying which and why (docs/legal/README.md, N11).
  constraint support_says_what_and_why check (kind <> 'support' or (drawing_id is not null and reason is not null))
);
create index audit_log_read on audit_log (tenant_id, created_at desc, id desc);
create index audit_log_actor on audit_log (actor);
create index audit_log_person on audit_log (person);
