set dotenv-load := true

# Homebrew's rustup is keg-only; keep any existing Cargo first on PATH.
export PATH := if os() == "macos" { env_var("PATH") + ":/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin" } else { env_var("PATH") }

default:
    @just --list

check: && test
    cargo fmt --all -- --check
    cargo clippy --locked --workspace --all-targets -- -D warnings

test:
    cargo test --locked --workspace

dev:
    cargo run -p scadence

[macos]
bundle:
    cargo build --release -p scadence
    bash scripts/bundle-macos.sh

snap output="target/scadence.png":
    cargo run -p scadence -- --snap {{output}}

