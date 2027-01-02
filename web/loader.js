import init, {
  push_clipboard_paste,
  register_vfs_file,
  start_game,
  vfs_file_count,
} from "./pkg/broforce-rs.js";

// Track every WebAudio AudioContext created by Bevy/cpal so browser autoplay
// locks are reliably resumed on the first click or keypress across Chrome/Safari/Firefox.
const trackedAudioContexts = [];
for (const ctorName of ["AudioContext", "webkitAudioContext"]) {
  const NativeCtor = window[ctorName];
  if (typeof NativeCtor === "function" && !NativeCtor.__bfWrapped) {
    const Wrapped = function (...args) {
      const ctx = new NativeCtor(...args);
      trackedAudioContexts.push(ctx);
      return ctx;
    };
    Wrapped.prototype = NativeCtor.prototype;
    Wrapped.__bfWrapped = true;
    window[ctorName] = Wrapped;
  }
}

function resumeAllAudio() {
  for (const ctx of trackedAudioContexts) {
    if (ctx && ctx.state === "suspended") {
      ctx.resume().catch(() => {});
    }
  }
}
for (const ev of ["pointerdown", "keydown", "touchstart"]) {
  window.addEventListener(ev, resumeAllAudio, { passive: true });
}

const CACHE_NAME = "broforce-rs-web-v1";
const REQUIRED_PACKS = ["base.tar.gz", "biomes_weather.tar.gz", "world_map.tar.gz"];
const BACKGROUND_PACKS = [
  { file: "cutscenes_credits.tar.gz", label: "Cutscenes & Credits" },
];

const barEl = document.getElementById("bar");
const statusEl = document.getElementById("status");
const errorEl = document.getElementById("error");
const bootEl = document.getElementById("boot");
const playBtn = document.getElementById("play-btn");
const badgeEl = document.getElementById("bg-badge");
const canvasEl = document.getElementById("broforce-canvas");
const toolbarEl = document.getElementById("toolbar");
const fsBtn = document.getElementById("fs-btn");
const controlsBtn = document.getElementById("controls-btn");
const controlsPanel = document.getElementById("controls-panel");

const params = new URLSearchParams(window.location.search);
const packsBase = (params.get("packs") || "./packs").replace(/\/+$/, "");
const authToken = params.get("token") || "";
const autoStart = params.get("autostart") === "1";
const joinTarget = (params.get("code") || params.get("join") || "").trim();
const hostRoom = params.get("host") === "1";

let wasmReady = false;
window.addEventListener("paste", (ev) => {
  if (!wasmReady) return;
  const text = ev.clipboardData?.getData("text/plain");
  if (text) {
    push_clipboard_paste(text);
  }
});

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

async function readResponseWithProgress(resp, onProgress) {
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

async function fetchArrayBuffer(url, onProgress, useCache) {
  const cache = useCache && "caches" in window ? await caches.open(CACHE_NAME) : null;
  if (cache) {
    const cached = await cache.match(url);
    if (cached) {
      return readResponseWithProgress(cached, onProgress);
    }
  }
  const netResp = await fetch(url, {
    credentials: "same-origin",
    headers: buildHeaders(),
  });
  if (!netResp.ok) {
    throw new Error(`HTTP ${netResp.status} fetching ${url}`);
  }
  const contentType = netResp.headers.get("content-type") || "application/octet-stream";
  const bytes = await readResponseWithProgress(netResp, onProgress);
  if (cache) {
    // Store after streaming completes so progress updates immediately from byte 1
    // without buffering a duplicate stream clone in memory.
    cache
      .put(
        url,
        new Response(bytes, {
          status: 200,
          headers: {
            "content-type": contentType,
            "content-length": String(bytes.byteLength),
          },
        }),
      )
      .catch(() => {});
  }
  return bytes;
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
  const gz = await fetchArrayBuffer(
    url,
    (loaded, total) => progressTracker(packName, loaded, total),
    true,
  );
  const tar = await gunzip(gz);
  return unpackTarIntoVfs(tar);
}

async function loadBackgroundPacks() {
  for (const { file, label } of BACKGROUND_PACKS) {
    try {
      badgeEl.style.display = "block";
      badgeEl.textContent = `Loading ${label}...`;
      await loadPack(file, (_name, loaded, total) => {
        const mb = (loaded / 1048576).toFixed(1);
        const tot = (total / 1048576).toFixed(1);
        badgeEl.textContent = `Caching ${label}: ${mb} / ${tot} MB`;
      });
    } catch (err) {
      console.warn(`Optional pack ${file} skipped:`, err);
    }
  }
  badgeEl.textContent = "All campaign packs cached";
  setTimeout(() => {
    badgeEl.style.display = "none";
  }, 2500);
}

function wireToolbar() {
  toolbarEl.style.display = "flex";
  fsBtn.addEventListener("click", () => {
    if (!document.fullscreenElement) {
      document.documentElement.requestFullscreen?.().catch(() => {});
    } else {
      document.exitFullscreen?.().catch(() => {});
    }
    canvasEl.focus();
  });
  document.addEventListener("fullscreenchange", () => {
    fsBtn.textContent = document.fullscreenElement ? "EXIT FULLSCREEN" : "FULLSCREEN";
    canvasEl.focus();
  });
  controlsBtn.addEventListener("click", () => {
    const shown = controlsPanel.classList.toggle("visible");
    toolbarEl.classList.toggle("open", shown);
    canvasEl.focus();
  });
  canvasEl.addEventListener("pointerdown", () => {
    if (controlsPanel.classList.contains("visible")) {
      controlsPanel.classList.remove("visible");
      toolbarEl.classList.remove("open");
    }
    canvasEl.focus();
  });
}

function waitForUserGesture() {
  if (autoStart) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    playBtn.style.display = "inline-block";
    playBtn.focus();
    const done = (ev) => {
      if (ev && ev.type === "keydown" && (ev.metaKey || ev.ctrlKey || ev.altKey)) {
        return;
      }
      playBtn.removeEventListener("click", done);
      window.removeEventListener("keydown", done);
      resolve();
    };
    playBtn.addEventListener("click", done);
    window.addEventListener("keydown", done);
  });
}

async function boot() {
  try {
    setStatus("Downloading WebAssembly engine & core assets...", 4);
    const state = new Map();
    const updateBar = (name, loaded, total) => {
      state.set(name, { loaded, total });
      let sumL = 0;
      let sumT = 0;
      for (const v of state.values()) {
        sumL += v.loaded;
        sumT += v.total;
      }
      const pct = sumT > 0 ? 5 + (sumL / sumT) * 80 : 20;
      setStatus(
        `Downloading engine & core packs... ${(sumL / 1048576).toFixed(1)} / ${(sumT / 1048576).toFixed(1)} MB`,
        pct,
      );
    };

    const [wasmBytes, flagShadows, ...gzPacks] = await Promise.all([
      fetchArrayBuffer("./pkg/broforce-rs_bg.wasm", (l, t) => updateBar("wasm", l, t), false),
      fetchArrayBuffer("./web-assets/cutscenes/flag_shadows.rgba", null, true).catch(() => null),
      ...REQUIRED_PACKS.map(async (pack) => {
        const url = `${packsBase}/${pack}`;
        const gz = await fetchArrayBuffer(url, (l, t) => updateBar(pack, l, t), true);
        return { pack, gz };
      }),
    ]);

    setStatus("Compiling WebAssembly module...", 87);
    await init({ module_or_path: wasmBytes.buffer });
    wasmReady = true;

    setStatus("Unpacking assets into browser VFS...", 91);
    if (flagShadows) {
      register_vfs_file("cutscenes/flag_shadows.rgba", flagShadows);
    }
    for (const { pack, gz } of gzPacks) {
      setStatus(`Unpacking ${pack}...`, 95);
      const tar = await gunzip(gz);
      unpackTarIntoVfs(tar);
    }

    // Begin caching World Map & Cutscenes immediately in the background even while
    // waiting for the user's click/keypress so they are ready sooner.
    loadBackgroundPacks();

    const readyMsg = hostRoom
      ? `Ready (${vfs_file_count()} assets loaded) — click or press any key to open cloud room`
      : joinTarget
        ? `Ready (${vfs_file_count()} assets loaded) — click or press any key to join room`
        : `Ready (${vfs_file_count()} assets loaded) — click or press any key`;
    setStatus(readyMsg, 100);
    await waitForUserGesture();

    resumeAllAudio();
    bootEl.classList.add("hidden");
    wireToolbar();
    canvasEl.focus();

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
    playBtn.style.display = "none";
    setStatus("Failed to boot Broforce WASM", 0);
    errorEl.textContent = String(err && err.stack ? err.stack : err);
  }
}

boot();
