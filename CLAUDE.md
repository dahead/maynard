# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this repository is

`maynard` is a personal fork of GPUI (`zed-industries/gpui`), the GPU-accelerated Rust UI framework
behind Zed. Remotes: `github` (`dahead/maynard`, the central copy), `forgejo`/`origin` (self-hosted,
home network only), `gpui` (upstream GPUI) and `upstream` (Zed itself).

- Fork-only changes in upstream files are marked with a `// maynard:` comment (or `//! maynard:`,
  `# maynard:`) that says why they differ from upstream. Keep that marker on new divergences so they
  stay findable when merging `gpui/main`.
- Crates that exist only in the fork: `gpui_text_input` (single/multi-line text field),
  `gpui_color_dialog`, `gpui_popup` (popup placement at a point or beside its opener, measured in
  prepaint, and the `Layer` draw order of popups and dialogs), `gpui_popup_menu` (popup menu and
  the keyboard cursor of list widgets), `gpui_scroll_area` (scroll area with overlay scroll bar,
  and the `RevealTarget` that travels from the focused element out through every scroll area around
  it) and `gpui_focus` (focusable `Control` with a focus ring after keyboard input, the
  `FocusTrap` that keeps Tab inside a dialog, moving what a navigation key reached into view,
  `PreviousFocus` to give the focus back on close; applications call `gpui_focus::init` once) and
  `gpui_gltf` (reads `.glb` models into the objects of a 3D space). All
  are pure GPUI code with no platform code; colors and texts come from the host application
  (`FieldHost`, `MenuHost`, `ScrollbarColors`, `FocusRing`).
- 3D spaces exist only in the fork: `gpui::space` describes meshes, materials, light and camera
  without platform code, `Window::paint_space` paints one, and a `space_renderer.rs` each in
  `gpui_renderer_wgpu` (with `space.wgsl`) and `gpui_renderer_d3d11` (with `space.hlsl`) draws it
  (shadows, ambient occlusion, physically based materials). Both must show the same picture, so a
  change to one shader belongs into the other too; what they share without a graphics interface
  (shader values, picture sizes, whether a sheet is up to date) is in `space/drawing.rs`. The Metal
  renderer skips spaces. Elements can lie on an object: a `Sheet` is the
  picture of its material and `SpaceView::sheet` gives it its content, which belongs to the window
  like all elements (focus, keys, text input, popups, tooltips). `LaidSheet` turns mouse positions
  into positions on the sheet by a ray into the space, so what stands in front covers it; each
  sheet has a `Scene` of its own that the renderer draws into a texture when it changed. While a
  sheet's elements are drawn or handle an event, `Window::mouse_position` and `viewport_size` are
  the sheet's, and cached views on a sheet are always drawn anew. The 3D code knows nothing about what an
  application shows with it. To judge look, speed and use:
  `cargo run --release -p gpui_gltf --example office`.
- Fork commits are one sentence that names the crate and describes the observable behavior, e.g.
  "gpui_text_input's field keeps a left press to itself, so …".

The toolchain is pinned in `rust-toolchain.toml` (stable 1.100.0). Miri and multithreaded web builds
need nightly.

## Commands

```sh
# Build and run an example (examples live in crates/gpui/examples)
cargo run -p gpui --example hello_world
cargo build --locked -p gpui --examples

# Tests, as CI runs them (gpui_visual_tests is slow and only runs in the daily job)
cargo nextest run --locked --workspace --exclude gpui_visual_tests
cargo test --locked --workspace --exclude gpui_visual_tests --doc

# One test
cargo test -p gpui some_test_name
# A #[gpui::test] with a specific scheduler seed / more seeds
SEED=7 ITERATIONS=1 cargo test -p gpui some_test_name
ITERATIONS=20 cargo test -p gpui some_test_name
# Leak detection for entities
GPUI_LEAK_DETECTION=1 cargo test -p gpui some_test_name

# Shared cross-backend platform suites (real text system / renderer, no window)
cargo test -p gpui_platform --test text_system
cargo test -p gpui_platform --test renderer
# Real-window suites (native, lifecycle) on Linux: run in an isolated Xvfb/Sway,
# never against your own display
.github/scripts/linux-window-tests.sh x11
.github/scripts/linux-window-tests.sh wayland

# Linux feature gates must be checked separately
cargo check -p gpui_platform_linux --no-default-features --features x11
cargo check -p gpui_platform_linux --no-default-features --features wayland

# Lints CI enforces
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets --all-features -- --deny warnings
./script/check-todos            # rejects todo!() and FIXME anywhere in the repo
cargo shear --locked --deny-warnings --check-test-targets   # unused dependencies
cargo doc --locked --workspace --no-deps
cargo +nightly-2026-09-09 miri test --locked -p gpui_scheduler

# Release note fragments (release_notes/{breaking,added,changed,fixed}/<kebab-name>.md,
# text starts with the primary crate name; needs Node.js >= 22.23.4)
./script/release-notes check
```

Docs site (`docs/src/` chapters, Astro site in `website/`): `pnpm --dir website test:docs`, and
`npx --yes prettier@3.5.0 --check src/` from `docs/`.

## Architecture

**`gpui`** is the platform-independent core. It never talks to an OS directly.

- `app.rs` + `app/`: `App` owns all state. Entities (`Entity<T>`, `WeakEntity<T>`) live in the
  entity map and are mutated through contexts (`Context<T>`, `AsyncApp`, `TestAppContext`,
  `BenchAppContext`). `cx.notify()` marks a view dirty so the next frame redraws it.
- `window.rs` + `window/`: per-window state, focus, key dispatch, accessibility, prompts. A frame
  walks the element tree in three phases from the `Element` trait in `element.rs`:
  `request_layout` (Taffy flexbox/grid, `taffy.rs`), `prepaint` (bounds, hitboxes, and where cached
  views decide reuse), and `paint`, which appends primitives to the `Scene` (`scene.rs`).
- `elements/`: built-in elements (`div` with `interactivity/`, `list`, `uniform_list`, `img`, `svg`,
  `canvas`, `anchored`, …). Styling methods are in `styled.rs`/`style.rs`, refined via the
  `refineable` crate.
- `platform.rs`: the traits every backend implements (`Platform`, `PlatformWindow`,
  `PlatformDispatcher`, `PlatformTextSystem`). `platform/test` is the in-memory test platform used
  by `#[gpui::test]`.
- `executor.rs` sits on **`gpui_scheduler`**, which provides the foreground/background executors and
  the deterministic `TestScheduler` that makes `#[gpui::test]` reproducible by `SEED`.

**`gpui_platform`** is the facade applications depend on: `application()`, `headless()`,
`linux(...)`, `current_text_system`, `current_headless_renderer` pick the backend for the build
target. Its `tests/` hold the suites that run the same assertions against every real backend.

**Backends**, each a pair of platform crate + renderer crate:

| Target | Platform crate | Renderer | Text |
| --- | --- | --- | --- |
| macOS | `gpui_platform_macos` (AppKit) | `gpui_renderer_metal` | CoreText via `gpui_platform_apple` |
| iOS (experimental) | `gpui_platform_ios` (UIKit) | `gpui_renderer_metal` | `gpui_platform_apple` |
| Windows | `gpui_platform_windows` (Win32) | `gpui_renderer_d3d11` (feature `d3d11`) | DirectWrite |
| Linux/FreeBSD | `gpui_platform_linux` (features `wayland`, `x11`) | `gpui_renderer_wgpu` | cosmic-text (`CosmicTextSystem` in `gpui_renderer_wgpu`) |
| Web (wasm) | `gpui_platform_web` | `gpui_renderer_wgpu` | cosmic-text plus browser fonts |

Each renderer draws the same `Scene` primitives with its own shaders (`.metal`, `shaders.hlsl`,
`shaders.wgsl`); a change to a primitive or its shader-shared struct has to be made in all three.
In this fork, `gpui_renderer_wgpu/build.rs` compiles the WGSL to SPIR-V at build time so Vulkan
devices skip WGSL parsing at startup.

**Supporting crates**: `gpui_macros` (`#[gpui::test]`, derives), `sum_tree` (B-tree with summaries,
used by lists), `refineable`, `gpui_shared_string`, `gpui_util`, `http_client`, `bench_metrics`
(Criterion measurements beyond wall time, behind `bench-support`), and `gpui_visual_tests`
(renders a scene catalog to images for cross-commit/cross-platform comparison).

## Features that matter

- `test-support`: test helpers and the test platform. Applications may enable it in production, so
  behavior that must differ in tests checks `cx.is_test()`, not this feature.
- `bench-support`: benchmark seams; keep benchmarks off `test-support`.
- `headless-renderer`, `text-system`: real renderer/text system without a window, used by the shared
  `gpui_platform` suites.
- `gpui_platform` defaults to `multithreaded` web builds (nightly only); Linux apps enable `wayland`
  and/or `x11` explicitly.
