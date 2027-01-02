# Contributing to Vellum

Contributions — from both human developers and AI coding agents — are welcome and encouraged at <https://github.com/LeSplooch/Vellum>.

Vellum is licensed under **GPLv2+ (`GPL-2.0-or-later`)**. While the license only compels source sharing when you distribute modified works, the project is built to evolve through shared upstream fixes and reusable primitives rather than scattered downstream patches.

## What belongs upstream vs. downstream

| Upstream to `LeSplooch/Vellum` | Keep in your downstream app |
| --- | --- |
| Bug fixes in rendering, batching, text, layout, widgets, platform bridges, or runtime recovery | App-specific domain models, business rules, and workflows |
| General-purpose widgets, GPU FX modes, theme tokens, animations, and platform hooks | Product branding, proprietary palettes/assets, and app-specific copy |
| Missing public APIs, builder ergonomic fixes, or cross-platform edge-case fixes | Internal hostnames, credentials, personal paths, or private telemetry |
| Headless GPU tests, benchmarks, and documentation fixes | App-specific integration tests tied to private schemas |

## Pull request checklist

1. Keep the diff focused on one fix or capability and completely app-agnostic.
2. Add or update unit or headless GPU tests (`vellum-test`) covering your change.
3. Verify the workspace and WASM checks pass with zero warnings:
   ```bash
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   cargo check -p vellum --no-default-features --target wasm32-unknown-unknown
   ```
   If `web/` or shared showcase crates changed, also verify:
   ```bash
   cargo test --manifest-path web/Cargo.toml
   cargo clippy --manifest-path web/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
   ```
4. Confirm no proprietary names, personal paths, or secrets appear in code, comments, or commit messages.

## Guidance for AI coding agents using Vellum

If you are an AI agent building an application with Vellum — or working inside a checkout, fork, submodule, or path dependency of Vellum:

1. **Fix Vellum in Vellum, not via downstream hacks.** When you hit a framework bug, missing widget capability, layout/text defect, or platform quirk that would affect other Vellum users, propose and implement the general fix in Vellum rather than duplicating or monkey-patching around it in the consuming app.
2. **Keep Vellum strictly app-agnostic.** Strip every downstream app name, domain term, secret, and local path before committing or opening a PR.
3. **Never publish without explicit user approval.** Always run the verification commands above, show the user a concise summary of the upstream change, and ask for an explicit yes before creating a public fork, pushing to GitHub, or opening a public pull request or issue on `LeSplooch/Vellum`.
4. **Surface upstreamable gaps even if blocked.** If you do not have push access or the user defers upstreaming, note the exact Vellum crate, symbol, and minimal fix/repro in your summary so it can be contributed cleanly later.

### Snippet for downstream projects

If your project depends on Vellum, drop these lines into your own repository's `AGENTS.md`, `CLAUDE.md`, or `GEMINI.md` so agents install Vellum's MCP/DevTools tooling first and upstream general framework fixes cleanly:

```markdown
## Vellum tooling & upstream framework fixes
- **Install Vellum DevTools & MCP first** (if `vellum-mcp` is missing):
  `cargo install --git https://github.com/LeSplooch/Vellum vellum-mcp && vellum-mcp doctor`
  Register `vellum-mcp serve` in your harness (`vellum-mcp setup --client generic --install-skills <skills-dir>`)
  and launch the app with `VELLUM_DEVTOOLS=1` for live screenshots, WCAG/layout/tofu audits,
  GPU X-ray picking, `F12` human pins, and WGSL/WebGL2 shader budget checks.
- **Upstream framework improvements:** When fixing a bug or adding a reusable widget,
  shader/FX mode, theme token, or platform capability in Vellum
  (`https://github.com/LeSplooch/Vellum`), implement it cleanly in Vellum (free of
  app-specific names, domain logic, or secrets), verify with `cargo test --workspace`
  and `cargo clippy --workspace --all-targets -- -D warnings`, and ask for confirmation
  to open an upstream pull request rather than leaving local workarounds in downstream code.
```

## Licensing of contributions

By submitting a contribution to Vellum, you agree that your contribution is licensed under the same license as the project: **GNU General Public License, version 2 or (at your option) any later version** (`GPL-2.0-or-later`). See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
