.PHONY: run dev build test check fmt clean dist dist-macos build-wasm pack-web-assets deploy-wasm serve-wasm extract-assets extract-all pack-assets upload-assets-r2 decompile verify-level compare help

.DEFAULT_GOAL := run

run: build ## Build release and launch the game from the console
	./target/release/broforce-rs

verify-level: ## Byte-for-byte check of Level1a world data against Broforce.app
	uv run --with 'UnityPy<1.26' python3 scripts/verify_level1a.py

compare: ## Capture original via MCP and diff it against our render (Level1a start)
	uv run --with Pillow python3 scripts/compare_level1a.py

decompile: ## Decompile Assembly-CSharp.dll into gitignored assets/local/decompiled/ for reference
	DOTNET_ROOT="$$(brew --prefix dotnet)/libexec" DOTNET_ROLL_FORWARD=Major PATH="$$HOME/.dotnet/tools:$$PATH" ilspycmd -p -r /Applications/Broforce.app/Contents/Resources/Data/Managed -o assets/local/decompiled /Applications/Broforce.app/Contents/Resources/Data/Managed/Assembly-CSharp.dll

extract-all: ## Dump the complete original Broforce asset catalog (textures, audio, levels) into assets/local/all/
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_all_assets.py

extract-assets: ## Extract sprites, audio WAVs & WM_Intro levels locally from /Applications/Broforce.app (gitignored)
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_broforce_assets.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_level1_prefabs.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_biome_assets.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_weather.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_hanging.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_decor.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_countdown.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_gibs.py
	uv run --with 'UnityPy<1.26' python3 scripts/extract_campaigns.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_rambro_prefabs.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_bro_defs.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_audio_bank.py
	uv run --with 'UnityPy<1.26' --with Pillow python3 scripts/extract_terrain_prefabs.py
	uv run --with 'UnityPy<1.26' --with Pillow --with numpy python3 scripts/extract_boss_cutscenes.py
	uv run --with 'UnityPy<1.26' --with Pillow --with numpy python3 scripts/extract_credits.py
	uv run --with 'UnityPy<1.26' --with Pillow --with scipy python3 scripts/extract_world_map.py

pack-assets: ## Pack extracted assets/local into .tar.gz archives + manifest.json for private S3/R2/HTTPS hosting
	python3 scripts/pack_assets.py

upload-assets-r2: ## Upload assets/local/packs/* to the private Cloudflare R2 bucket via cf CLI
	python3 scripts/upload_assets_r2.py

dev: ## Run the game in debug mode
	cargo run --locked

build: ## Build release binary
	cargo build --locked --release

dist: dist-macos ## Build release binary and package dist/ (.app, .dmg, .zip, Install.command, README.txt)

dist-macos: build ## Package dist/Broforce.app, .dmg, .zip, Install.command, and README.txt (pass --offline to embed assets)
	bash scripts/package_macos.sh

build-wasm: ## Build optimized browser WASM bundle into web/dist/
	bash scripts/build_wasm.sh

pack-web-assets: ## Copy web packs and transcode WAV -> OGG Vorbis into web/dist/
	python3 scripts/pack_web_assets.py

deploy-wasm: build-wasm ## Upload web/dist/ to private R2 and deploy authenticating Worker
	python3 scripts/upload_web_r2.py
	cd workers/assets-proxy && cf deploy

serve-wasm: ## Serve web/dist/ locally on http://127.0.0.1:8080
	python3 -m http.server 8080 --directory web/dist

test: ## Run all unit and simulation tests
	cargo test --workspace --locked

check: ## Run format check, clippy, and tests
	cargo fmt --all --check
	cargo clippy --workspace --locked --all-targets -- -D warnings
	cargo test --workspace --locked

fmt: ## Format source code with rustfmt
	cargo fmt --all

clean: ## Remove build artifacts
	cargo clean

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  make %-8s %s\n", $$1, $$2}'
