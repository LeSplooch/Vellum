# Third-Party Notices

Vellum's own source code is licensed under the **GNU General Public License, version 2 or (at your option) any later version** (`GPL-2.0-or-later`). See [LICENSE](LICENSE).

## Bundled Fonts (`web/assets/fonts/`)

The web showcase bundles the following open-source font files under the **SIL Open Font License, Version 1.1** (`OFL-1.1`). Per the OFL, these font files remain under OFL-1.1 and are not relicensed under the GPL. See [web/assets/fonts/OFL.txt](web/assets/fonts/OFL.txt) for the full license text.

- **JetBrains Mono** (`web/assets/fonts/jetbrains-400.ttf`, `jetbrains-600.ttf`)
  - Copyright 2020 The JetBrains Mono Project Authors (<https://github.com/JetBrains/JetBrainsMono>)
  - License: SIL Open Font License 1.1 (`OFL-1.1`)
- **Oxanium** (`web/assets/fonts/oxanium-400.ttf`, `oxanium-500.ttf`, `oxanium-600.ttf`, `oxanium-700.ttf`)
  - Copyright 2019 The Oxanium Project Authors (<https://github.com/sevmeyer/oxanium>)
  - License: SIL Open Font License 1.1 (`OFL-1.1`)

## Rust Crate Dependencies

Vellum depends on third-party crates declared in `Cargo.toml`, `crates/*/Cargo.toml`, and `web/Cargo.toml` (including `wgpu`, `winit`, `taffy`, `cosmic-text`, `serde`, `image`, and platform integration crates). Each dependency remains governed by its own license (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, MPL-2.0, etc.).

Vellum's `GPL-2.0-or-later` license allows combined works linking Apache-2.0-licensed Rust crates (such as `winit`, `wgpu`/`naga`, and `cosmic-text`) to be distributed under GPLv3 terms where required for Apache-2.0 compatibility.
