# Design

## Context

See `proposal.md` (Why) and `vault/00-Home.md`. The repository currently contains only documentation (`GEMINI.md`, `vault/`, `openspec/`). Target platforms are macOS ARM (`aarch64-apple-darwin`), Windows 11, and Linux (`x86_64-unknown-linux-gnu`) with dual licensing (`MIT OR Apache-2.0`), native OS GPU rendering via `eframe` + `wgpu`, and local SQLite persistence via `rusqlite`.

## Goals / Non-Goals

**Goals:**
- Establish a three-crate Cargo workspace (`atelier-core`, `atelier-net`, `atelier-app`) so domain logic, networking, and UI remain cleanly decoupled.
- Ship tested local SQLite persistence (`rusqlite` with `bundled` feature) and a system-agnostic dice parser/evaluator in `atelier-core`.
- Ship a minimal runnable `eframe` + `wgpu` desktop window in `atelier-app` supporting campaign create/open and persistent dice rolls.
- Configure GitHub Actions CI across Ubuntu, Windows, and macOS ARM.

**Non-Goals:**
- Live P2P networking (`iroh` / `iroh-blobs` will be added inside `atelier-net` in the dedicated P2P lobby change).
- Interactive pan/zoom battlemap canvas, grid, and token manipulation (handled in the battlemap canvas change).
- Multi-system character sheet schemas and scripting (`mlua` / `Rhai`, deferred per `DEC-006` and `DEC-008`).

## Decisions

### 1. Three-Crate Workspace Layout
- **Choice**: Root `Cargo.toml` workspace with `crates/atelier-core`, `crates/atelier-net`, and `crates/atelier-app`.
- **Rationale**: Keeps `atelier-core` UI-free and transport-free for fast unit testing on all platforms and clean sharing between host/client paths later.
- **Alternative rejected**: Single binary crate mixing `eframe` UI, SQLite, and future networking (harder to test headless and refactor for P2P sync).

### 2. Bundled SQLite with Schema Versioning (`atelier-core`)
- **Choice**: `rusqlite` with `features = ["bundled"]` and a `schema_version` metadata table (`PRAGMA user_version` or `meta` table) plus tables for `campaigns`, `scenes`, `tokens`, and `log_entries`.
- **Rationale**: Avoids external system `sqlite3.dll`/`.so` dependencies across Windows, Linux, and macOS ARM; reserving `scenes` and `tokens` tables now avoids breaking migrations in the immediate follow-up battlemap change.
- **Alternative rejected**: Plain JSON files (poor crash safety and harder incremental log appends).

### 3. Pure-Rust Dice Evaluator with Explicit RNG Injection (`atelier-core`)
- **Choice**: Hand-written small parser (`NdS[khK|klK]` terms joined by `+`/`-` with integer modifiers) evaluated against a caller-supplied `rand::Rng` (with a default `rand::thread_rng()` helper).
- **Rationale**: Zero regex/parser-combinator dependency bloat and deterministic unit tests via seeded RNGs (`StdRng` / `SmallRng`).
- **Alternative rejected**: Pulling a scripting engine (`mlua`/`Rhai`) into v0.1 before character sheets exist.

### 4. Minimal `eframe` (`wgpu`) Shell (`atelier-app`)
- **Choice**: Use `eframe` with `wgpu` feature enabled (`glow` disabled to enforce native Metal/DX12/Vulkan rendering) and simple `egui::TopBottomPanel` + `egui::CentralPanel` without `egui_dock`.
- **Rationale**: Validates native GPU window creation on all three OSs with minimal dependencies. Uses simple file path input or `rfd` native file dialog (keep `rfd` optional or minimal; plain path input + default campaign directory in app data works with zero extra OS dialog dependencies if preferred, or `rfd` for standard Open/Save dialogs—decide `rfd` vs default folder + path field: keep v0.1 dependency footprint minimal with an app-data campaigns folder + editable path).
- **Alternative rejected**: Adding `egui_dock` or custom multi-window management before a map canvas exists.

### 5. Cross-Platform CI Matrix (`.github/workflows/ci.yml`)
- **Choice**: Run `cargo test --workspace` and `cargo build --workspace` on `macos-latest` (`aarch64-apple-darwin`), `windows-latest`, and `ubuntu-latest` (installing Linux `libxkbcommon-dev` / `libwayland-dev` / `libgtk-3-dev` / Vulkan loader headers required by `winit`/`eframe`).
- **Rationale**: Catches platform-specific linking or GPU backend issues immediately on every push/PR (`DEC-001`).

## Risks / Trade-offs

- **Linux `eframe`/`wgpu` build deps** -> Document exact apt packages in `.github/workflows/ci.yml` so Linux contributors and CI runners build cleanly.
- **Headless CI GPU rendering** -> CI verifies `cargo build` and unit tests (`atelier-core`), while interactive window rendering is verified manually on desktop hardware.
- **Bundled SQLite first-compile time** -> Initial `cargo build` compiles C SQLite once per target; incremental rebuilds stay fast because `rusqlite` is isolated in `atelier-core`.
