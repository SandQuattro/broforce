# Broforce-like · Дорожная карта

**22 декабря 2026 года** · Проект сброшен до минимального комплекта; игра пишется с нуля на Rust + Bevy `0.20.1` (macOS / Apple Silicon / Metal).

## Текущее состояние

- Ветка `master` содержит рабочий каркас переписывания с нуля: точный параллакс `Level1a`, полный 1-к-1 террейн без заглушек и играбельного Rambro с отполированной физикой и управлением (бег, приседание, переменный прыжок, лестницы, wall-slide/climb/jump, геймпад, `R` респаун).
- Локальные ассеты (`assets/local/`, gitignored) пересобираются четырьмя экстракторами через `make extract-assets`.

## Прогресс переписывания

- [x] **Фон `Level1a` (параллакс).** Бевевский каркас, BRGA-загрузчик, парсер `level1a.full`, окно с максимизацией по ширине экрана. Небо `sky`, облака-россыпь `parallaxClouds`, доодады 15–20/41, точные `ParallaxFollow`-факторы и формула из REA, порядок слоёв, старт камеры `(227, 168)` при `DefaultHalfWidth = 227`.
- [x] **Первый юнит — Rambro.** Оригинальные листы `RAMBO_anim`/`RAMBRO_gun_anim`/`Bullet Friendly`, покадровая анимация по правилам `TestVanDammeAnim`, константы физики/стрельбы, следование камеры.
- [x] **Террейн `Level1a` 1-к-1, без заглушек.** Все префаб-массивы блоков извлечены (`extract_terrain_prefabs.py`); портированы `DirtBlock.ShowForeground`, `BrickBlock.ShowForeground`, `BrickBlockBig`, 256-масочный `ShowBrokenBackground`, `Map.WasBlockEarth`, `IsBlockSolidTerrain`, `IsTerrainCompatible`, `PsuedoRandomValue`, выбор бочек/лестниц/дверей.
- [x] **Игровые дудады `Level1a`.** 2 клетки, 3 чекпоинта с поднимающимся флагом, PureEvil (Satan) и 4 Mook-стрелка; пули ломают клетки, убивают мобов и снимают блокировку финального чекпоинта.
- [x] **Полировка управления, физики и кода.** Единый `src/input.rs` (клавиатура, мышь, геймпад), swept AABB-коллизии без зацепов и туннелирования, карабканье по лестницам, лазанье по стенам с ножом (оригинальные кадры, выбор руки и стаб-цикл `AnimateWallClimb`) / wall-jump, приседание и перекат-бег, переменная высота прыжка, анимированные пули, `R` респаун и защита от падения в пропасть, кламп камеры по всем 4 границам уровня.
- [ ] Следующий шаг: разрушаемость тайлов/бочек, HUD, жизни/смерть героя и расширение врагов (типы Mook, ИИ, урон).

## Что уже отреверсено (REA, `Assembly-CSharp.dll`)

MVID `9a5778c7-f9f9-4a92-bc05-b565fdc70cea`, `rea-agents 6.7.0`.

- **Сырые данные карты.** В секции уровня хранятся `TerrainType` (побайтово): `1 Earth`, `2 Stone`, `4 Bridge`, `6 Ladder`, `8 BigBlock`, `16 Barrel`, `18 Wood`, `21 CaveRock`, `43 CaveEarth`; фон `7 BackgroundEarth`, `9 BackgroundStone`. Полный `DoodadList` уровня 1 — 121 запись (включая отрицательные и внекартные координаты) — сохранён в `assets/local/levels/level1a.full` вместе с hex-сетками `RAWFG`/`RAWBG`.
- **`MapData.GetGroundType`.** Земля и камень получают `GroundType` рекурсивно от клетки сверху:
  - Earth: `EarthTop(0)` над пустотой, `EarthMiddle(1)` под `EarthTop`, `Earth(2)` глубже;
  - Stone: `BrickTop(5)` / `BrickMiddle(6)` / `Brick(7)`;
  - прочие типы мапятся напрямую (`Bridge=12`, `Ladder=16`, `BigBlock=18`, `Barrel=26`, `Wood=33`, `CaveRock=42`, `CaveEarth=69`, `EarthBehind=3`, `BrickBehind=8`).
- **`DirtBlock.ShowForeground(true, false, false)`.** Набор пирсов берётся из массивов префаба `DirtBlock`: `topEdgesOpen`, `left/rightEdgesOpen`, `topDecorations`, `topDecorationsLarge`, `bottomDecorations`, `solidShallows`, `solidDeeps`, `solidDeepDecorations`. Условия: отсутствие твёрдого соседа сверху/снизу/слева/справа, `PsuedoRandomValue(col,row,seed)` (порог 0.7 для верхних декораций, 0.6 для нижних, 0.93 для глубинных декораций, 0.5 для крупных), совместимость по `GroundType`.
- **`Map.PlaceDoodad`.** Вариант выбирается из массива префабов темы по `variation`; при `-1` или выходе за диапазон — случайно. Для уровня 1 используются массивы `trees`, `treeBushes`, `treesBackground`, `treeBushesBackground`, `foliageBackground`, `parallax1..3`, `parallaxCloudDoodads`, `outdoorDoodads`, `indoorDoodads`, `crateDoodads`, `pureEvilDecor`, `scaffoldingBackgroundDoodads`. Все композиты извлечены в `assets/local/env/l1/`.
- **Флаг чекпоинта.** `flagpole` 8×64 + 33 кадра `flag` (32 px шаг, 26×32); поднимается на 32 px со скоростью 130 px/с, кадр меняется каждые 0.027 с. До активации флаг скрыт.
- **Клетка.** Префаб 2×2 (`cage` 32×32 + пленник `Hobro` + облачко `SaveMe`), опорная точка в `(col+1, row)`; композит и сломанное состояние — `assets/local/env/l1/cage*.rgba`.
- **Мост и лестницы.** `BridgeWithGirders` (дека + опора + перила) и `LadderBlock` (2 варианта) извлечены готовыми композитами.

## План переписывания с нуля

- [ ] **1. Каркас ECS и ассетов.** `BRGA`-загрузчик, `L1Sprites`/`level1_prefabs.rs`, звук, камера, состояния приложения.
- [ ] **2. Загрузка `Level1a`.** Парсер `level1a.full`: ASCII-сетка для геймплея, `RAWFG`/`RAWBG`, все 121 дудада; спавн, чекпоинты, клетки, враги, PureEvil, вертолёт.
- [ ] **3. Платформер.** Бег, прыжок (coyote time + jump buffer), wall-slide/climb, лестницы, коллизии с тайлами.
- [ ] **4. Разрушение и рендер тайлов.** HP/урон, взрывы, бочки с цепной детонацией, обрушения; рендер земли/моста/лестниц по правилам выше; доделать кирпич/большие блоки/пещеры.
- [ ] **5. Бойцы.** Минимум 3 уникальных бро (основная атака, спец с зарядами, нож); спасение клетки: +1 жизнь, смена бро, анонс.
- [ ] **6. Враги и эвакуация.** Патруль → `!` → атака; реакция на разрушение пола; вертолёт с лестницей и финальным взрывом.
- [ ] **7. HUD, меню, ввод.** Клавиатура/мышь/геймпад, экраны победы/поражения, мгновенный рестарт, профиль.
- [ ] **8. Сочность и звук.** Screen shake, hitstop, частицы, отдача, оригинальные WAV, музыка.
- [ ] **9. Проверка.** Юнит-тесты логики (тайлы, взрывы, бочки, коллизии), `make check`, сборка и прогон на Metal.

## Осталось дореверсить

- Кирпич/камень: `BrickBlock.ShowBrokenBackground` и массивы `BlockBackgroundPrefabs` (сейчас были приближённо заменены auto-tile).
- `BrickBlockBig` (2×2), `CaveRock`/`CaveEarth`, `CrateBlock`/`BarrelBlock` — точные префаб-композиты.
- Остальные 5 карт (`Level1`, `Level2b`, `Level2`, `Level3b`, `LevelTrucks`) — их префабы и doodads.
- Префабы врагов, боссов и оружия (сейчас в `assets/local` лежат нарезки из атласов, не префаб-композиты).

## Проверка

`make check` (fmt + `clippy -D warnings` + tests) должен оставаться зелёным на каждом шаге. После переписывания добавить тесты на загрузку `level1a.full`, выбор пирсов земли/дудадов, флаг/клетку и физику.
