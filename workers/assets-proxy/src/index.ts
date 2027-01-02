import { env } from "cloudflare:workers";
export { RelayRoom } from "./relay.ts";

const ALLOWED_RELAY_CODE = /^\/(?:play\/)?relay\/([23456789ABCDEFGHJKLMNPQRSTUVWXYZ]{4})$/i;

const ALLOWED_DESKTOP_PATH = /^\/(manifest\.json|[a-zA-Z0-9_-]+\.tar\.gz)$/;
const ALLOWED_WEB_STATIC: Record<string, { key: string; contentType: string; cache: string }> = {
	"/play/": {
		key: "web/index.html",
		contentType: "text/html; charset=utf-8",
		cache: "private, no-cache",
	},
	"/play/index.html": {
		key: "web/index.html",
		contentType: "text/html; charset=utf-8",
		cache: "private, no-cache",
	},
	"/play/loader.js": {
		key: "web/loader.js",
		contentType: "text/javascript; charset=utf-8",
		cache: "private, no-cache",
	},
	"/play/pkg/broforce-rs.js": {
		key: "web/pkg/broforce-rs.js",
		contentType: "text/javascript; charset=utf-8",
		cache: "private, no-cache",
	},
	"/play/pkg/broforce-rs_bg.wasm": {
		key: "web/pkg/broforce-rs_bg.wasm",
		contentType: "application/wasm",
		cache: "private, no-cache",
	},
};
const ALLOWED_WEB_SHADER = /^\/play\/assets\/shaders\/([a-zA-Z0-9_-]+\.(?:wgsl|wesl))$/;
const ALLOWED_WEB_PACK = /^\/play\/packs\/([a-zA-Z0-9_-]+\.tar\.gz)$/;
const ALLOWED_WEB_ASSET = /^\/play\/web-assets\/([a-z0-9_/-]+\.(?:ogg|rgba))$/;

const AUTH_COOKIE = "bf_auth";
const encoder = new TextEncoder();

async function constantTimeEqual(a: string, b: string): Promise<boolean> {
	const [hashA, hashB] = await Promise.all([
		crypto.subtle.digest("SHA-256", encoder.encode(a)),
		crypto.subtle.digest("SHA-256", encoder.encode(b)),
	]);
	return crypto.subtle.timingSafeEqual(hashA, hashB);
}

function extractBearerToken(header: string | null): string | null {
	if (!header) {
		return null;
	}
	const space = header.indexOf(" ");
	if (space === -1) {
		return null;
	}
	const scheme = header.slice(0, space);
	if (scheme.toLowerCase() !== "bearer") {
		return null;
	}
	const token = header.slice(space + 1).trim();
	return token.length > 0 ? token : null;
}

function extractCookieToken(header: string | null): string | null {
	if (!header) {
		return null;
	}
	for (const part of header.split(";")) {
		const idx = part.indexOf("=");
		if (idx === -1) continue;
		const name = part.slice(0, idx).trim();
		if (name === AUTH_COOKIE) {
			const raw = part.slice(idx + 1).trim();
			try {
				const decoded = decodeURIComponent(raw);
				return decoded.length > 0 ? decoded : null;
			} catch {
				return raw.length > 0 ? raw : null;
			}
		}
	}
	return null;
}

function authCookieHeader(token: string, isHttps: boolean): string {
	const secure = isHttps ? "; Secure" : "";
	return `${AUTH_COOKIE}=${encodeURIComponent(token)}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000${secure}`;
}

function escapeHtmlAttr(value: string): string {
	return value
		.replace(/&/g, "&amp;")
		.replace(/"/g, "&quot;")
		.replace(/</g, "&lt;")
		.replace(/>/g, "&gt;");
}

function forwardPlayParams(src: URLSearchParams, dst: URLSearchParams): void {
	for (const key of ["autostart", "join", "code", "host", "name", "online"]) {
		const val = src.get(key)?.trim();
		if (val) {
			dst.set(key, val);
		}
	}
}

function loginPageResponse(errorText = "", params?: URLSearchParams): Response {
	const errHtml = errorText
		? `<div style="color:#ff6b6b;font-size:13px;margin-top:8px">${errorText}</div>`
		: "";
	let hiddenInputs = "";
	if (params) {
		for (const key of ["autostart", "join", "code", "host", "name", "online"]) {
			const val = params.get(key)?.trim();
			if (val) {
				hiddenInputs += `\n  <input type="hidden" name="${key}" value="${escapeHtmlAttr(val)}" />`;
			}
		}
	}
	const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<meta name="referrer" content="no-referrer" />
<title>Broforce — Private Web Access</title>
<style>
*{box-sizing:border-box;margin:0;padding:0}
body{min-height:100vh;display:flex;align-items:center;justify-content:center;background:radial-gradient(circle at 50% 30%,#1d263b,#0a0c12 75%);color:#f4f1de;font-family:ui-monospace,SFMono-Regular,Menlo,monospace}
form{width:min(400px,90vw);padding:28px;background:rgba(12,16,26,.92);border:2px solid #ffcf33;display:flex;flex-direction:column;gap:14px;text-align:center}
h1{font-size:28px;letter-spacing:.14em;color:#ffcf33;text-shadow:0 3px 0 #8a1c1c}
p{font-size:12px;color:#9fb3c8}
input{padding:10px 12px;font:inherit;font-size:13px;background:#121621;color:#f4f1de;border:1px solid #4b5563}
button{padding:11px;font:inherit;font-weight:900;letter-spacing:.12em;background:#ffcf33;color:#0a0c12;border:none;cursor:pointer}
</style>
</head>
<body>
<form method="GET" action="/play">
  <h1>BROFORCE</h1>
  <p>Enter your invite token to launch the browser build</p>${hiddenInputs}
  <input type="password" name="token" placeholder="Invite token" required autofocus />
  <button type="submit">ENTER</button>
  ${errHtml}
</form>
</body>
</html>`;
	return new Response(html, {
		status: 401,
		headers: {
			"content-type": "text/html; charset=utf-8",
			"cache-control": "no-store",
			"x-content-type-options": "nosniff",
			"referrer-policy": "no-referrer",
		},
	});
}

function defaultContentType(key: string): string {
	if (key.endsWith(".json")) return "application/json; charset=utf-8";
	if (key.endsWith(".ogg")) return "audio/ogg";
	if (key.endsWith(".wasm")) return "application/wasm";
	if (key.endsWith(".js")) return "text/javascript; charset=utf-8";
	if (key.endsWith(".html")) return "text/html; charset=utf-8";
	if (key.endsWith(".wgsl") || key.endsWith(".wesl")) return "text/plain; charset=utf-8";
	if (key.endsWith(".rgba")) return "application/octet-stream";
	return "application/gzip";
}

function buildObjectHeaders(
	object: R2Object,
	key: string,
	contentTypeOverride?: string,
	cacheControl = "private, no-store",
): Headers {
	const headers = new Headers();
	object.writeHttpMetadata(headers);
	if (contentTypeOverride) {
		headers.set("content-type", contentTypeOverride);
	} else if (!headers.has("content-type")) {
		headers.set("content-type", defaultContentType(key));
	}
	headers.set("etag", object.httpEtag);
	headers.set("content-length", String(object.size));
	headers.set("accept-ranges", "bytes");
	headers.set("cache-control", cacheControl);
	headers.set("x-content-type-options", "nosniff");
	headers.set("referrer-policy", "no-referrer");
	return headers;
}

async function serveR2Object(
	request: Request,
	key: string,
	contentTypeOverride?: string,
	cacheControl = "private, no-store",
): Promise<Response> {
	if (request.method === "HEAD") {
		const head = await env.ASSETS_BUCKET.head(key);
		if (!head) {
			return new Response("Not Found\n", {
				status: 404,
				headers: { "cache-control": "no-store" },
			});
		}
		return new Response(null, {
			status: 200,
			headers: buildObjectHeaders(head, key, contentTypeOverride, cacheControl),
		});
	}

	const rangeHeader = request.headers.get("range");
	const object = await env.ASSETS_BUCKET.get(
		key,
		rangeHeader ? { range: request.headers } : undefined,
	);
	if (!object) {
		return new Response("Not Found\n", {
			status: 404,
			headers: { "cache-control": "no-store" },
		});
	}

	const headers = buildObjectHeaders(object, key, contentTypeOverride, cacheControl);
	let status = 200;
	if (rangeHeader && object.range) {
		const range = object.range;
		let start = 0;
		let end = object.size - 1;
		if ("offset" in range && range.offset !== undefined) {
			start = range.offset;
			if (range.length !== undefined) {
				end = Math.min(object.size - 1, start + range.length - 1);
			}
		} else if ("suffix" in range && range.suffix !== undefined) {
			start = Math.max(0, object.size - range.suffix);
		}
		const length = Math.max(0, end - start + 1);
		headers.set("content-range", `bytes ${start}-${end}/${object.size}`);
		headers.set("content-length", String(length));
		status = 206;
	}

	return new Response(object.body, { status, headers });
}

export default {
	async fetch(request: Request): Promise<Response> {
		if (request.method !== "GET" && request.method !== "HEAD") {
			return new Response("Method Not Allowed\n", {
				status: 405,
				headers: {
					allow: "GET, HEAD",
					"cache-control": "no-store",
				},
			});
		}

		const expectedToken = env.ASSETS_TOKEN?.trim();
		if (!expectedToken) {
			return new Response("Asset proxy token is not configured\n", {
				status: 503,
				headers: { "cache-control": "no-store" },
			});
		}

		const url = new URL(request.url);
		const pathname = url.pathname;

		// 0) Global Cloudflare Durable Object WebSocket Relay (`/relay/<CODE>?role=host|client`).
		//    Authenticated via Bearer token (Desktop) or HttpOnly `bf_auth` cookie (Browser WASM).
		const relayMatch = ALLOWED_RELAY_CODE.exec(pathname);
		if (relayMatch) {
			const candidate =
				extractBearerToken(request.headers.get("authorization")) ??
				extractCookieToken(request.headers.get("cookie"));
			const authorized =
				candidate !== null && (await constantTimeEqual(candidate, expectedToken));
			if (!authorized) {
				return new Response("Unauthorized\n", {
					status: 401,
					headers: { "cache-control": "no-store" },
				});
			}
			const code = relayMatch[1].toUpperCase();
			const stub = env.RELAY_ROOM.get(env.RELAY_ROOM.idFromName(code));
			return stub.fetch(request);
		}

		// 1) Private Browser WASM routes (`/play` and `/play/*`) authenticated via
		//    HttpOnly cookie (bootstrapped from `/play?token=<SECRET>`) or Bearer header.
		if (pathname === "/play" || pathname.startsWith("/play/")) {
			const queryToken = url.searchParams.get("token")?.trim() || null;
			if (queryToken) {
				if (!(await constantTimeEqual(queryToken, expectedToken))) {
					return loginPageResponse("Invalid invite token.", url.searchParams);
				}
				const redirectUrl = new URL("/play/", url);
				forwardPlayParams(url.searchParams, redirectUrl.searchParams);
				return new Response(null, {
					status: 302,
					headers: {
						location: redirectUrl.pathname + redirectUrl.search,
						"set-cookie": authCookieHeader(expectedToken, url.protocol === "https:"),
						"cache-control": "no-store",
						"referrer-policy": "no-referrer",
					},
				});
			}

			const candidate =
				extractBearerToken(request.headers.get("authorization")) ??
				extractCookieToken(request.headers.get("cookie"));
			const authorized =
				candidate !== null && (await constantTimeEqual(candidate, expectedToken));
			if (!authorized) {
				if (pathname === "/play" || pathname === "/play/" || pathname === "/play/index.html") {
					return loginPageResponse("", url.searchParams);
				}
				return new Response("Unauthorized\n", {
					status: 401,
					headers: { "cache-control": "no-store" },
				});
			}

			if (pathname === "/play") {
				const redirectUrl = new URL("/play/", url);
				forwardPlayParams(url.searchParams, redirectUrl.searchParams);
				return new Response(null, {
					status: 302,
					headers: {
						location: redirectUrl.pathname + redirectUrl.search,
						"cache-control": "no-store",
					},
				});
			}

			const staticEntry = ALLOWED_WEB_STATIC[pathname];
			if (staticEntry) {
				return serveR2Object(
					request,
					staticEntry.key,
					staticEntry.contentType,
					staticEntry.cache,
				);
			}

			const shaderMatch = ALLOWED_WEB_SHADER.exec(pathname);
			if (shaderMatch) {
				return serveR2Object(
					request,
					`web/assets/shaders/${shaderMatch[1]}`,
					"text/plain; charset=utf-8",
					"private, no-cache",
				);
			}

			const packMatch = ALLOWED_WEB_PACK.exec(pathname);
			if (packMatch) {
				// Reuse the existing root R2 pack object — zero duplicate storage!
				return serveR2Object(
					request,
					packMatch[1],
					"application/gzip",
					"private, max-age=604800",
				);
			}

			const assetMatch = ALLOWED_WEB_ASSET.exec(pathname);
			if (assetMatch && !assetMatch[1].includes("..")) {
				const rel = assetMatch[1];
				const ct = rel.endsWith(".ogg") ? "audio/ogg" : "application/octet-stream";
				return serveR2Object(
					request,
					`web/web-assets/${rel}`,
					ct,
					"private, max-age=604800, immutable",
				);
			}

			return new Response("Not Found\n", {
				status: 404,
				headers: { "cache-control": "no-store" },
			});
		}

		// 2) Existing Desktop Bearer-token asset pack routes (`/manifest.json`, `/<pack>.tar.gz`).
		const providedToken = extractBearerToken(
			request.headers.get("authorization"),
		);
		if (
			!providedToken ||
			!(await constantTimeEqual(providedToken, expectedToken))
		) {
			return new Response("Unauthorized\n", {
				status: 401,
				headers: {
					"www-authenticate": 'Bearer realm="broforce-assets"',
					"cache-control": "no-store",
				},
			});
		}

		const match = ALLOWED_DESKTOP_PATH.exec(pathname);
		if (!match) {
			return new Response("Not Found\n", {
				status: 404,
				headers: { "cache-control": "no-store" },
			});
		}
		return serveR2Object(request, match[1]);
	},
} satisfies ExportedHandler;
