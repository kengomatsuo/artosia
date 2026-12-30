// The meeting place of a church's computer and the phones that are not on its Wi-Fi. It passes sealed
// text from one to the other and can open none of it: the key is made from the code on the wall, which
// never reaches this server (it stands after the # of the address, and a browser keeps that to itself).
import { DurableObject } from "cloudflare:workers";

const ROOM = /^\/ws\/([0-9a-f]{32})$/;
/** Longest sealed message, in characters. A long passage in several languages is under 20,000. */
const MOST_HOST = 262144, MOST_GUEST = 12288;
/** Phones in one room: the pews of a large church, or the few that control a service. */
const PEWS = 3000, CONTROLS = 24;
/** A phone may send this many messages in ten seconds. */
const PACE = 60;
const MONTH = 30 * 24 * 3600 * 1000;

export default {
  async fetch(request, env) {
    const found = ROOM.exec(new URL(request.url).pathname);
    if (!found) return new Response("not found", { status: 404 });
    if (request.headers.get("Upgrade") !== "websocket") return new Response("a WebSocket is expected", { status: 426 });
    return env.ROOM.getByName(found[1]).fetch(request);
  },
};

export class Room extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  async fetch(request) {
    const url = new URL(request.url);
    const secret = request.headers.get("Authorization");
    const pair = new WebSocketPair();
    const [client, server] = Object.values(pair);
    if (secret) {
      // The first computer to open a room owns it: whoever only knows the code on the wall cannot speak in its place.
      const digest = [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(secret)))].map((byte) => byte.toString(16).padStart(2, "0")).join("");
      const owner = this.ctx.storage.kv.get("owner");
      if (owner && owner !== digest) return new Response("this room belongs to another computer", { status: 403 });
      if (!owner) this.ctx.storage.kv.put("owner", digest);
      await this.ctx.storage.setAlarm(Date.now() + MONTH);
      for (const old of this.ctx.getWebSockets("host")) old.close(4001, "replaced");
      this.ctx.acceptWebSocket(server, ["host"]);
      server.serializeAttachment({ host: true, two: url.searchParams.get("two") === "1" });
      this.tellCount(server);
      this.toGuests({ host: true });
      return new Response(null, { status: 101, webSocket: client });
    }
    const host = this.host();
    const two = url.searchParams.get("two") === "1";
    if (this.ctx.getWebSockets("guest").length >= (two ? CONTROLS : PEWS)) return new Response("full", { status: 503 });
    // A room nobody opened keeps nothing and answers like one whose computer is off.
    const id = crypto.randomUUID();
    this.ctx.acceptWebSocket(server, ["guest", id]);
    server.serializeAttachment({ id, from: Date.now(), sent: 0 });
    server.send(JSON.stringify({ host: !!host }));
    const last = host && this.ctx.storage.kv.get("last");
    if (last) server.send(JSON.stringify({ m: last }));
    if (host) this.tellCount(host);
    return new Response(null, { status: 101, webSocket: client });
  }

  host() {
    return this.ctx.getWebSockets("host").find((socket) => socket.readyState === WebSocket.OPEN);
  }

  toGuests(message) {
    const text = JSON.stringify(message);
    for (const guest of this.ctx.getWebSockets("guest")) {
      try { guest.send(text); } catch { /* it is leaving; its close follows */ }
    }
  }

  tellCount(host) {
    try { host.send(JSON.stringify({ count: this.ctx.getWebSockets("guest").length })); } catch { /* as above */ }
  }

  async webSocketMessage(socket, message) {
    if (typeof message !== "string") return socket.close(1003, "text only");
    const who = socket.deserializeAttachment();
    if (who.host) {
      if (message.length > MOST_HOST) return socket.close(1009, "too long");
      let said;
      try { said = JSON.parse(message); } catch { return; }
      if (typeof said.all === "string") {
        this.ctx.storage.kv.put("last", said.all);
        this.toGuests({ m: said.all });
      } else if (typeof said.to === "string" && typeof said.m === "string") {
        for (const guest of this.ctx.getWebSockets(said.to)) guest.send(JSON.stringify({ m: said.m }));
      }
      return;
    }
    // The pews only listen.
    const host = this.host();
    if (!host || !host.deserializeAttachment().two) return;
    if (message.length > MOST_GUEST) return socket.close(1009, "too long");
    const now = Date.now();
    if (now - who.from > 10000) Object.assign(who, { from: now, sent: 0 });
    if (++who.sent > PACE) return socket.close(1008, "too fast");
    socket.serializeAttachment(who);
    host.send(JSON.stringify({ from: who.id, m: message }));
  }

  async webSocketClose(socket) {
    this.left(socket);
  }

  async webSocketError(socket) {
    this.left(socket);
  }

  left(socket) {
    const who = socket.deserializeAttachment() || {};
    const host = this.ctx.getWebSockets("host").find((other) => other !== socket && other.readyState === WebSocket.OPEN);
    if (who.host) {
      if (host) return;
      // With the computer gone nothing of its service stays here.
      this.ctx.storage.kv.delete("last");
      this.toGuests({ host: false });
    } else if (host) {
      try { host.send(JSON.stringify({ gone: who.id, count: this.ctx.getWebSockets("guest").filter((other) => other !== socket).length })); } catch { /* it is leaving too */ }
    }
  }

  /** A room its computer has not opened for a month is forgotten, owner and all. */
  async alarm() {
    if (this.host()) return this.ctx.storage.setAlarm(Date.now() + MONTH);
    await this.ctx.storage.deleteAll();
  }
}
