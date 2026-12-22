# Broforce-like · минимальный стартовый комплект

Состояние: игровой код удалён, проект подготовлен к написанию с нуля на том же стеке.
В репозитории оставлены только стек, скрипты извлечения ассетов, локальные ассеты и результаты реверса.

## Стек
- macOS / Apple Silicon (Metal)
- Rust: канал из `rust-toolchain.toml` (сейчас `1.100.0`), edition 2024
- Bevy `0.20.1` с фичами `2d`, `bevy_audio`, `wav` (`Cargo.toml`, `Cargo.lock`)
- Экстрактор: `uv run --with UnityPy --with Pillow python3 ...`

## Что лежит в комплекте
- `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` — стек и воспроизводимые версии.
- `Makefile` — `run`, `dev`, `build`, `test`, `check`, `fmt`, `extract-assets`.
- `scripts/extract_broforce_assets.py` — базовый пак из `/Applications/Broforce.app`: 48 бро, портреты, враги, звуки/музыка, 6 карт (`levels/*.map`), тайлы и фоны.
- `scripts/extract_level1_prefabs.py` — префаб-композиты `Level1a` из `themeholders.assetbundle`: земля, мост, лестницы, дудады, параллакс, флаг, клетка; пишет `assets/local/env/l1/*`, `props/l1_*`, `assets/local/levels/level1a.full` и `src/assets/level1_prefabs.rs`.
- `scripts/extract_rambro_prefabs.py` — оригинальные листы Rambro (`RAMBO_anim`, `RAMBRO_gun_anim`, `Bullet Friendly`).
- `scripts/extract_terrain_prefabs.py` — префаб-массивы кирпича/камня, пещер, бигблока, дерева, бочек, лестниц, дверей и задних стен; пишет `assets/local/env/l1/terrain/*` и `src/assets/terrain_prefabs.rs`.
- `assets/local/` — извлечённые ассеты (~77 МБ, 1135 файлов), **gitignored**, в git не коммитятся. Можно не пересоздавать; при необходимости пересобираются `make extract-assets`.
- `src/main.rs` — пустая заглушка, чтобы `cargo check`/`cargo run` работали.
- `src/assets/level1_prefabs.rs` — сгенерированная метадата пирсов (имена файлов, смещения, размеры).
- `ROADMAP.md` — актуальное состояние, результаты REA и план переписывания.

## Требования для пересборки ассетов
- Установленная копия `/Applications/Broforce.app` (та же версия; `Assembly-CSharp.dll` SHA-256 `e44e6c81f1509bd76d243668bd27864164046eb649782e7fd9c06c3d9b6ef636`).
- `uv`, пакеты `UnityPy` и `Pillow` (ставятся `uv run --with ...`).

## Команды
```bash
make extract-assets  # пересоздать assets/local из Broforce.app
make check           # fmt + clippy -D warnings + tests
make build           # release-сборка
make run             # запуск release
```

## Где лежит прежняя реализация
Полная версия игры (до сброса) сохранена в git-истории, ветке `fix/mission-one-render` и PR №1 (`SandQuattro/broforce`).
