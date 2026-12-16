// NexusWorks multiplayer relay: a Cloudflare Worker with one Durable Object per
// game room. The host opens  wss://<worker>/host/ROOM , players open
// wss://<worker>/join/ROOM . After the relay's {"ok":true} it only forwards
// binary messages:
//   host -> relay: [to u32 LE][payload]   (to = 0: every player)
//   relay -> host: [from u32 LE][payload] (from = 0: {"joined":id} / {"left":id})
//   player <-> relay: [payload]
// The relay never reads the payloads.

const MAX_PLAYERS = 64;
const MAX_MESSAGE = 16 * 1024 * 1024;

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    const m = url.pathname.match(/^\/(host|join)\/([A-Za-z0-9]{3,16})\/?$/);
    if (!m) {
      return Response.json({ name: "NexusWorks relay", status: "online", usage: "/host/ROOM or /join/ROOM over WebSocket" });
    }
    if (req.headers.get("Upgrade") !== "websocket") {
      return new Response("Open this with a WebSocket", { status: 426 });
    }
    const room = m[2].toUpperCase();
    return env.ROOMS.get(env.ROOMS.idFromName(room)).fetch(req);
  },
};

function tagged(id, payload) {
  const out = new Uint8Array(4 + payload.byteLength);
  new DataView(out.buffer).setUint32(0, id, true);
  out.set(new Uint8Array(payload), 4);
  return out;
}

function control(id, obj) {
  return tagged(0, new TextEncoder().encode(JSON.stringify({ [obj]: id })).buffer);
}

function refuse(error) {
  const [client, server] = Object.values(new WebSocketPair());
  server.accept();
  server.send(JSON.stringify({ ok: false, error }));
  server.close(1000, error);
  return new Response(null, { status: 101, webSocket: client });
}

export class Room {
  constructor(state) {
    this.state = state;
  }

  host() {
    return this.state.getWebSockets("host")[0];
  }

  async fetch(req) {
    const role = new URL(req.url).pathname.split("/")[1];
    const host = this.host();
    if (role === "host" && host) return refuse("That room is already in use - try again");
    if (role === "join" && !host) return refuse("No game with that code (is the host still hosting?)");
    if (role === "join" && this.state.getWebSockets("player").length >= MAX_PLAYERS) return refuse("That game is full");

    const [client, server] = Object.values(new WebSocketPair());
    if (role === "host") {
      this.state.acceptWebSocket(server, ["host"]);
      server.serializeAttachment({ role: "host" });
      await this.state.storage.put("next", 2);
    } else {
      const id = (await this.state.storage.get("next")) || 2;
      await this.state.storage.put("next", id + 1);
      this.state.acceptWebSocket(server, ["player", "p" + id]);
      server.serializeAttachment({ role: "player", id });
      host.send(control(id, "joined"));
    }
    server.send(JSON.stringify({ ok: true }));
    return new Response(null, { status: 101, webSocket: client });
  }

  webSocketMessage(ws, msg) {
    if (typeof msg === "string" || msg.byteLength > MAX_MESSAGE) return;
    const me = ws.deserializeAttachment() || {};
    if (me.role === "host") {
      if (msg.byteLength < 4) return;
      const to = new DataView(msg).getUint32(0, true);
      const payload = msg.slice(4);
      const targets = to === 0 ? this.state.getWebSockets("player") : this.state.getWebSockets("p" + to);
      for (const p of targets) {
        try { p.send(payload); } catch {}
      }
    } else {
      const host = this.host();
      if (host) {
        try { host.send(tagged(me.id, msg)); } catch {}
      }
    }
  }

  webSocketClose(ws) {
    this.gone(ws);
  }

  webSocketError(ws) {
    this.gone(ws);
  }

  gone(ws) {
    const me = ws.deserializeAttachment() || {};
    if (me.role === "host") {
      // Host left: the game is over for everyone.
      for (const p of this.state.getWebSockets("player")) {
        try { p.close(1000, "The host ended the game"); } catch {}
      }
    } else if (me.id) {
      const host = this.host();
      if (host && host !== ws) {
        try { host.send(control(me.id, "left")); } catch {}
      }
    }
    try { ws.close(1000, "bye"); } catch {}
  }
}
