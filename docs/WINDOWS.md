# Building and Developing Akali on Windows

Akali targets **64-bit Windows 10 (1903+) and Windows 11 (22H2+)** on `x86_64` (and `arm64`).

## 1. Prerequisites

1. **Rust Toolchain:**
   - Install [`rustup`](https://www.rust-lang.org/tools/install).
   - `rust-toolchain.toml` pins the exact Rust channel (`1.100.0`) and required targets (`wasm32-wasip2`, `wasm32-unknown-unknown`, `x86_64-unknown-linux-musl`). Running `rustc --version` inside the repo automatically installs the pinned toolchain.
2. **Visual Studio 2022 (or Build Tools) + C++ Workload:**
   - Required components:
     - **MSVC C++ x64/x86 build tools**
     - **C++ Spectre-mitigated libraries for x64/x86** (`Microsoft.VisualStudio.Component.VC.Runtimes.x86.x64.Spectre`)
     - **Windows 10/11 SDK** (`>= 10.0.20348.0`, e.g., `10.0.22621.0` or `10.0.26100.0`). Note: upstream Zed's `webrtc-sys` (used by `collab`/`audio`) requires Windows 11 SDK `10.0.26100.0`, whereas Akali's default build gates off `collab`/`audio` and builds cleanly on `10.0.22621.0+`.
3. **CMake:**
   - Required by native dependencies (`wasmtime-c-api-impl`, etc.). Ensure `cmake.exe` is on `PATH`.
4. **Windows & Git Long Paths:**
   - Required for long dependency checkout paths (e.g., `pet` Python environment tools).
   - Git: `git config --system core.longpaths true`
   - Windows Registry (Administrator PowerShell, reboot required if newly enabled):
     ```powershell
     New-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" -Name "LongPathsEnabled" -Value 1 -PropertyType DWORD -Force
     ```

## 2. Building on Windows

### Multiple MSVC Versions, Command-Line Limits & ThinLTO Memory
1. **Spectre-mitigated libraries:** If Visual Studio has multiple MSVC toolsets installed and the newest one lacks Spectre-mitigated libraries, explicitly select the toolset that has `lib\spectre\x64` via `-vcvars_ver`:
2. **Windows 32 KB `rustc` command-line limit (`os error 206`):** Deep target paths (such as `C:\Users\<user>\Documents\akali\target`) can push `gpui`/`remote` `--extern`/`-L` flags past Windows's 32,767-character `CreateProcess` limit. Map a short drive letter (`subst T: C:\t`) and set `CARGO_TARGET_DIR=T:` to stay well below the limit.
3. **ThinLTO memory on 32 GB machines:** Pass `-j 4` during `--release` builds to prevent parallel `rustc` ThinLTO invocations from hitting LLVM out-of-memory errors.

```powershell
subst T: C:\t
cmd /c '"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.36 && set "CARGO_TARGET_DIR=T:" && cargo build --release -j 4 -p zed'
```

Output binary: `C:\t\release\akali.exe` (or `target\release\akali.exe` when building with default target dir).

For fast local iteration (no LTO, full debuginfo):

```powershell
cmd /c '"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.36 && set "CARGO_TARGET_DIR=T:" && cargo build --profile release-fast -j 4 -p zed'
```

## 3. Windows Runtime Architecture & Tooling Notes

### GPU Rendering (DirectX 11 + DirectWrite)
- `crates/gpui_windows` renders directly with **DirectX 11**, **DirectComposition**, and **DirectWrite** (note: upstream `docs/src/development/windows.md` still contains legacy Vulkan troubleshooting text, but current `gpui_windows` uses DirectX 11).
- Requires a D3D11-capable GPU with vendor drivers installed (not Microsoft Basic Display Adapter).

### Integrated Terminal (ConPTY)
- Uses `alacritty_terminal` backed by Windows **ConPTY** (`conpty.dll` + `OpenConsole.exe` bundled alongside `akali.exe` by `crates/zed/build.rs`, including under Cargo 1.100's `build-dir` layout).
- `PtyProcessInfo` is active on Windows (`crates/terminal/src/terminal.rs`), and supports `powershell.exe`, `pwsh.exe`, `cmd.exe`, and Nushell.

### C / C++ Development (`clangd`)
- `crates/languages/src/c.rs` (`CLspAdapter`) uses `clangd` from `PATH` if present, or automatically downloads and verifies official `clangd-windows-<version>.zip` releases from `clangd/clangd`.
- For MSVC/CMake projects on Windows, generate `compile_commands.json` (e.g., `cmake -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -G Ninja ...` or via CMake presets) so `clangd` resolves headers and preprocessor defines accurately.

### Windows Debugging (CodeLLDB & GDB)
- **CodeLLDB:** Built-in `CodeLldbDebugAdapter` (`crates/dap_adapters/src/codelldb.rs`) auto-downloads `codelldb-win32-x64.vsix` for native `x86_64` debugging.
- **GDB:** Built-in `GdbDebugAdapter` (`crates/dap_adapters/src/gdb.rs`) invokes `gdb -i=dap` (compatible with MSYS2/MinGW-w64 GDB).
- **Note on `vsdbg`:** Microsoft's proprietary `vsdbg`/`cppvsdbg` is intentionally **not** bundled or integrated due to licensing restrictions.
