# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

Helix is a Kakoune/Neovim-inspired text editor written in Rust. The editing model is heavily based on Kakoune with modal editing and multiple selections as core primitives. It features built-in LSP support, tree-sitter-based syntax highlighting, and a terminal UI.

## Building and Running

### Development Commands

**Build:**
- `cargo build` - Debug build (faster compilation for development)
- `cargo build --release` - Release build with optimizations
- `cargo build --profile opt` - Optimized release build with LTO and maximum optimizations

**Run:**
- `cargo run` - Run debug version (much faster to compile)
- `cargo run -- <file>` - Run with a specific file
- `cargo run -- -v <file>` - Run with verbose logging (info level)
- `cargo run -- -vv <file>` - Very verbose (debug level)
- `cargo run -- --log foo.log <file>` - Log to a specific file

**Testing:**
- `cargo test --workspace` - Run all unit tests and documentation tests
- `cargo integration-test` - Run integration tests (alias for `cargo test --features integration --profile integration --workspace --test integration`)
- Set `HELIX_LOG_LEVEL=debug` environment variable for debug logs during integration tests
- On macOS: may need to run `ulimit -n 10240` to avoid "Too many open files" errors during integration tests

**Linting and Formatting:**
- `cargo fmt --all --check` - Check code formatting
- `cargo fmt --all` - Format code
- `cargo clippy --workspace --all-targets -- -D warnings` - Run linter
- `cargo doc --no-deps --workspace --document-private-items` - Generate documentation

**Code Quality:**
- `cargo check` - Quick check for errors without building

### Xtask Commands

Helix uses cargo-xtask for ad-hoc tasks:

- `cargo xtask docgen` - Generate auto-generated documentation files for the mdbook (commands list, language support, etc.)
- `cargo xtask query-check [languages]` - Validate tree-sitter queries for all or specific languages
- `cargo xtask theme-check [themes]` - Validate theme files in runtime/themes/

### Documentation

- `mdbook serve book` - Preview the documentation book at http://localhost:3000
- The book includes auto-generated content that must be regenerated with `cargo xtask docgen` after changes

## Architecture

Helix is organized as a Cargo workspace with multiple crates, each serving a specific purpose:

### Crate Structure

- **helix-stdx**: Extensions to the standard library
- **helix-core**: Core editing primitives (functional, immutable operations)
- **helix-loader**: Building, fetching, and loading external resources (grammars, queries, themes)
- **helix-parsec**: Parser combinator library
- **helix-event**: Event system primitives and async hooks
- **helix-lsp-types**: Language Server Protocol type definitions
- **helix-lsp**: Language server client implementation
- **helix-dap**: Debug Adapter Protocol client
- **helix-vcs**: Version control system integration
- **helix-view**: UI abstractions and document/view management
- **helix-tui**: TUI rendering primitives (forked from tui-rs)
- **helix-term**: Terminal UI implementation and main application (default workspace member)
- **xtask**: Build and maintenance tasks

### Core Concepts

**Text Representation:**
- Uses `Rope` from the ropey library for text storage
- Ropes are cheap to clone, enabling snapshots of text state
- Text modifications use `Transaction` (OT-like change operations)
- Transactions can be inverted for undo and can map selections/positions to new state

**Selections:**
- Multiple selections are a core editing primitive
- Each `Selection` contains one or more `Range` objects
- Each `Range` has a moving `head` and immovable `anchor`
- Single cursor = selection with one range where head == anchor
- Use `Transaction::change` or `Transaction::change_by_selection` to generate text edits

**Syntax:**
- Tree-sitter integration via the `Syntax` type
- Queries for highlighting, indentation, and text objects in `runtime/queries/<lang>/`
- Language configuration in `languages.toml` at repository root

**Document & View:**
- `Document` ties together Rope, Selection(s), Syntax, History, and LSP state
- `View` represents an open split containing a document ID
- Multiple views can display the same document
- Each document stores per-view selections: use `document.selection(view_id)`

**UI Components:**
- `Component` trait for UI widgets (see `helix-term/src/ui/`)
- `Surface` is a buffer for rendering components
- `Rect` defines areas for rendering components
- `Compositor` manages `Layer`s (stack of components)
- Components like `Popup` and `Overlay` can contain child components

**Editor State:**
- `Editor` holds global state: documents, view tree, configuration, language server registry
- Located in helix-view

**Commands:**
- `helix-term/src/commands.rs` contains all editor commands (keybinding actions)
- `helix-term/src/keymap.rs` maps key combinations to commands

**Event System:**
- `helix-event` provides primitives for defining events
- Hooks can be registered to run when events are emitted
- `AsyncHook` enables debounced, cancellable tasks

## Important Files and Directories

- `languages.toml` - Language server and tree-sitter grammar configuration
- `runtime/queries/<lang>/` - Tree-sitter queries (highlights.scm, indents.scm, etc.)
- `runtime/themes/` - Color theme definitions
- `runtime/grammars/` - Compiled tree-sitter grammars (git-ignored, built locally)
- `helix-term/src/commands.rs` - All editor commands
- `helix-term/src/keymap.rs` - Keybinding mappings
- `helix-term/tests/test/helpers.rs` - Integration test helpers
- `docs/architecture.md` - Detailed architecture documentation
- `book/` - mdBook documentation source

## Development Workflow

**Logging:**
- Use `log::info!()`, `log::warn!()`, or `log::error!()` for print debugging
- Run with `-v` flag for info level, `-vv` for debug level
- View logs in editor with `:log-open` command
- Or redirect to file: `cargo run -- --log foo.log` and `tail -f foo.log`

**Language Support:**
- Integrating new languages requires adding tree-sitter grammar and highlight queries
- Configuration goes in `languages.toml`
- Queries go in `runtime/queries/<language-id>/`

**Tree-sitter:**
- Always validate queries after changes: `cargo xtask query-check`
- Indentation requires `indents.scm` query file

**Themes:**
- Theme files in `runtime/themes/`
- Validate with: `cargo xtask theme-check`

**Documentation:**
- Some docs are auto-generated from code (commands, language support)
- Always run `cargo xtask docgen` before committing doc changes
- CI will fail if generated docs are out of sync

## MSRV Policy

Helix follows Firefox's MSRV policy. Current MSRV: 1.82

When updating MSRV, update these three locations:
1. `workspace.package.rust-version` in root `Cargo.toml`
2. `env.MSRV` in `.github/workflows/build.yml`
3. `toolchain.channel` in `rust-toolchain.toml`

## Testing Best Practices

- Write integration tests for new features in `helix-term/tests/`
- Use helpers from `helix-term/tests/test/helpers.rs`
- Integration test format: `test(("#[\n|]#", "ihello world<esc>", "hello world#[|\n]#"))`
  - First string: initial state with selection markers
  - Second string: keys to press
  - Third string: expected final state
- Set `HELIX_LOG_LEVEL=debug` for detailed test logs

## Rust Tooling

- rust-analyzer: If not using Nix dev shell and getting it from rustup, run `rustup component add rust-analyzer`
- The `rust-toolchain.toml` file selects the MSRV toolchain but doesn't auto-download rust-analyzer
- For faster compile times, consider using [mold](https://github.com/rui314/mold) linker
