// Read-only estate metrics API over Postgres via Hyperdrive.
// Phase 1 skeleton: health works; data endpoints land with the warehouse.

export interface Env {
  // Hyperdrive binding, declared when the Postgres warehouse exists.
  // HYPERDRIVE?: Hyperdrive;
}

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });

export default {
  async fetch(request: Request, _env: Env): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname.replace(/^\/api\/estate/, "") || "/";

    if (request.method !== "GET") return json({ error: "method not allowed" }, 405);
    if (path === "/health") return json({ status: "ok", timestamp: Date.now() });
    if (path === "/repos" || path.startsWith("/repos/")) {
      // Phase 1: query the warehouse view `latest_metric` via Hyperdrive.
      return json({ error: "warehouse not yet provisioned (Phase 1)" }, 501);
    }
    return json({ error: "not found" }, 404);
  },
};
