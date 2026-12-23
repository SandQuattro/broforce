# Unity Inspector MCP — Runtime Inspection of Original Broforce

Source: https://github.com/Broforce-Modding/unity-inspector-mcp

The tool consists of two parts:
- **Unity Inspector Mod** — a C# mod for the original Unity build of Broforce
  (loaded via Unity Mod Manager) that runs a TCP server on `127.0.0.1:9999`.
- **unity-inspector-mcp** — a Node.js MCP server (`wrapper.js`) that talks to
  the mod over TCP and exposes inspection and game-control tools to the agent.

The MCP works **only with the original Broforce**, not with our Rust/Bevy
build. For this project it serves as a live reference source: we can read final
`Transform`/`SpriteSM`/`MonoBehaviour` values, capture frames, and run C#
in-process.

## What Is Installed on This Machine

- Standalone UMM profile (without r2modman):
  `/Users/sand/.local/share/broforce-mods/profile`
  - `UMM/Core/UnityModManager.dll` — UMM fork 1.1.0;
  - `UMM/Mods/RocketLib/` — RocketLib 2.4.3;
  - `UMM/Mods/Unity Inspector Mod/` — built from `BroforceMods` source:
    `Unity Inspector Mod.dll` + `Info.json` + `mcs.dll`;
  - `doorstop_libs/libdoorstop_x64.dylib` — Unity Doorstop 4.4.1 for macOS
    (the Thunderstore UMM package ships only a Linux `.so`);
  - `run_umm.sh` — launches the game with Doorstop injection.
- Sources and server: `/Users/sand/.local/share/broforce-mods/`
  (`unity-inspector-mcp/`, `unity-mod-manager/`, `BroforceMods/`).
- Modded original launch script:
  `/Users/sand/.local/share/broforce-mods/launch_modded.sh`.
- Quick CLI wrapper for invoking a single tool without an MCP client:
  ```bash
  node /Users/sand/.local/share/broforce-mods/call.mjs <tool> '<json-params>'
  # example:
  node /Users/sand/.local/share/broforce-mods/call.mjs inspect_component \
    '{"instanceId":-45484,"componentType":"Transform"}'
  ```
- Mod token is created in `Application.persistentDataPath`:
  `~/Library/Application Support/com.FreeLives.Broforce/unity-inspector-9999.token`
  (regenerated on every mod server startup; path passed to MCP via
  `UNITY_INSPECTOR_TOKEN_FILE`).
- Log when launched via `launch_modded.sh`:
  `/Users/sand/.local/share/broforce-mods/profile/launch.log`
  (passed via `UNITY_INSPECTOR_LOG`).

### MCP Configuration in T3 Code

The `unity-inspector` server is registered via `t3_mcp_server_update`:
- command: `node`
- args: `["/Users/sand/.local/share/broforce-mods/unity-inspector-mcp/wrapper.js"]`
- env:
  - `UNITY_INSPECTOR_PORT=9999`
  - `UNITY_INSPECTOR_TOKEN_FILE=/Users/sand/Library/Application Support/com.FreeLives.Broforce/unity-inspector-9999.token`
  - `UNITY_INSPECTOR_LOG=/Users/sand/.local/share/broforce-mods/profile/launch.log`
  - `BROFORCE_LAUNCH_CMD=/Users/sand/.local/share/broforce-mods/launch_modded.sh`

After registration, MCP tools appear for the agent in a new session or after
reconnecting MCP. If a client has not picked up the server, use `call.mjs` or
`node unity-inspector-mcp/run-script.js` as a fallback.

## Useful Tools

- `ping`, `game_state` — connectivity and current scene/level/players.
- `list_gameobjects`, `query_gameobjects` — find objects by name/type
  (`namePattern: "*Cage*"`, `componentType: "SpriteSM"`).
- `inspect_gameobject`, `inspect_component` (`memberPath` reads a single field) —
  `Transform.position/localPosition/localScale`, `SpriteSM`
  (`offset`, `pixelDimensions`, `lowerLeftPixel`, `vertices`, `texture`), and
  fields on `Cage`, `RescueBro`, `Satan`, `Mook`, `CheckPoint`, `ReactionBubble`.
- `execute_code`, `execute_script` — run C# in-process (dumps, assertions,
  temporary patches).
- `modify_component` — temporarily move/hide/edit a field to verify which
  sprite/component renders what.
- `take_screenshot` — capture the game window (including highlights/backdrop).
- `teleport_player`, `set_player_health`, `go_to_level`, `restart_level`,
  `simulate_input`, `set_game_speed` — scenario reproduction.
- `list_campaigns` — list campaigns; our level is `campaignIndex: 0`
  (`WM_Intro(mouse)`), `levelIndex: 0`.
- `list_enemies`, `trace_spawns`, `spawn_entity` — enemies and spawns.
- `capture_animations` — PNG strips of animation states.
- `read_log` — game/UMM log output.

## What Live Inspection Has Already Revealed

Verified on the running modded original, level `WM_Intro(mouse)`:

- `CageBig(Clone)` (cage at `(880, 176)`):
  - `Transform.localPosition = (880, 176, 5)`, `localScale = (1,1,1)`;
  - `SpriteSM.offset = (8, -8, -15)` — z-offset confirms that `CageBig` bars
    draw **in front of** Hobro.
- `Hobro` inside the cage:
  - `localPosition = (8, -22)`, world `(888, 154)`;
  - `SpriteSM.offset = (0, 15)`, `pixelDimensions = (32, 32)`;
  - `RescueBro.heroType = "Rambro"`, `spritePixelWidth/Height = 32`;
  - feet stand on the bottom rail of the cage (`WallBottom`, local y `-23`),
    not on the middle crossbar.
- `SaveMe` — separate child GameObject of Hobro:
  - at rest `isActive = false`; `ReactionBubble.life = 0.6`,
    `animatedRestFrame = 17`, `animatedFinishFrame = 23`;
  - local position `(1, 20)` relative to Hobro, world `(889, 174)` =
    root `(9, -2)`;
  - `SaveMe` is not part of the static cage sprite: it is a 24-frame pop-up
    bubble (`RescueBro.Update`: `saveMeTimer += t * 0.33`, calls
    `RestartBubble(0.6)` every 1.5 s).
- `ZSatan(Clone)` (PureEvil):
  - world position `y = 424` — confirms `Satan::Start` →
    `CalculateGroundHeight()` (snaps onto the roof top);
  - `SpriteSM` 32×32, `localScale = 1`.
- `ZMook(Clone)` — 4 instances in the level.

These values were used to fix the cage composite in
`scripts/extract_level1_prefabs.py` and `src/doodads.rs` (commits `9e093ee`,
`b5f3f93`). Lesson: **always verify final values after
`Start`/`OnSpawned`/`Update` with the live inspector instead of inferring them
solely from prefabs/IL.**

## Limitations & Notes

- The mod is loaded into the original game; when capturing reference
  screenshots, keep in mind it is the modded original, though the inspector
  itself should not alter rendering.
- `assets/local` and `make verify-level` remain an independent verification of
  raw data; MCP is a runtime complement.
- The token refreshes on every mod TCP server start; manual restarts do not
  require updating `UNITY_INSPECTOR_TOKEN_FILE` since the path stays the same.
- On macOS, the token path differs from the MCP's default search path
  (`Free Lives/Broforce`), so `UNITY_INSPECTOR_TOKEN_FILE` is required.
- MCP `launch_game` uses `BROFORCE_LAUNCH_CMD` (our `launch_modded.sh`),
  because Broforce is installed as a `.app` bundle rather than via Steam.
