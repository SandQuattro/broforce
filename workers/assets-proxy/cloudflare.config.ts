import { bindings, defineConfig, exports } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };

export default defineConfig({
	worker: {
		name: "broforce-assets",
		compatibilityDate: "2026-10-19",
		entrypoint,
		env: {
			ASSETS_BUCKET: bindings.r2({ name: "broforce-assets" }),
			ASSETS_TOKEN: bindings.secret(),
			RELAY_ROOM: bindings.durableObject({
				worker: "broforce-assets",
				exportName: "RelayRoom",
			}),
		},
		exports: {
			RelayRoom: exports.durableObject({ storage: "sqlite" }),
		},
	},
});
