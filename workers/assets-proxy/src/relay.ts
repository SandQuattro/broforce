import { DurableObject } from "cloudflare:workers";

const MAX_BATCH_BYTES = 32_768;
const MAX_FRAME_BYTES = 2048;
const BROADCAST_SLOT = 0xff;
const CLIENT_SLOTS = [1, 2, 3] as const;

// Standard `platformer_core::net::wire::PacketFrame` for `Channel::Bye` (15 bytes):
// magic "PCN\x01", channel=7 (Bye), session_id=0, ignore_session=1, seq=0, chunk_idx=0, chunk_total=1
const SYNTHETIC_BYE_FRAME = new Uint8Array([
	0x50, 0x43, 0x4e, 0x01, 7, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0,
]);

interface PeerAttachment {
	role: "host" | "client";
	slot: number;
}

function makeSingleRecordBatch(peerSlot: number, frame: Uint8Array): Uint8Array {
	const out = new Uint8Array(3 + frame.byteLength);
	out[0] = peerSlot & 0xff;
	out[1] = frame.byteLength & 0xff;
	out[2] = (frame.byteLength >> 8) & 0xff;
	out.set(frame, 3);
	return out;
}

function concatChunks(chunks: Uint8Array[], totalBytes: number): Uint8Array {
	const out = new Uint8Array(totalBytes);
	let offset = 0;
	for (const chunk of chunks) {
		out.set(chunk, offset);
		offset += chunk.byteLength;
	}
	return out;
}

/**
 * Hibernating WebSocket relay room (1 Durable Object instance per 4-char room code).
 *
 * Wire format (both directions): one binary WebSocket message carries 1+ records:
 *   `[peer_slot: u8][len_lo: u8][len_hi: u8][PacketFrame bytes...]`
 * - Client -> Relay -> Host: Relay overwrites `peer_slot` with the authenticated client slot (1..=3).
 * - Host -> Relay -> Client: `peer_slot` is target client slot (1..=3) or `0xFF` (broadcast);
 *   Relay regroups records per recipient client (with `peer_slot = 0` = Host) into 1 WS message.
 */
export class RelayRoom extends DurableObject {
	async fetch(request: Request): Promise<Response> {
		const upgrade = request.headers.get("upgrade");
		if (!upgrade || upgrade.toLowerCase() !== "websocket") {
			return new Response("Upgrade Required\n", {
				status: 426,
				headers: { "cache-control": "no-store" },
			});
		}

		const url = new URL(request.url);
		const role = url.searchParams.get("role");

		if (role === "host") {
			const existingHosts = this.ctx.getWebSockets("host");
			if (existingHosts.length > 0) {
				return new Response("ROOM CODE IN USE\n", {
					status: 409,
					headers: { "cache-control": "no-store" },
				});
			}
			const pair = new WebSocketPair();
			const [client, server] = Object.values(pair);
			this.ctx.acceptWebSocket(server, ["host"]);
			server.serializeAttachment({ role: "host", slot: 0 } satisfies PeerAttachment);
			return new Response(null, { status: 101, webSocket: client });
		}

		if (role === "client") {
			const hosts = this.ctx.getWebSockets("host");
			if (hosts.length === 0) {
				return new Response("ROOM NOT FOUND\n", {
					status: 404,
					headers: { "cache-control": "no-store" },
				});
			}
			let freeSlot: number | null = null;
			for (const slot of CLIENT_SLOTS) {
				if (this.ctx.getWebSockets(`client:${slot}`).length === 0) {
					freeSlot = slot;
					break;
				}
			}
			if (freeSlot === null) {
				return new Response("ROOM FULL\n", {
					status: 409,
					headers: { "cache-control": "no-store" },
				});
			}
			const pair = new WebSocketPair();
			const [client, server] = Object.values(pair);
			this.ctx.acceptWebSocket(server, ["client", `client:${freeSlot}`]);
			server.serializeAttachment({ role: "client", slot: freeSlot } satisfies PeerAttachment);
			return new Response(null, { status: 101, webSocket: client });
		}

		return new Response("INVALID ROLE\n", {
			status: 400,
			headers: { "cache-control": "no-store" },
		});
	}

	async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
		if (!(message instanceof ArrayBuffer)) {
			return;
		}
		if (message.byteLength < 3 || message.byteLength > MAX_BATCH_BYTES) {
			return;
		}
		const att = ws.deserializeAttachment() as PeerAttachment | null;
		if (!att) {
			return;
		}

		const data = new Uint8Array(message);

		if (att.role === "client") {
			const hosts = this.ctx.getWebSockets("host");
			if (hosts.length === 0) {
				try {
					ws.close(4004, "Host disconnected");
				} catch {
					// ignore
				}
				return;
			}
			// Stamp every record in this client batch with the verified sender slot (1..=3).
			const stamped = new Uint8Array(data.byteLength);
			stamped.set(data);
			let offset = 0;
			while (offset + 3 <= stamped.byteLength) {
				const frameLen = stamped[offset + 1] | (stamped[offset + 2] << 8);
				if (frameLen === 0 || frameLen > MAX_FRAME_BYTES || offset + 3 + frameLen > stamped.byteLength) {
					return;
				}
				stamped[offset] = att.slot & 0xff;
				offset += 3 + frameLen;
			}
			if (offset !== stamped.byteLength) {
				return;
			}
			try {
				hosts[0].send(stamped);
			} catch {
				// host socket closing
			}
			return;
		}

		// Host -> Clients: demux records into at most 1 outbound batch per connected client slot.
		const perSlotChunks: Record<number, Uint8Array[]> = { 1: [], 2: [], 3: [] };
		const perSlotBytes: Record<number, number> = { 1: 0, 2: 0, 3: 0 };

		let offset = 0;
		while (offset + 3 <= data.byteLength) {
			const targetSlot = data[offset];
			const frameLen = data[offset + 1] | (data[offset + 2] << 8);
			if (frameLen === 0 || frameLen > MAX_FRAME_BYTES || offset + 3 + frameLen > data.byteLength) {
				break;
			}
			const record = new Uint8Array(3 + frameLen);
			record[0] = 0; // From Host (slot 0)
			record[1] = data[offset + 1];
			record[2] = data[offset + 2];
			record.set(data.subarray(offset + 3, offset + 3 + frameLen), 3);

			if (targetSlot === BROADCAST_SLOT) {
				for (const slot of CLIENT_SLOTS) {
					perSlotChunks[slot].push(record);
					perSlotBytes[slot] += record.byteLength;
				}
			} else if (targetSlot >= 1 && targetSlot <= 3) {
				perSlotChunks[targetSlot].push(record);
				perSlotBytes[targetSlot] += record.byteLength;
			}
			offset += 3 + frameLen;
		}

		for (const slot of CLIENT_SLOTS) {
			const total = perSlotBytes[slot];
			if (total === 0) continue;
			const clients = this.ctx.getWebSockets(`client:${slot}`);
			if (clients.length === 0) continue;
			const batch =
				perSlotChunks[slot].length === 1
					? perSlotChunks[slot][0]
					: concatChunks(perSlotChunks[slot], total);
			for (const clientWs of clients) {
				try {
					clientWs.send(batch);
				} catch {
					// ignore closing client socket
				}
			}
		}
	}

	async webSocketClose(ws: WebSocket): Promise<void> {
		this.handlePeerGone(ws);
	}

	async webSocketError(ws: WebSocket): Promise<void> {
		this.handlePeerGone(ws);
	}

	private handlePeerGone(ws: WebSocket): void {
		const att = ws.deserializeAttachment() as PeerAttachment | null;
		if (!att) return;

		if (att.role === "host") {
			for (const clientWs of this.ctx.getWebSockets("client")) {
				try {
					clientWs.close(4001, "Host closed room");
				} catch {
					// ignore
				}
			}
			return;
		}

		// Notify the Host immediately with a synthetic Channel::Bye frame for this client slot.
		const hosts = this.ctx.getWebSockets("host");
		if (hosts.length > 0) {
			const byeBatch = makeSingleRecordBatch(att.slot, SYNTHETIC_BYE_FRAME);
			try {
				hosts[0].send(byeBatch);
			} catch {
				// ignore
			}
		}
	}
}
