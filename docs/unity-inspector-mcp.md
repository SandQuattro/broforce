# Unity Inspector MCP — рантайм-инспекция оригинала Broforce

Источник: https://github.com/Broforce-Modding/unity-inspector-mcp

Инструмент состоит из двух частей:
- **Unity Inspector Mod** — C#-мод для оригинальной Unity-сборки Broforce
  (загружается через Unity Mod Manager), поднимает TCP-сервер на
  `127.0.0.1:9999`.
- **unity-inspector-mcp** — Node.js MCP-сервер (`wrapper.js`), который общается с
  модом по TCP и отдаёт агенту инструменты инспекции и управления игрой.

MCP работает **только с оригинальным Broforce**, не с нашим Rust/Bevy-билдом.
Для нашего проекта это эталонный «живой» источник: можно читать итоговые
`Transform`/`SpriteSM`/`MonoBehaviour`, снимать кадры и запускать C# в процессе.

## Что установлено в этой машине

- Профиль UMM (standalone, без r2modman):
  `/Users/sand/.local/share/broforce-mods/profile`
  - `UMM/Core/UnityModManager.dll` — UMM fork 1.1.0;
  - `UMM/Mods/RocketLib/` — RocketLib 2.4.3;
  - `UMM/Mods/Unity Inspector Mod/` — собранный из исходников `BroforceMods`
    `Unity Inspector Mod.dll` + `Info.json` + `mcs.dll`;
  - `doorstop_libs/libdoorstop_x64.dylib` — Unity Doorstop 4.4.1 для macOS
    (в Thunderstore-пакете UMM лежит только Linux `.so`);
  - `run_umm.sh` — запуск игры с внедрением Doorstop.
- Исходники и сервер: `/Users/sand/.local/share/broforce-mods/`
  (`unity-inspector-mcp/`, `unity-mod-manager/`, `BroforceMods/`).
- Скрипт запуска modded-оригинала:
  `/Users/sand/.local/share/broforce-mods/launch_modded.sh`.
- Быстрый CLI-вызов одного инструмента без MCP-клиента:
  ```bash
  node /Users/sand/.local/share/broforce-mods/call.mjs <tool> '<json-params>'
  # например:
  node /Users/sand/.local/share/broforce-mods/call.mjs inspect_component \
    '{"instanceId":-45484,"componentType":"Transform"}'
  ```
- Token мода создаётся в `Application.persistentDataPath`:
  `~/Library/Application Support/com.FreeLives.Broforce/unity-inspector-9999.token`
  (меняется при каждом запуске сервера мода; путь передан в MCP через
  `UNITY_INSPECTOR_TOKEN_FILE`).
- Лог при запуске через `launch_modded.sh`:
  `/Users/sand/.local/share/broforce-mods/profile/launch.log`
  (передан через `UNITY_INSPECTOR_LOG`).

### Конфигурация MCP в T3 Code

Сервер `unity-inspector` зарегистрирован через `t3_mcp_server_update`:
- command: `node`
- args: `["/Users/sand/.local/share/broforce-mods/unity-inspector-mcp/wrapper.js"]`
- env:
  - `UNITY_INSPECTOR_PORT=9999`
  - `UNITY_INSPECTOR_TOKEN_FILE=/Users/sand/Library/Application Support/com.FreeLives.Broforce/unity-inspector-9999.token`
  - `UNITY_INSPECTOR_LOG=/Users/sand/.local/share/broforce-mods/profile/launch.log`
  - `BROFORCE_LAUNCH_CMD=/Users/sand/.local/share/broforce-mods/launch_modded.sh`

После регистрации инструменты MCP появляются у агента в новой сессии/после
переподключения MCP. Если клиент не подхватил сервер, используйте `call.mjs`
или `node unity-inspector-mcp/run-script.js` как обходной путь.

## Полезные инструменты

- `ping`, `game_state` — связь и текущая сцена/уровень/игроки.
- `list_gameobjects`, `query_gameobjects` — найти объект по имени/типу
  (`namePattern: "*Cage*"`, `componentType: "SpriteSM"`).
- `inspect_gameobject`, `inspect_component` (`memberPath` читает одно поле) —
  `Transform.position/localPosition/localScale`, `SpriteSM`
  (`offset`, `pixelDimensions`, `lowerLeftPixel`, `vertices`, `texture`),
  поля `Cage`, `RescueBro`, `Satan`, `Mook`, `CheckPoint`, `ReactionBubble`.
- `execute_code`, `execute_script` — C# в процессе игры (дампы, проверки,
  временные патчи).
- `modify_component` — временно подвинуть/скрыть/изменить поле объекта, чтобы
  понять, какой спрайт/компонент за что отвечает.
- `take_screenshot` — кадр окна игры (в т.ч. с highlight/фоном).
- `teleport_player`, `set_player_health`, `go_to_level`, `restart_level`,
  `simulate_input`, `set_game_speed` — воспроизведение сценария.
- `list_campaigns` — кампании; наш уровень — `campaignIndex: 0`
  (`WM_Intro(mouse)`), `levelIndex: 0`.
- `list_enemies`, `trace_spawns`, `spawn_entity` — враги/спавны.
- `capture_animations` — PNG-стрипы состояний анимации.
- `read_log` — лог игры/UMM.

## Что уже дала живая инспекция

Проверено на запущенном modded-оригинале, уровень `WM_Intro(mouse)`:

- `CageBig(Clone)` (клетка в `(880, 176)`):
  - `Transform.localPosition = (880, 176, 5)`, `localScale = (1,1,1)`;
  - `SpriteSM.offset = (8, -8, -15)` — z-смещение подтверждает, что прутья
    `CageBig` рисуются **поверх** Хобро.
- `Hobro` внутри клетки:
  - `localPosition = (8, -22)`, world `(888, 154)`;
  - `SpriteSM.offset = (0, 15)`, `pixelDimensions = (32, 32)`;
  - `RescueBro.heroType = "Rambro"`, `spritePixelWidth/Height = 32`;
  - ноги стоят на нижнем бортике клетки (`WallBottom`, local y `-23`), а не на
    средней перекладине.
- `SaveMe` — отдельный дочерний объект Хобро:
  - в покое `isActive = false`; `ReactionBubble.life = 0.6`,
    `animatedRestFrame = 17`, `animatedFinishFrame = 23`;
  - локальная позиция `(1, 20)` относительно Хобро, world `(889, 174)` =
    root `(9, -2)`;
  - `SaveMe` не является частью статичного спрайта клетки: это 24-кадровый
    всплывающий пузырь (`RescueBro.Update`: `saveMeTimer += t * 0.33`, раз в
    1.5 с `RestartBubble(0.6)`).
- `ZSatan(Clone)` (PureEvil):
  - world position `y = 424` — подтверждает `Satan::Start` →
    `CalculateGroundHeight()` (приземление на верх крыши);
  - `SpriteSM` 32×32, `localScale = 1`.
- `ZMook(Clone)` — 4 экземпляра на уровне.

Эти значения были использованы для исправления композита клетки в
`scripts/extract_level1_prefabs.py` и `src/doodads.rs` (коммиты `9e093ee`,
`b5f3f93`). Урок: **всегда проверять финальные значения после
`Start`/`OnSpawned`/`Update` живым инспектором, а не выводить их только из
префаба/IL.**

## Ограничения и заметки

- Мод ставится в оригинальную игру; для эталонных скриншотов учитывать, что
  запущен modded-оригинал, но инспектор не должен менять рендер сам по себе.
- `assets/local` и `make verify-level` остаются независимой проверкой сырых
  данных; MCP — дополнение для рантайма.
- Token обновляется при каждом старте TCP-сервера мода; при ручном запуске
  обновлять `UNITY_INSPECTOR_TOKEN_FILE` не нужно, путь один и тот же.
- На macOS путь токена отличается от стандартного поиска MCP
  (`Free Lives/Broforce`), поэтому `UNITY_INSPECTOR_TOKEN_FILE` обязателен.
- `launch_game` MCP использует `BROFORCE_LAUNCH_CMD` (наш
  `launch_modded.sh`), так как Broforce установлен как `.app`, а не через Steam.
