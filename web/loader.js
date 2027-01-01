import init, { register_vfs_file, start_game, vfs_file_count } from "./pkg/broforce-rs.js";

const CACHE_NAME = "broforce-rs-web-v1";
const REQUIRED_PACKS = ["base.tar.gz", "biomes_weather.tar.gz"];
const BACKGROUND_PACKS = ["world_map.tar.gz", "cutscenes_credits.tar.gz"];

const barEl = document.getElementById("bar");
const statusEl = document.getElementById("status");
const errorEl = document.getElementById("error");
const bootEl = document.getElementById("boot");
const badgeEl = document.getElementById("bg-badge");
const canvasEl = document.getElementById("broforce-canvas");

const params = new URLSearchParams(window.location.search);
const packsBase = (params.get("packs") || "./packs").replace(/\/+$/, "");
const authToken = params.get("token") || "";

function setStatus(text, pct) {
  statusEl.textContent = text;
  if (typeof pct === "number") {
    barEl.style.width = `${Math.max(0, Math.min(100, pct)).toFixed(1)}%`;
  }
}

function buildHeaders() {
  const headers = {};
  if (authToken) {
    headers["Authorization"] = authToken.includes(" ") ? authToken : `Bearer ${authToken}`;
  }
  return headers;
}

async function fetchCachedArrayBuffer(url, onProgress) {
  const cache = "caches" in window ? await caches.open(CACHE_NAME) : null;
  let resp = cache ? await cache.match(url) : null;
  if (!resp) {
    const netResp = await fetch(url, { headers: buildHeaders() });
    if (!netResp.ok) {
      throw new Error(`HTTP ${netResp.status} fetching ${url}`);
    }
    if (cache) {
      await cache.put(url, netResp.clone());
    }
    resp = netResp;
  }

  const total = Number(resp.headers.get("content-length") || 0);
  if (!resp.body || !onProgress) {
    const buf = await resp.arrayBuffer();
    if (onProgress) onProgress(buf.byteLength, total || buf.byteLength);
    return new Uint8Array(buf);
  }

  const reader = resp.body.getReader();
  const chunks = [];
  let loaded = 0;
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    loaded += value.byteLength;
    onProgress(loaded, total || loaded);
  }
  const out = new Uint8Array(loaded);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

async function gunzip(bytes) {
  const ds = new DecompressionStream("gzip");
  const writer = ds.writable.getWriter();
  writer.write(bytes);
  writer.close();
  const buf = await new Response(ds.readable).arrayBuffer();
  return new Uint8Array(buf);
}

function decodeCString(bytes, start, len) {
  let end = start;
  const max = start + len;
  while (end < max && bytes[end] !== 0) end++;
  return new TextDecoder().decode(bytes.subarray(start, end));
}

function unpackTarIntoVfs(tarBytes) {
  let offset = 0;
  let files = 0;
  const total = tarBytes.byteLength;
  while (offset + 512 <= total) {
    // Two zero blocks signal end of archive.
    let allZero = true;
    for (let i = 0; i < 512; i++) {
      if (tarBytes[offset + i] !== 0) {
        allZero = false;
        break;
      }
    }
    if (allZero) break;

    const name = decodeCString(tarBytes, offset, 100);
    const sizeOct = decodeCString(tarBytes, offset + 124, 12).trim();
    const typeFlag = tarBytes[offset + 156];
    const prefix = decodeCString(tarBytes, offset + 345, 155);
    const size = parseInt(sizeOct || "0", 8) || 0;
    const fullPath = prefix ? `${prefix}/${name}` : name;

    offset += 512;
    if ((typeFlag === 0 || typeFlag === 48) && fullPath && size >= 0) {
      const slice = tarBytes.subarray(offset, offset + size);
      register_vfs_file(fullPath, slice);
      files++;
    }
    const padded = Math.ceil(size / 512) * 512;
    offset += padded;
  }
  return files;
}

async function loadPack(packName, progressTracker) {
  const url = `${packsBase}/${packName}`;
  const gz = await fetchCachedArrayBuffer(url, (loaded, total) => {
    progressTracker(packName, loaded, total);
  });
  const tar = await gunzip(gz);
  return unpackTarIntoVfs(tar);
}

async function loadBackgroundPacks() {
  for (const pack of BACKGROUND_PACKS) {
    try {
      badgeEl.style.display = "block";
      badgeEl.textContent = `Streaming ${pack}...`;
      await loadPack(pack, (name, loaded, total) => {
        const mb = (loaded / 1048576).toFixed(1);
        const tot = (total / 1048576).toFixed(1);
        badgeEl.textContent = `Streaming ${name}: ${mb} / ${tot} MB`;
      });
    } catch (err) {
      console.warn(`Optional pack ${pack} skipped:`, err);
    }
  }
  badgeEl.style.display = "none";
}

async function boot() {
  try {
    setStatus("Loading WebAssembly module & core packs...", 5);
    const state = new Map();
    const updateBar = (name, loaded, total) => {
      state.set(name, { loaded, total });
      let sumL = 0;
      let sumT = 0;
      for (const v of state.values()) {
        sumL += v.loaded;
        sumT += v.total;
      }
      const pct = sumT > 0 ? 10 + (sumL / sumT) * 75 : 25;
      setStatus(
        `Downloading core assets... ${(sumL / 1048576).toFixed(1)} / ${(sumT / 1048576).toFixed(1)} MB`,
        pct,
      );
    };

    const [, flagShadows, ...gzPacks] = await Promise.all([
      init(),
      fetchCachedArrayBuffer("./web-assets/cutscenes/flag_shadows.rgba").catch(() => null),
      ...REQUIRED_PACKS.map(async (pack) => {
        const url = `${packsBase}/${pack}`;
        const gz = await fetchCachedArrayBuffer(url, (l, t) => updateBar(pack, l, t));
        return { pack, gz };
      }),
    ]);

    setStatus("Unpacking assets into browser VFS...", 88);
    if (flagShadows) {
      register_vfs_file("cutscenes/flag_shadows.rgba", flagShadows);
    }
    for (const { pack, gz } of gzPacks) {
      setStatus(`Unpacking ${pack}...`, 92);
      const tar = await gunzip(gz);
      unpackTarIntoVfs(tar);
    }

    setStatus(`Starting Broforce (${vfs_file_count()} files ready)...`, 99);
    bootEl.classList.add("hidden");
    canvasEl.focus();

    // Start background streaming of World Map & Cutscenes without blocking play.
    loadBackgroundPacks();

    try {
      start_game();
    } catch (err) {
      // winit on wasm32 throws a control-flow sentinel exception ("Using exceptions for control flow").
      const msg = String(err || "");
      if (!msg.includes("Using exceptions for control flow")) {
        throw err;
      }
    }
  } catch (err) {
    console.error(err);
    bootEl.classList.remove("hidden");
    setStatus("Failed to boot Broforce WASM", 0);
    errorEl.textContent = String(err && err.stack ? err.stack : err);
  }
}

boot();
