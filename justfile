set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

core := "--workspace --all-features"

default: check

# The same gate CI runs: rustfmt, clippy with warnings denied, and tests
check:
    cargo fmt --all --check
    cargo clippy {{core}} --all-targets -- -D warnings
    cargo test {{core}}
