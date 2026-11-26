# Akali Coding Agent Guidelines

Akali is a lightweight, Windows-first fork of [Zed](https://github.com/zed-industries/zed) focused on traditional software development, native tooling (LSP/clangd, DAP, Git, ConPTY terminal), fast startup, and a `< 500 MB` RAM editing target.

## Project-Wide Principles

* **Leverage Zed, do not reinvent it:** Extend existing crates (`editor`, `workspace`, `project`, `dap`, `git`, `terminal`) rather than introducing parallel implementations.
* **Preserve upstream mergeability:** Prefer Cargo feature flags and thin wiring changes in `crates/zed` over deleting upstream crates or refactoring core internals. Keep non-default subsystems (`ai`, `collab`, `repl`, `dev-containers`) feature-gated off by default rather than removing their crates from disk unless explicitly instructed.
* **Windows-first, without breaking Unix unnecessarily:** Optimize for Windows 10/11 (MSVC, DirectX 11, ConPTY, Win32 process management) when simpler and faster, while keeping Linux/macOS builds intact unless there is a compelling reason not to.
* **Opt-in Copilot inline:** GitHub Copilot inline completions (`crates/copilot`) are compiled into the default Windows binary but must remain completely idle (zero background processes, zero network/memory overhead) until explicitly enabled and authenticated by the user.
* **Respect the `< 500 MB` target:** Avoid eager startup initialization, unbounded caches, unnecessary background indexing, and redundant subprocess spawning. Measure before and after performance-sensitive changes.
* **Keep documentation accurate:** Update `docs/ARCHITECTURE.md`, `docs/WINDOWS.md`, `docs/PERFORMANCE.md`, or `docs/ROADMAP.md` when subsystem boundaries, build steps, or performance baselines change.

## Windows Build Environment

When multiple MSVC toolchains are installed, ensure you initialize the environment that includes **C++ Spectre-mitigated libraries** before running `cargo`:

```bat
"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.36
```

See [docs/WINDOWS.md](./docs/WINDOWS.md) for full prerequisites.

---

# Rust Coding Guidelines

* Prioritize code correctness and clarity. Speed and efficiency are secondary priorities unless otherwise specified.
* Do not write organizational comments or comments that summarize the code. Comments should only be written in order to explain "why" the code is written in some way in the case there is a reason that is tricky / non-obvious.
* Prefer implementing functionality in existing files unless it is a new logical component. Avoid creating many small files.
* Avoid using functions that panic like `unwrap()`, instead use mechanisms like `?` to propagate errors.
* Be careful with operations like indexing which may panic if the indexes are out of bounds.
* Never silently discard errors with `let _ =` on fallible operations. Always handle errors appropriately:
  - Propagate errors with `?` when the calling function should handle them
  - Use `.log_err()` or similar when you need to ignore errors but want visibility
  - Use explicit error handling with `match` or `if let Err(...)` when you need custom logic
  - Example: avoid `let _ = client.request(...).await?;` - use `client.request(...).await?;` instead
* When implementing async operations that may fail, ensure errors propagate to the UI layer so users get meaningful feedback.
* Never create files with `mod.rs` paths - prefer `src/some_module.rs` instead of `src/some_module/mod.rs`.
* When creating new crates, prefer specifying the library root path in `Cargo.toml` using `[lib] path = "...rs"` instead of the default `lib.rs`, to maintain consistent and descriptive naming (e.g., `gpui.rs` or `main.rs`).
* Avoid creative additions unless explicitly requested.
* Use full words for variable names (no abbreviations like `q` for `queue`).
* Use variable shadowing to scope clones in async contexts for clarity, minimizing the lifetime of borrowed references:
  ```rust
  executor.spawn({
      let task_ran = task_ran.clone();
      async move {
          *task_ran.borrow_mut() = true;
      }
  });
  ```

# Timers in Tests

* In GPUI tests, prefer GPUI executor timers over `smol::Timer::after(...)` when you need timeouts, delays, or to drive `run_until_parked()`:
  - Use `cx.background_executor().timer(duration).await` (or `cx.background_executor.timer(duration).await` in `TestAppContext`) so the work is scheduled on GPUI's dispatcher.
  - Avoid `smol::Timer::after(...)` for test timeouts when you rely on `run_until_parked()`, because it may not be tracked by GPUI's scheduler and can lead to "nothing left to run" when pumping.

# GPUI

GPUI is a UI framework which also provides primitives for state and concurrency management.

## Context

Context types allow interaction with global state, windows, entities, and system services. They are typically passed to functions as the argument named `cx`. When a function takes callbacks they come after the `cx` parameter.

* `App` is the root context type, providing access to global state and read and update of entities.
* `Context<T>` is provided when updating an `Entity<T>`. This context dereferences into `App`, so functions which take `&App` can also take `&Context<T>`.
* `AsyncApp` and `AsyncWindowContext` are provided by `cx.spawn` and `cx.spawn_in`. These can be held across await points.

## `Window`

`Window` provides access to the state of an application window. It is passed to functions as an argument named `window` and comes before `cx` when present. It is used for managing focus, dispatching actions, directly drawing, getting user input state, etc.

## Entities

An `Entity<T>` is a handle to state of type `T`. With `thing: Entity<T>`:

* `thing.entity_id()` returns `EntityId`
* `thing.downgrade()` returns `WeakEntity<T>`
* `thing.read(cx: &App)` returns `&T`.
* `thing.read_with(cx, |thing: &T, cx: &App| ...)` returns the closure's return value.
* `thing.update(cx, |thing: &mut T, cx: &mut Context<T>| ...)` allows the closure to mutate the state, and provides a `Context<T>` for interacting with the entity. It returns the closure's return value.
* `thing.update_in(cx, |thing: &mut T, window: &mut Window, cx: &mut Context<T>| ...)` takes a `AsyncWindowContext` or `VisualTestContext`. It's the same as `update` while also providing the `Window`.

Within the closures, the inner `cx` provided to the closure must be used instead of the outer `cx` to avoid issues with multiple borrows.

Trying to update an entity while it's already being updated must be avoided as this will cause a panic.

`WeakEntity<T>` is a weak handle. It has `read_with`, `update`, and `update_in` methods that work the same, but always return an `anyhow::Result` so that they can fail if the entity no longer exists. This can be useful to avoid memory leaks - if entities have mutually recursive handles to each other they will never be dropped.

## Concurrency

All use of entities and UI rendering occurs on a single foreground thread.

`cx.spawn(async move |cx| ...)` runs an async closure on the foreground thread. Within the closure, `cx` is `&mut AsyncApp`.

When the outer cx is a `Context<T>`, the use of `spawn` instead looks like `cx.spawn(async move |this, cx| ...)`, where `this: WeakEntity<T>` and `cx: &mut AsyncApp`.

To do work on other threads, `cx.background_spawn(async move { ... })` is used. Often this background task is awaited on by a foreground task which uses the results to update state.

Both `cx.spawn` and `cx.background_spawn` return a `Task<R>`, which is a future that can be awaited upon. If this task is dropped, then its work is cancelled. To prevent this one of the following must be done:

* Awaiting the task in some other async context.
* Detaching the task via `task.detach()` or `task.detach_and_log_err(cx)`, allowing it to run indefinitely.
* Storing the task in a field, if the work should be halted when the struct is dropped.

A task which doesn't do anything but provide a value can be created with `Task::ready(value)`.

## Elements

The `Render` trait is used to render some state into an element tree that is laid out using flexbox layout. An `Entity<T>` where `T` implements `Render` is sometimes called a "view".

Since `impl IntoElement for SharedString` exists, it can be used as an argument to `child`. `SharedString` is used to avoid copying strings, and is either an `&'static str` or `Arc<str>`.

UI components that are constructed just to be turned into elements can instead implement the `RenderOnce` trait, which is similar to `Render`, but its `render` method takes ownership of `self` and receives `&mut App` instead of `&mut Context<Self>`. Types that implement this trait can use `#[derive(IntoElement)]` to use them directly as children.

## Actions & Notify

Actions with no data are defined with `actions!(some_namespace, [SomeAction, AnotherAction])` or `#[derive(Action)]`.
When a view's state has changed in a way that may affect its rendering, it should call `cx.notify()`.
Entity events use `cx.emit(event)` + `impl EventEmitter<EventType> for EntityType {}` + `cx.subscribe(...)`.

## Build & Lint Guidelines

- Use `./script/clippy` instead of `cargo clippy` when running workspace-wide lints.
- Keep `cargo-about` license compliance passing (`script/licenses/zed-licenses.toml`).
