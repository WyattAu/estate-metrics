-- estate-metrics warehouse, v1 (SQLite dialect, Cloudflare D1).
-- Mirrors docs/estate-metrics/02-data-model.md with SQLite types.
-- The warehouse is derived state: every row is rebuildable from the
-- committed snapshot envelopes.

create table if not exists repos (
  id integer primary key autoincrement,
  name text not null unique
);

create table if not exists snapshots (
  id integer primary key autoincrement,
  repo_id integer not null references repos(id),
  commit_sha text not null,
  collected_at text not null,
  unique (repo_id, commit_sha)
);

create table if not exists metrics (
  snapshot_id integer not null references snapshots(id),
  name text not null,
  value_num real,
  value_text text,
  unit text not null,
  label text not null,
  source_url text,
  primary key (snapshot_id, name)
);

create index if not exists idx_metrics_name on metrics(name);
create index if not exists idx_snapshots_repo on snapshots(repo_id, collected_at);

-- One row per metric for each repo's latest snapshot.
create view if not exists latest_metric as
select
  r.name as repo,
  m.name as metric,
  m.value_num,
  m.value_text,
  m.unit,
  m.label,
  m.source_url,
  s.commit_sha,
  s.collected_at
from metrics m
join snapshots s on s.id = m.snapshot_id
join repos r on r.id = s.repo_id
where s.id = (
  select s2.id from snapshots s2
  where s2.repo_id = s.repo_id
  order by s2.collected_at desc, s2.id desc
  limit 1
)
and m.value_num is not null;
