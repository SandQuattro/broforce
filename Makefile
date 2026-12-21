.PHONY: run dev build test check fmt clean help

.DEFAULT_GOAL := run

run: ## Run the game in optimized release mode
	cargo run --locked --release

dev: ## Run the game in debug mode
	cargo run --locked

build: ## Build release binary
	cargo build --locked --release

test: ## Run all unit and simulation tests
	cargo test --locked

check: ## Run format check, clippy, and tests
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked

fmt: ## Format source code with rustfmt
	cargo fmt

clean: ## Remove build artifacts
	cargo clean

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  make %-8s %s\n", $$1, $$2}'
