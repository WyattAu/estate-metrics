// Read-only estate metrics API over the D1 warehouse.
//
// Writes never come through here: snapshots are ingested by the
// `estate-metrics ship` CLI piped into `wrangler d1 execute`.

export interface Env {
  ESTATE_DB: D1Database;
}

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", "X-Api-Version": "1" },
  });

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname.replace(/^\/api\/estate/, "") || "/";

    if (request.method !== "GET") return json({ error: "method not allowed" }, 405);
    if (path === "/health") return json({ status: "ok", timestamp: Date.now() });

    if (path === "/repos") {
      const { results } = await env.ESTATE_DB.prepare(
        "select distinct repo from latest_metric order by repo",
      ).all();
      return json({ repos: results.map((r) => r.repo) });
    }

    const h = path.match(/^\/repos\/([^/]+)\/history$/);
    if (h) {
      const repo = decodeURIComponent(h[1]);
      const metric = url.searchParams.get("metric");
      const stmt = metric
        ? env.ESTATE_DB.prepare(
            `select m.name as metric, m.value_num, m.value_text, s.commit_sha, s.collected_at
             from metrics m join snapshots s on s.id = m.snapshot_id
             join repos r on r.id = s.repo_id
             where r.name = ?1 and m.name = ?2 order by s.collected_at`,
          ).bind(repo, metric)
        : env.ESTATE_DB.prepare(
            `select s.commit_sha, s.collected_at,
                    (select count(*) from metrics m where m.snapshot_id = s.id) as metrics
             from snapshots s join repos r on r.id = s.repo_id
             where r.name = ?1 order by s.collected_at`,
          ).bind(repo);
      const { results } = await stmt.all();
      return json({ repo, metric: metric ?? null, history: results });
    }

    const m = path.match(/^\/repos\/([^/]+)$/);
    if (m) {
      const repo = decodeURIComponent(m[1]);
      const { results } = await env.ESTATE_DB.prepare(
        `select metric, value_num, value_text, unit, label, source_url,
                commit_sha, collected_at
         from latest_metric where repo = ?1 order by metric`,
      ).bind(repo).all();
      if (results.length === 0) return json({ error: "unknown repo", repo }, 404);
      return json({ repo, metrics: results });
    }

    return json({ error: "not found" }, 404);
  },
};
