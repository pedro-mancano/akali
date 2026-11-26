# Akali Architecture Overview

Akali builds directly on upstream Zed's modular Cargo workspace (200+ crates) assembled by `crates/zed` (`src/main.rs` and `src/zed.rs`). Core editing, project management, LSP, DAP, Git, and terminal subsystems are cleanly separated from AI, collaboration, and notebook features.

## 1. Core Subsystem Layers

| Layer | Primary Crates | Responsibilities |
| :--- | :--- | :--- |
| **Platform & Rendering** | `gpui`, `gpui_platform`, `gpui_windows`, `ui`, `theme`, `theme_settings`, `component` | Hardware-accelerated UI framework. On Windows, `gpui_windows` implements rendering via **DirectX 11**, text shaping via **DirectWrite**, composition via **DirectComposition**, input via **DirectManipulation**, and accessibility via **AccessKit**. |
| **Text, Syntax & Diffs** | `sum_tree`, `rope`, `text`, `language`, `grammars`, `languages`, `multi_buffer`, `buffer_diff` | Rope/sum-tree text storage, incremental Tree-sitter parsing (18 bundled grammars in `crates/grammars` via `load-grammars`), language configs, and virtual multi-file buffers for diffs/search/diagnostics. |
| **Editor & IntelliSense** | `editor`, `lsp`, `search`, `diagnostics`, `outline`, `outline_panel`, `call_hierarchy`, `vim` | Code editor surface, multi-cursor, split panes, LSP completions/hover/rename/code-actions/semantic-tokens, and the `edit_prediction_types` trait hook for inline ghost-text suggestions. |
| **Workspace & Project** | `fs`, `worktree`, `project`, `workspace`, `db`, `sqlez`, `settings`, `task` | Filesystem abstraction (`notify`, `dunce`, `trash`), worktree indexing, LSP lifecycle, task runner, SQLite persistence, and dock/panel management. |
| **Debugger (DAP)** | `dap`, `dap_adapters`, `debugger_ui`, `debugger_tools` | Debug Adapter Protocol client, built-in adapters (`CodeLldbDebugAdapter`, `GdbDebugAdapter`, Python, JS, Go), breakpoints (standard, conditional, hit-count, exception), watches, locals, call stack, console, and `MemoryView`. |
| **Git Integration** | `git`, `git_ui`, `git_ui_core`, `git_hosting_providers` | CLI-backed Git client (`git.exe`), status panel, inline/multi-file diffs, hunk & range staging, commit modal, branch/stash pickers, blame, history, commit graph, and conflict resolution. |
| **Terminal** | `terminal`, `terminal_view` | `alacritty_terminal` emulation + Windows ConPTY (`conpty.dll`), multi-session tabs/splits, PowerShell/CMD/Nushell support. |
| **Extensions** | `extension`, `extension_api` (`v0.8.0`), `extension_host`, `extensions_ui` | Sandboxed WASM (`wasm32-wasip2`, `wit-bindgen`, `wasmtime`) extension runtime supporting languages, grammars, LSPs, DAP adapters/locators, themes, snippets, slash commands, MCP context servers, and `language_model_providers`. |

## 2. AI & Non-Core Subsystem Coupling Map

To remove default bloat while keeping upstream `zed-industries/zed` merges clean, Akali uses Cargo feature-gating at the integration boundaries rather than deleting upstream crates from the repository.

### 2.1 Cargo Feature Flags (`crates/zed/Cargo.toml`)

`default = ["copilot-inline"]`

| Feature | Default | Controls |
| :--- | :---: | :--- |
| `copilot-inline` | **On** | `copilot`, `copilot_ui`, `settings_ui/copilot-inline`, and the lean Copilot-only `edit_prediction_registry` (idle / zero child processes until enabled by user). |
| `ai` | **Off** | `agent`, `agent_ui`, `agent_skills`, `acp_thread`, `acp_tools`, `language_model`, `language_models`, `edit_prediction`, `codestral`, `copilot_chat`, `prompt_store`, `sidebar`, `web_search`, `web_search_providers`, `git_ui/ai`, `language_tools/ai`, `settings_ui/ai`, `copilot/copilot-chat`, `copilot_ui/copilot-chat`. |
| `collab` | **Off** | `collab_ui`, `call`, `channel`, `audio`, `title_bar/collab`, `git_ui/call`, `settings_ui/audio` (eliminates `livekit_client` / `webrtc-sys`). |
| `repl` | **Off** | `repl` (Jupyter notebook & kernel support, `quick_action_bar::repl_menu`). |
| `dev-containers` | **Off** | `dev_container`, `recent_projects/dev-containers`. |
| `zed-cloud` | **Off** | `auto_update`, `auto_update_ui`, `crashes`, `reliability`, outbound `zed.dev` telemetry uploads (`client/zed-cloud`), startup Zed cloud auth, and title bar Zed Sign-In (`title_bar/zed-cloud`). |

### 2.2 Gated Crate Boundaries & Keymap Strategy
1. **`crates/zed` (`src/main.rs`, `src/zed.rs`, `src/zed/app_menus.rs`, `src/zed/open_listener.rs`, `src/zed/quick_action_bar.rs`, `src/zed/edit_prediction_registry.rs`):**
   - Eager init calls, `AgentPanel`, `CollabPanel`, `Sidebar`, `repl_menu`, `crashes`, `auto_update`, and `watch_user_agents_md` are guarded behind `#[cfg(feature = "...")]`.
   - `load_default_keymap` uses `KeymapFile::load_asset_allow_partial_failure` when `ai`/`collab`/`repl` are off so `assets/keymaps/*.json` remain unmodified for clean upstream merges.
2. **`crates/git_ui` (`ai` feature, off by default):** Gates `language_model`, `language_model_selector`, `prompt_store` (AI commit-message generator), and Agent conflict-resolution / branch-diff review buttons.
3. **`crates/title_bar` (`ai` and `collab` features, off by default):** Gates `call`, `channel`, `livekit_client`, and `UseClassicLayout` / `UseAgenticLayout` panel layout switcher.
4. **`crates/settings_ui` (`audio`, `ai`, `copilot-inline` features):** Gates audio device pages, LLM/agent/MCP/skill pages, Agent Panel settings, and non-Copilot edit-prediction providers/data-collection; exposes a dedicated **GitHub Copilot** settings page with an **Off / GitHub Copilot** opt-in toggle.
5. **`crates/editor`, `crates/diagnostics`, `crates/onboarding`, `crates/workspace` (`ai` feature, off by default):** Gates `"Add to Agent Thread"` context menu entries, `"Inline Assist"` diagnostics button, `"Agent Setup"` onboarding cards, `"Collaborate with Agents"` welcome card, and the Threads Sidebar multi-workspace toggle.
6. **`crates/language_tools` (`ai` feature, off by default):** Gates `edit_prediction` log sync.
7. **`crates/recent_projects` (`dev-containers` feature, off by default):** Gates `dev_container` modal/actions.
8. **`crates/copilot` & `crates/copilot_ui` (`copilot-chat` feature, off by default):** Decoupled from `copilot_chat` so inline completions compile without pulling in chat/LLM crates.
9. **Shared Lightweight Traits (Kept Intact):** `edit_prediction_types`, `agent_settings`, `context_server`, and `extension_api` remain intact so core crates (`editor`, `workspace`, `project`) stay untouched and future extension-based AI integrations remain possible.
