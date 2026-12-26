-- Pipeline self-monitoring: the system tracks its own reliability.
create table if not exists ingest_log (
  id integer primary key autoincrement,
  ran_at text not null,
  repos_collected integer not null,
  statements integer not null,
  success integer not null default 1,
  error_message text
);

create view if not exists ingest_health as
select
  ran_at,
  repos_collected,
  statements,
  success,
  error_message,
  lag(ran_at) over (order by ran_at) as previous_run,
  (julianday(ran_at) - julianday(lag(ran_at) over (order by ran_at))) * 24 as hours_between
from ingest_log
order by ran_at desc;
