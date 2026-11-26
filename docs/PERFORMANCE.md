# Akali Performance & Memory Budget

## 1. Targets

- **Normal Editing Target:** `< 500 MB` total combined RAM (`akali` + active developer tooling).
- **Editor Process Budget (`zed.exe`):** Target `< 200 MB` Private Working Set for typical multi-file editing, leaving headroom for external language servers (`clangd`, `rust-analyzer`), debuggers (`codelldb`, `gdb`), and ConPTY terminals.
- **Zero Idle AI Overhead:** `0 MB` RAM and `0` background processes for AI/Copilot when not explicitly enabled by the user.
- **Fast Cold Startup & Minimal Idle CPU:** Sub-second window creation and near-zero CPU usage at idle.

> **Note:** `< 500 MB` is an optimization target, not a hard guarantee—especially for external C++ language servers (`clangd`) on very large codebases, which must be governed separately via PCH/index flags.

---

## 2. Measurement Methodology (Windows 11)

All measurements are taken in an isolated temporary `--user-data-dir` profile (`$env:TEMP\akali-*-profile`) so existing user settings/extensions do not skew results:

1. **Scenario A (Cold Launch, Empty Workspace):**
   - Launch binary with `--user-data-dir <temp_dir>`.
   - Measure wall-clock time until `MainWindowHandle != 0`.
   - Wait 15s to settle, then sample `WorkingSet64`, `PrivateMemorySize64`, thread count, handle count, 5s idle CPU delta, and all recursive child processes (`Win32_Process`).
2. **Scenario B (Workspace + Large File):**
   - Launch binary with `--user-data-dir <temp_dir> c:\Users\pedro\Documents\akali c:\Users\pedro\Documents\akali\crates\editor\src\editor.rs`.
   - Wait 25s to settle, then sample the same metrics including all child processes.

---

## 3. Baseline & Phase Comparison

### Phase 0 Baseline: Unmodified Upstream Zed (`v1.27.0`, installed `Zed.exe`)
*(Measured 2026-11-25 on Windows 11 Pro `10.0.26200`, 32 GB RAM. Upstream source build from `6ba65ce3be` could not complete unmodified because `webrtc-sys` requires Windows 11 SDK `10.0.26100.0`.)*

| Metric | Scenario A (Empty) | Scenario B (Workspace + `editor.rs`) | Notes |
| :--- | :---: | :---: | :--- |
| **Binary Size (`Zed.exe`)** | `250.49 MB` | `250.49 MB` | Official upstream release binary |
| **Time to Window** | `874 ms` | `456 ms` | Cold vs warm OS cache |
| **Main Process Working Set** | `162.22 MB` | `223.87 MB` | `Zed.exe` |
| **Main Process Private Bytes** | `171.92 MB` | `219.59 MB` | `Zed.exe` |
| **Child Processes** | 1 (`Zed.exe` crash handler: `18.07 MB` WS / `4.82 MB` Priv) | 1 (`Zed.exe` crash handler: `18.09 MB` WS / `4.75 MB` Priv) | Crashpad/crash-handler child process |
| **Total Combined Working Set** | `180.29 MB` | `241.96 MB` | Main + children |
| **Total Combined Private Bytes** | `176.74 MB` | `224.34 MB` | Main + children |
| **Threads / Handles** | `105` / `1246` | `90` / `1146` | — |
| **Idle CPU (5s delta)** | `0.000 s` | `0.094 s` | — |

### Post-Phase 1+2 Comparison (Akali Default Windows Build, `6ba65ce3be` + Phase 1–2)
*(Measured 2026-11-25 on Windows 11 Pro `10.0.26200`, 32 GB RAM, `C:\t\release\akali.exe` with `default = ["copilot-inline"]`.)*

| Metric | Upstream Zed (`v1.27.0`) | Akali (Phase 1+2) | Delta |
| :--- | :---: | :---: | :---: |
| **Binary Size** | `250.49 MB` | `247.07 MB` | `-3.42 MB` |
| **Scenario A — Time to Window** | `874 ms` | `796 ms` | `-78 ms (-8.9%)` |
| **Scenario A — Main Working Set** | `162.22 MB` | `148.30 MB` | `-13.92 MB (-8.6%)` |
| **Scenario A — Main Private Bytes** | `171.92 MB` | `128.70 MB` | `-43.22 MB (-25.1%)` |
| **Scenario A — Total Combined Private** | `176.74 MB` | `128.70 MB` | `-48.04 MB (-27.2%)` |
| **Scenario A — Child Processes / Threads / Handles** | `1` / `105` / `1246` | `0` / `99` / `1076` | `-1` child, `-6` threads |
| **Scenario B — Time to Window** | `456 ms` | `355 ms` | `-101 ms (-22.1%)` |
| **Scenario B — Main Working Set** | `223.87 MB` | `143.36 MB` | `-80.51 MB (-36.0%)` |
| **Scenario B — Main Private Bytes** | `219.59 MB` | `125.81 MB` | `-93.78 MB (-42.7%)` |
| **Scenario B — Total Combined Working Set** | `241.96 MB` | `143.36 MB` | `-98.60 MB (-40.7%)` |
| **Scenario B — Total Combined Private** | `224.34 MB` | `125.81 MB` | `-98.53 MB (-43.9%)` |
| **Scenario B — Child Processes / Threads / Handles** | `1` / `90` / `1146` | `0` / `73` / `1006` | `-1` child, `-17` threads |
| **Scenario B — Idle CPU (5s delta)** | `0.094 s` | `0.000 s` | `-0.094 s` |

> **Verified (Phase 3, `246.81 MB` `akali.exe`):** Zero `copilot-language-server`, `node`, or crash-handler child processes are spawned at startup or idle when Copilot is disabled. Post-Phase 3 isolated smoke check (`--user-data-dir`): Scenario A measured `876 ms` TTW, `142.55 MB` Working Set / `126.32 MB` Private, `0` child processes; Scenario B measured `109.18 MB` Working Set / `99.82 MB` Private, `0` child processes, `0.000 s` idle CPU, and `0` startup errors.

### Not Yet Benchmarked (Planned in Phase 4)
- `clangd.exe` on a representative C/C++ project
- Active `codelldb` / `gdb -i=dap` debug session
- Active ConPTY terminal session (`powershell.exe` / `cmd.exe`)
- Active `@github/copilot-language-server` session when opted in

---

## 4. Identified Bottlenecks & Optimization Hypotheses (Phases 1–5)

1. **Eager Startup & Unused Subsystems (`crates/zed/src/main.rs`):** Unconditionally initializes ~35+ AI crates, `collab_ui`/`call`/`audio`/`livekit_client`, `repl`, `dev_container`, `auto_update`, `crashes` (spawns a persistent child process), and `telemetry`.
2. **Eager Theme Loading (`crates/theme_settings`):** `LoadThemes::All` loads all bundled themes at startup instead of only the active theme.
3. **External Toolchain Footprint (`clangd`, `git.exe`):** `clangd` RAM dominates C++ editing sessions unless configured with `--pch-storage=disk` and bounded indexing; Windows `git.exe` spawns add CPU spikes on save/focus.
4. **GPU Atlas & Syntax Tree Retention:** Bound DirectX 11 sprite atlas growth and Tree-sitter parse tree retention for background buffers.
