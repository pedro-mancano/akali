# Akali Development Roadmap

This roadmap tracks the incremental evolution from unmodified upstream Zed (`zed-industries/zed`) to a lightweight, Windows-first IDE. Changes are intentionally staged so every phase can be measured against the Phase 0 baseline.

---

## Phase 0: Repository Setup, Baseline Build & Documentation *(Completed)*
- **Outcome:** Cloned `pedro-mancano/akali` (`6ba65ce3be`), configured `upstream` (`zed-industries/zed`), captured unmodified upstream `Zed.exe` (`v1.27.0`) Windows baseline metrics, and created `AGENTS.md`, `README.md`, and `docs/*`.

## Phase 1: Fork Identity Isolation & Background Network Opt-Out *(Completed)*
- **Outcome:** Updated `APP_NAME` to `"Akali"` (`crates/paths`), Windows `app_identifier()` / `display_name()` to `"Akali*"` (`crates/release_channel`), binary name to `akali.exe` (`crates/zed/Cargo.toml`), and gated `auto_update`, `crashes`, `reliability`, and telemetry flushing behind opt-in `zed-cloud`.

## Phase 2: Feature-Gate Default AI, Collab/Audio/LiveKit, REPL & Dev Containers *(Completed)*
- **Outcome:** Gated `ai`, `collab`, `repl`, and `dev-containers` off by default across `zed`, `title_bar`, `git_ui`, `settings_ui`, `language_tools`, `recent_projects`, `copilot`, and `copilot_ui`, keeping `copilot-inline` compiled in and idle. Built `akali.exe` (`247.07 MB`) cleanly on Windows SDK `10.0.22621.0`; reduced Scenario B Combined Private RAM from `224.34 MB` to `125.81 MB` (`-43.9%`) with `0` child processes and `0.000 s` idle CPU.

## Phase 3: Strict Non-Copilot AI Removal & Opt-In Copilot Inline Polish *(Completed)*
- **Outcome:** Removed all remaining non-Copilot AI UI, keybindings, onboarding cards, context menu entries, agent layout switches, and Agent/Zeta/Data Collection settings from the default `copilot-inline` build across `zed`, `diagnostics`, `editor`, `git_ui`, `onboarding`, `title_bar`, `workspace`, and `settings_ui`. Added a dedicated **GitHub Copilot** settings page with an **Off / GitHub Copilot** opt-in toggle and immediate handle cleanup on disable. Verified `copilot` (`11/11`), `release_channel` (`1/1`), and `paths` (`0/0`) tests pass, rebuilt `akali.exe` (`246.81 MB`), and confirmed `0` child processes and `< 150 MB` RAM at startup.
- **Note:** Live interactive `OAuth` device-flow sign-in and `Tab` completion acceptance with a GitHub Copilot subscription remains to be exercised interactively by the user.

## Phase 4: Windows-First Tooling Hardening (Terminal, Debugger, C/C++, Git) *(Next)*
- **What:**
  - **Terminal:** Investigate the `Failed to load conpty.dll` warning in `Akali.log`, validate Windows `PtyProcessInfo` tracking in `crates/terminal/src/terminal.rs`, and verify Win32 Job Object child-process cleanup on tab/window close.
  - **Debugger:** Validate and polish Windows `CodeLLDB` and MSYS2 `GDB` (`-i=dap`) launch, attach, conditional/hit-count breakpoints, watches, locals, call stack, and `MemoryView`.
  - **C/C++ (`clangd`):** Validate `clangd` Windows auto-download, `compile_commands.json` workflows, and memory-bounded default flags.
  - **Git:** Profile `git.exe` spawn frequency on Windows (status/diff debouncing) and address any missing merge/rebase UI workflow ergonomics.
- **Why:** Ensures every core development workflow works reliably and responsively on Windows without reinventing existing Zed subsystems.
- **Components:** `crates/terminal`, `crates/dap_adapters`, `crates/debugger_ui`, `crates/languages/src/c.rs`, `crates/git`, `crates/git_ui`.
- **Expected Impact:** Lower idle/save CPU spikes from `git.exe` on Windows, zero orphaned terminal child processes, reliable native C/C++ debugging.
- **Potential Regressions:** Stale Git status if debounced too aggressively; ConPTY handle lifetime edge cases.
- **Validation:** Terminal process cleanup test, end-to-end C++ debug session (breakpoints, conditions, watches, memory view), and Git staging/hunk/commit/diff/rebase verification.

## Phase 5: Profiling-Driven Memory & Startup Optimization (`< 500 MB` Target)
- **What:** Use Windows ETW (`etw_tracing`) and heap/memory profiling to drive targeted optimizations: lazy theme loading (active theme instead of `LoadThemes::All`), Tree-sitter syntax tree & DirectX atlas cache bounds, and Windows worktree/watcher ignore tuning.
- **Why:** Evidence-based optimization toward `< 500 MB` RAM for normal editing without sacrificing correctness or scrolling/typing smoothness.
- **Components:** `crates/theme_settings`, `crates/gpui_windows`, `crates/worktree`, `crates/editor`.
- **Expected Impact:** Reduced cold-start time, lower steady-state `zed.exe` RAM, and bounded GPU atlas memory.
- **Potential Regressions:** Theme-picker preview latency or glyph atlas thrashing if cache bounds are too small.
- **Validation:** Re-run Phase 0 benchmark suite and record final numbers in [docs/PERFORMANCE.md](./PERFORMANCE.md).
