// Cloudflare Worker module. Use with a Cloudflare Access-protected tunnel.
export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (!["/mcp", "/mcp/"].includes(url.pathname)) {
      return env.ASSETS ? env.ASSETS.fetch(request) : new Response("Not found", {status: 404});
    }
    if (request.method !== "POST") {
      return new Response("Use POST for MCP", {status: 405, headers: {Allow: "POST"}});
    }
    const origin = request.headers.get("Origin");
    if (origin && origin !== url.origin) return new Response(null, {status: 403});
    if (!env.MCP_KEY || !env.TUNNEL_HOST || !env.ACCESS_ID || !env.ACCESS_SECRET) {
      return new Response("Gateway not configured", {status: 503});
    }
    if (request.headers.get("Authorization") !== "Bearer " + env.MCP_KEY) {
      return new Response("Unauthorized", {status: 401, headers: {"WWW-Authenticate": "Bearer"}});
    }
    if (request.headers.get("Content-Type")?.split(";")[0].trim().toLowerCase() !== "application/json") {
      return new Response(null, {status: 415});
    }
    const host = env.TUNNEL_HOST;
    if (!/^[a-z0-9.-]+$/i.test(host) || host.toLowerCase() === url.hostname) {
      return new Response("Invalid tunnel host", {status: 503});
    }
    try {
      // Buffer to give the native HTTP reader a Content-Length.
      const reader = request.body?.getReader();
      if (!reader) return new Response(null, {status: 400});
      const chunks = [];
      let size = 0;
      while (true) {
        const {done, value} = await reader.read();
        if (done) break;
        size += value.byteLength;
        if (size > 8 * 1024 * 1024) {
          await reader.cancel();
          return new Response(null, {status: 413});
        }
        chunks.push(value);
      }
      const body = await new Blob(chunks).arrayBuffer();
      const upstream = await fetch("https://" + host + "/mcp", {
        method: "POST", redirect: "manual", body,
        headers: {
          "Content-Type": "application/json",
          "Accept": "application/json, text/event-stream",
          "CF-Access-Client-Id": env.ACCESS_ID,
          "CF-Access-Client-Secret": env.ACCESS_SECRET
        }
      });
      const type = upstream.headers.get("Content-Type") || "";
      if (upstream.status === 202 || upstream.status === 204) {
        return new Response(null, {status: upstream.status});
      }
      if (!type.toLowerCase().startsWith("application/json")) {
        return new Response("Check Access and NexusWorks", {status: 502});
      }
      return new Response(upstream.body, {
        status: upstream.status,
        headers: {"Content-Type": "application/json", "Cache-Control": "no-store"}
      });
    } catch {
      return new Response("NexusWorks unreachable", {status: 502});
    }
  }
};
