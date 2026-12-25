# Fullsend: 1-to-1 Parity for Remaining Bros (`17..=47`)

**Date:** 2026-12-25
**Status:** done

## Raw Idea
The user invoked `/fullsend` to autonomously bring all 31 remaining playable bros (`id = 17..=47`, from **Bronan** through **Trent Broser**) to exact 1-to-1 parity with original Broforce (`/Applications/Broforce.app` + decompiled `assets/local/decompiled/*.cs`), one after another without stopping for check-ins.

## Scope & Constraints
- Follow `docs/bro-parity-guide.md`, `AGENTS.md`, and `lessons/01..03`: dedicated per-bro module under `src/player/bros/<bro>.rs`, exact C# + serialized Unity prefab values (primary, special, custom melee, passives, sprites/materials), `ActiveSpecialBuffs::clear_modes()` reset, headless e2e parity tests in `src/player/tests/bros.rs`, and live `./target/release/broforce-rs` verification (`BF_BRO=<id>`).
- Never commit anything under `assets/local/`. Keep `make check`, `make build`, and `make verify-level` green across every phase.
- Work on a dedicated feature branch (`feat/bro-parity-17-47`) from `master`, commit per task, run an independent read-only branch review and simplify pass, close out `plans/` into `plans/done/`, push the feature branch to `origin`, and report everything at the end.
