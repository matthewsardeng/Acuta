# Contributing

Acuta is distributed under the GNU General Public License, Version 3 (`GPL-3.0-only`). Technical specifications and milestones are documented in [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) and [docs/ROADMAP.md](./docs/ROADMAP.md).

## Development Guidelines

- Develop changes on a dedicated feature branch and submit a pull request to `main`.
- Prefer standard libraries, native platform APIs, and minimal, well-tested diffs.

## Verification

Run the following checks prior to committing:

```bash
pnpm --dir ui typecheck
pnpm --dir ui lint
pnpm --dir ui test
pnpm --dir ui build

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p motion-core --target wasm32-unknown-unknown
cargo check -p render --target wasm32-unknown-unknown

gitleaks detect --source .
```
