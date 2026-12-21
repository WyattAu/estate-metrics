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
