# Akali

**Akali** is a lightweight, Windows-first fork of [Zed](https://github.com/zed-industries/zed) focused on traditional software development, native tooling, fast startup, and low memory consumption (`< 500 MB` RAM target for normal editing).

It preserves Zed's GPU-accelerated editor engine (`gpui`, `editor`, `project`, `workspace`) while removing unnecessary default AI, collaboration, audio, and notebook overhead.

## Key Focus Areas

- **Windows-First Native Experience:** Native DirectX 11 + DirectWrite rendering (`gpui_windows`), Windows ConPTY terminal (`powershell.exe`, `pwsh`, `cmd.exe`), Win32 single-instance & filesystem integration.
- **Full Development Tooling:**
  - **Editor & IntelliSense:** Tree-sitter syntax highlighting, full LSP support (including `clangd` for C/C++), diagnostics, rename, code actions, semantic highlighting, multi-cursor, split panes.
  - **Debugger (DAP):** Native Debug Adapter Protocol UI with CodeLLDB and GDB (`-i=dap`), conditional/hit-count breakpoints, watch expressions, call stack, locals, debug console, and memory inspection.
  - **Git:** Status, inline/multi-file diff, hunk & range staging, commits, branches, stashes, blame, file history, commit graph, and conflict resolution.
  - **Terminal:** Multi-session integrated terminal powered by `alacritty_terminal` + Windows ConPTY.
- **Streamlined Default Build (Roadmap):**
  - Default AI agent UI, multi-provider LLM crates, Zeta/Codestral edit prediction, web search, multiplayer/collab + LiveKit audio, Jupyter REPL, and Dev Containers are gated off by default.
  - **Opt-in GitHub Copilot Inline:** Official `@github/copilot-language-server` inline completions remain compiled into the default Windows binary, remaining completely idle (zero background processes) unless explicitly enabled and signed in by the user.

## Building on Windows

See [docs/WINDOWS.md](./docs/WINDOWS.md) for full prerequisites and troubleshooting.

Quickstart (from PowerShell, using MSVC with Spectre-mitigated libraries):

```powershell
cmd /c '"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.36 && cargo build --release -p zed'
```

## Documentation

- [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) — Crate layout, subsystem wiring, and AI/non-core coupling map.
- [docs/WINDOWS.md](./docs/WINDOWS.md) — Windows build requirements, GPU/ConPTY/C++/Debugger setup.
- [docs/PERFORMANCE.md](./docs/PERFORMANCE.md) — Memory budget (`< 500 MB`), benchmark methodology, and measured baselines.
- [docs/ROADMAP.md](./docs/ROADMAP.md) — Prioritized implementation roadmap (Phases 0–5).
- [AGENTS.md](./AGENTS.md) — Repository guidelines for coding agents.

## Licensing

Akali inherits Zed's licensing:
- Editor and application crates (`crates/zed`, `crates/editor`, `crates/workspace`, `crates/project`, `crates/git`, `crates/dap`, `crates/terminal`, etc.) are licensed under **`GPL-3.0-or-later`** ([LICENSE-GPL](./LICENSE-GPL)).
- Framework and extension API crates (`crates/gpui`, `crates/gpui_windows`, `crates/gpui_wgpu`, `crates/extension_api`) are licensed under **`Apache-2.0`** ([LICENSE-APACHE](./LICENSE-APACHE)).
- Third-party dependency license compliance is checked with `cargo-about` using `script/licenses/zed-licenses.toml` (AGPL dependencies are not permitted).
