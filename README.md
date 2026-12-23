# Broforce-like (`broforce-rs`)

Точное переписывание Broforce с нуля на **Rust + Bevy `0.20.1`** под macOS (Apple Silicon / Metal) с использованием локально извлечённых оригинальных префабов `Broforce.app` (модель OpenMW — ассеты не коммитятся в git).

## Текущее состояние
- **Фон `Level1a` 1-к-1:** небо, облака-россыпь, все дудады 15–20/41 и формула `ParallaxFollow` из `Assembly-CSharp.dll`.
- **Террейн `Level1a` 1-к-1, без заглушек:** земля (`DirtBlock.ShowForeground`), камень/кирпич (`BrickBlock.ShowForeground`, 256-масочный `ShowBrokenBackground`), 2×2 `BrickBlockBig`, пещеры (`CaveRock`/`CaveEarth`), задние стены `RAWBG`, мост (дека/перила/подвесы по правилам `BridgeWithGirders`/`OffsetSprite`), стартовый грузовик `Truck` из `HeroTransport` (кадр 10, позиция `(80,168)`), лестницы (4 верхних варианта), дерево, бочки и двери.
- **Игровые дудады `Level1a`:** 2 клетки (`Cage`, ломаются пулями/касанием: прутья исчезают, Хобро остаётся освобождённым; Хобро стоит на дне клетки за прутьями, `SaveMe` — отдельный мигающий 23-кадровый пузырь), 3 чекпоинта (`CheckPoint` с флагом из 33 кадров, поднимается при активации и задаёт респаун; блокируется ближайшим живым врагом в радиусе 64 px), `PureEvil` (Satan, 8 попаданий, лайк-анимация) и 4 `Mook` (патруль, реакция на игрока, стрельба с оригинальными листами `mook2_anim`/`mook_gun_anim`).
- **Играбельный Rambro (BroType 0):** оригинальные листы `RAMBO_anim` / `RAMBRO_gun_anim` / `Bullet Friendly`, константы физики и стрельбы из префаба, бег, приседание/ползание, прыжок по оригинальной баллистике (coyote time + jump buffer), карабканье по лестницам, лазанье по стенам с ножом (оригинальные кадры `AnimateWallClimb`/`AnimateWallDrag`, выбор руки, стаб-цикл и рывок 190 px/s) / wall-jump, анимированные пули со swept-коллизией, мгновенный респаун (`R`) и поддержка геймпада.

## Управление
| Действие | Клавиатура | Геймпад |
|---|---|---|
| Движение / присесть / лестница | `←/→/↑/↓` или `WASD` | Left Stick / D-Pad |
| Прыжок / wall-jump / wall-climb | `Space` / `↑` / `W` / `C` / `K` | South (`A` / `×`) |
| Стрельба (M60) | `Z` / `J` / ЛКМ | West (`X` / `□`) / R2 |
| Респаун на чекпоинт | `R` | Select |

## Стек
- macOS / Apple Silicon (Metal)
- Rust: канал из `rust-toolchain.toml` (`1.100.0`), edition 2024
- Bevy `0.20.1` с фичами `2d`, `bevy_audio`, `wav` (`Cargo.toml`, `Cargo.lock`)
- Экстракторы: `uv run --with UnityPy --with Pillow python3 scripts/...`

## Команды
```bash
make extract-assets  # извлечь assets/local из /Applications/Broforce.app (gitignored)
make verify-level    # побайтовая сверка мира Level1a с оригинальным TextAsset
make compare         # снять оригинал через MCP и попиксельно сравнить с нашим кадром Level1a
make check           # cargo fmt --check + clippy -D warnings + cargo test --locked
make build           # release-сборка
make run             # собрать release и запустить ./target/release/broforce-rs
```

## Модули `src/`
- `src/main.rs` — сборка Bevy App, камера (`DefaultHalfWidth = 227`), максимизация окна, `BF_SCREENSHOT` / `BF_CAM`.
- `src/input.rs` — единый ввод клавиатуры, мыши и геймпада (`PlayerInput`).
- `src/level.rs` — парсер `assets/local/levels/level1a.full` (`RAWFG`, `RAWBG`, 121 дудад).
- `src/parallax.rs` — слои фона и точная математика `ParallaxFollow`.
- `src/terrain.rs` — сетка террейна, swept AABB-коллизии, пробы лестниц/стен, рендер всех префабов.
- `src/player.rs` — Rambro: физика, анимации, лестницы, wall-climb, стрельба, следование камеры.
- `src/doodads.rs` — игровые дудады: клетки, чекпоинты/флаги, PureEvil и Mook.
- `src/assets/` — `BRGA`-загрузчик и сгенерированные таблицы префабов (`level1_prefabs.rs`, `terrain_*.rs`).

## Сверка кадра с оригиналом
`make compare` перезагружает `Level1a` в modded-оригинале через `unity-inspector` MCP, снимает скриншот и камеру, рендерит наш кадр с тем же `BF_CAM` через `BF_SCREENSHOT` и складывает в `target/compare/`: `side_by_side.png`, `diff_raw.png`, `diff_structure.png`, `diff_overlay.png`. В консоль печатаются проценты расхождения и худшие блоки с мировыми координатами. Случайные элементы оригинала (облака-россыпь, варианты тайлов/дудадов) перевыбираются при каждой загрузке уровня — их отличия ожидаемы; структурный diff (после blur) подавляет текстовый шум и показывает пропущенные/лишние объекты и сдвиги.
