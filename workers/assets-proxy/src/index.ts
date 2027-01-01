import { env } from "cloudflare:workers";

const ALLOWED_PATH = /^\/(manifest\.json|[a-zA-Z0-9_-]+\.tar\.gz)$/;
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

function defaultContentType(key: string): string {
	return key.endsWith(".json")
		? "application/json; charset=utf-8"
		: "application/gzip";
}

function buildObjectHeaders(object: R2Object, key: string): Headers {
	const headers = new Headers();
	object.writeHttpMetadata(headers);
	if (!headers.has("content-type")) {
		headers.set("content-type", defaultContentType(key));
	}
	headers.set("etag", object.httpEtag);
	headers.set("content-length", String(object.size));
	headers.set("accept-ranges", "bytes");
	headers.set("cache-control", "private, no-store");
	headers.set("x-content-type-options", "nosniff");
	return headers;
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

		const url = new URL(request.url);
		const match = ALLOWED_PATH.exec(url.pathname);
		if (!match) {
			return new Response("Not Found\n", {
				status: 404,
				headers: { "cache-control": "no-store" },
			});
		}
		const key = match[1];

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
				headers: buildObjectHeaders(head, key),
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

		const headers = buildObjectHeaders(object, key);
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
	},
} satisfies ExportedHandler;
