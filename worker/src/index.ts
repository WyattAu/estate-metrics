// Read-only estate metrics API over the D1 warehouse.
//
// Writes never come through here: snapshots are ingested by the
// `estate-metrics ship` CLI piped into `wrangler d1 execute`.

export interface Env {
  ESTATE_DB: D1Database;
}

const SECURITY_HEADERS: Record<string, string> = {
  "X-Content-Type-Options": "nosniff",
  "X-Frame-Options": "SAMEORIGIN",
  "Referrer-Policy": "strict-origin-when-cross-origin",
  "Strict-Transport-Security": "max-age=31536000; includeSubDomains",
};

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json",
      "X-Api-Version": "1",
      ...SECURITY_HEADERS,
    },
  });

const sha1 = async (s: string) => {
  const buf = await crypto.subtle.digest("SHA-1", new TextEncoder().encode(s));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
};

// Conditional GET: identical payloads answer 304, so pollers cost no
// D1 row reads beyond the query itself and no egress at all.
const etagged = async (request: Request, body: unknown, status = 200) => {
  const text = JSON.stringify(body);
  const etag = `"${await sha1(text)}"`;
  if (request.headers.get("if-none-match") === etag) {
    return new Response(null, { status: 304, headers: { ETag: etag } });
  }
  return new Response(text, {
    status,
    headers: { "Content-Type": "application/json", "X-Api-Version": "1", ETag: etag },
  });
};

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname.replace(/^\/api\/estate/, "") || "/";

    if (request.method !== "GET") return json({ error: "method not allowed" }, 405);
    if (path === "/health") return json({ status: "ok", timestamp: Date.now() });

    if (path === "/metrics") {
      // Prometheus exposition so the estate's VictoriaMetrics stack can
      // scrape and graph warehouse values. Numeric metrics only; text
      // values are already visible through /repos/<name>.
      const { results } = await env.ESTATE_DB.prepare(
        "select repo, metric, value_num, unit, label from latest_metric where value_num is not null order by repo, metric",
      ).all();
      const lines = [
        "# HELP estate_metric Latest warehouse value per repo and metric.",
        "# TYPE estate_metric gauge",
      ];
      for (const r of results) {
        lines.push(
          `estate_metric{repo="${r.repo}",metric="${r.metric}",unit="${r.unit}",label="${r.label}"} ${r.value_num}`,
        );
      }
      return new Response(`${lines.join("\n")}\n`, {
        headers: { "Content-Type": "text/plain; version=0.0.4; charset=utf-8" },
      });
    }

    if (path === "/repos") {
      const { results } = await env.ESTATE_DB.prepare(
        "select distinct repo from latest_metric order by repo",
      ).all();
      return await etagged(request, { repos: results.map((r) => r.repo) });
    }

    const h = path.match(/^\/repos\/([^/]+)\/history$/);    if (h) {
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
      return await etagged(request, { repo, metric: metric ?? null, history: results });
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
      return await etagged(request, { repo, metrics: results });
    }

    return json({ error: "not found" }, 404);
  },
};
