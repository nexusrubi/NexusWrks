# NexusWorks on Cloudflare

This example connects an MCP client to **one running desktop app**. Anyone with your gateway key can control that scene and use its file tools. Keep the key private. The Worker does not run the editor or host a scene.

1. Open NexusWorks on your PC. Under File → Preferences → Local MCP, enable the MCP server and leave Wi-Fi sharing off. The server listens on `http://127.0.0.1:9876/mcp`.
2. Choose a separate hostname on a domain managed by Cloudflare, such as `studio.example.com`. **Protect it before publishing the tunnel.** In Cloudflare Zero Trust, create an Access service token and a self-hosted Access application covering that whole hostname. Use a Service Auth policy including only that service token. Do not add a public bypass.
3. In Zero Trust → Networks → Connectors, create a Cloudflare Tunnel and install its connector on the same PC. Route the protected hostname to `http://127.0.0.1:9876`. Check that an unauthenticated request to the hostname cannot reach NexusWorks. Keep the connector and app running.
4. In Workers & Pages → nexusworks → Settings → Variables and Secrets, add `TUNNEL_HOST` (hostname only, e.g. `studio.example.com`). Add three **secrets**: `ACCESS_ID` and `ACCESS_SECRET` from the service token, and `MCP_KEY` set to an independent random key (e.g. generated with `openssl rand -hex 32`). Never put these in source code or a website bundle.
5. Use the module in [worker.js](worker.js). Back up your current deployment. If you already have a Worker handler, integrate its existing non-MCP routing in place of the ASSETS fallback. If you have a static-only deployment, add the module as the Worker entry point in your existing site project. Preserve your existing assets directory and configure the assets binding as `ASSETS`. Use this in the existing Wrangler configuration, substituting your actual build directory.

```toml
main = "worker.js"

[assets]
directory = "./dist"
binding = "ASSETS"
run_worker_first = ["/mcp", "/mcp/"]
```

Deploy the site and module together. For a dashboard Worker with an existing ASSETS binding, you can paste the module into Edit Code. Check that the homepage still opens.

6. Configure your Streamable HTTP MCP client with URL `https://nexusworks.roblenderstudio.workers.dev/mcp` and header `Authorization: Bearer YOUR_MCP_KEY`. The client must support custom headers. The Access token stays in Cloudflare. For a shell test, set MCP_KEY privately in your shell, then run

```sh
curl -i https://nexusworks.roblenderstudio.workers.dev/mcp \
  -H "Authorization: Bearer $MCP_KEY" \
  -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}'
```

Expect JSON with a protocol version and server info. Repeat without Authorization and expect 401. A browser GET returns 405 by design. HTML on POST means site routing needs checking. For 502 check the tunnel, Access policy and local app. This setup controls the PC session, not a separate phone session.
