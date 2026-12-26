# Reusable 2D Platformer Engine Core (LDtk / Tiled + PNG + Cutscenes + Hot-Reload)

**Date:** 2026-12-26
**Status:** done

Confirmed design choices:
- **Layout:** Cargo workspace inside this repo (`crates/platformer-core/` library crate + runnable `examples/flashback-demo` / workspace binary + root `broforce-rs` binary with zero regressions).
- **Showcase demo:** Mini Flashback (1993, Titan jungle/station) interactive scene built with standard LDtk (`.ldtk`) + Tiled (`.tmj`) JSON maps & PNG sprites/tiles: ledge grab & climb-up, ladders, one-way platforms, Holocube pickup triggering a letterboxed animated cutscene with dialogue captions & SFX, keycard/switch-operated door & elevator, room-snap + smooth camera modes, and live file hot-reload.

The user wants to extract/build a reusable 2D platformer engine core from our Rust + Bevy `0.20.1` architecture so they can build any 2D platformer on top of it — specifically mentioning **Flashback (1993, Delphine Software)** as a future target, including cinematic cutscenes triggered when picking up items (e.g. Holocube), room-based / smooth camera, tile physics (ledges, ladders, platforms, doors, elevators), standard LDtk/Tiled JSON maps, standard PNG assets, and live scene/map hot-reload.

Why now: all 13 Broforce core milestones (48/48 bros, 5 biomes, 25 missions, all bosses, audio, saves) are complete and green (`307/307` tests, `Level1a` byte-for-byte verified).

First-guess scope: a decoupled `platformer-core` library crate (LDtk + Tiled JSON loaders, PNG atlas/tileset loader, deterministic swept-AABB tile physics with ledge-grab/ladders/one-way/destructible support, smooth + room-snap camera, inventory/pickup/trigger/door/elevator runtime, data-driven cutscene director with letterbox + animated frames + dialogue + SFX, and live file hot-reload) plus a runnable showcase demo using real LDtk/Tiled JSON + PNG + pickup-triggered cutscene, with zero regressions to `broforce-rs`.
