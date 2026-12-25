# Agent Instructions

- After each round of edits, automatically stage and commit all changes (`git add -A && git commit -m "..."`) with a concise, descriptive commit message.
- Keep commits clean and never commit secrets, tokens, or local runtime files.
- Before committing code changes, run relevant checks (`pnpm build` for frontend changes and `cargo test --manifest-path src-tauri/Cargo.toml` for Rust changes).
