# Path of Assistant — Rust + Rune rewrite architecture

## Goal

Rebuild the Python FastAPI + Next.js Path of Assistant in this repository (reference version
v1.5.1) as one native Rust desktop application using Rune (`anomalyco/rune`, pinned to `dev`
commit `0a177b4b2ce05ecce3e2dc8b44e55c70a87e6e9d`).
Keep user-visible feature parity, keep local AI CLI support, and run light while Path of Exile 2
uses the machine.

## Shape

- **One native process (`poa-app`)** owns the Rune UI, application state, overlay windows, local
  HTTP compatibility server, and background workers.
- **One spawned local AI CLI process per chat turn** (the user's chosen provider), as today.
- **Two helper binaries** (`poa-tool`, `poa-mcp`) replace `backend/scripts/poe2_tool.py` and
  `backend/mcp_server.py`. They share `poa-core` and can run while the app is closed.
- **No Python, no Node, no browser process.** Rune renders the UI with its own GPU renderer.

## Crates

### `crates/poa-core` — pure domain and persistence

No UI types. Blocking only. All network access goes through `ureq` in small modules with injected
test fakes. Modules:

- `settings` — environment and `.env` loading, defaults, precedence (env > file > default).
- `paths` — data directory resolution and asset lookup.
- `passive_tree` — tree data model, BFS shortest path, stat aggregation, compact layout export.
- `item_parser` — PoE 2 Ctrl+C item text parser (EN plus known localized labels), item splitting,
  and `split_typed_text` (separates typed chat text from a pasted item block).
- `weapon_dps` — base weapon damage math, local mods, quality.
- `item_text_table` — game text table for offline translation.
- `item_translate` — offline translation, AI CLI fallback contract, acceptance checks.
- `item_compare` — slot normalization, candidate vs equipped comparison, warnings, impact.
- `pob_parser` — share-code decoding, XML parsing, PoB2/Mobalytics build variants.
- `pob_sync` — local PoB2 file discovery and sync.
- `mobalytics_parser` — Mobalytics page fetch and parse.
- `pob_engine` — Windows PoB2 Lua calculation bridge behind a safe interface; other targets
  return the same unavailable codes as today.
- `trade` — trade search link builder.
- `trade_price` — opt-in live price check with rate limits, shared state file, disclosure.
- `sessions` — SQLite session store with the existing schema and migrations. Messages keep their
  `comparisons` (JSON) column alongside content and sources.
- `app_settings` — `app_settings.json` read/write for opt-in settings.
- `cache` — bounded in-memory TTL cache; optional Redis backend when `REDIS_URL` is set.
- `http` — bounded blocking HTTP client wrapper and `Fetcher` trait for tests.

### `crates/poa-agent` — agent orchestration

- `prompts` — system prompt, fresh and resumed prompts, build compaction, precomputations,
  attached items and images, Turkish language directive.
- `providers` — the 10 local CLI providers: command construction, streaming JSON event parsing,
  timeouts, fallback provider, quota cooldown.
- `chat` — turn orchestration, event stream, session and build persistence hooks, image saving and
  cleanup.
- `equip` — `equip-compared` tool contract and overlay equip flow.
- `hub` — overlay state, preferences, latest comparison, client log state, subscriber fan-out.
- `client_log` — PoE 2 `Client.txt` tailer.

### `crates/poa-tools` — helper binaries

- `poa-tool` — deterministic CLI subcommands (`tree-search`, `tree-path`, `tree-nearby`,
  `wiki-search`, `wiki-page`, `items`, `skills`, `trade-link`, `trade-price`, `equip-compared`).
- `poa-mcp` — stdio MCP server exposing the same 14 tools.

### `crates/poa-app` — Rune desktop app

- `main` — window specs (main workspace, overlay window), app hooks, single instance, fonts.
- `theme` — palette, type scale, metrics, shared styles matching the current UI.
- `icons` — bundled SVG icon set replacing Lucide.
- `bridge` — worker threads, `Latest` queries, cancellation, polling loop; no UI blocking.
- `state` — one `State` struct; all views are pure functions over borrows.
- `views/chat` — sidebar, workspace tabs, chat toolbar, composer, streaming messages,
  attachments, and item comparison cards.
- `views/build` — equipment paperdoll, skills grid, passive tree canvas, comparison card.
- `views/modals` — build memory, item paste, settings, overlay settings.
- `views/overlay` — mini pill, compare popup, drawer HUD.
- `platform` — foreground-window check, global hotkey, clipboard watcher, overlay click-pass and
  positioning.
- `local_api` — loopback HTTP control server bound to `127.0.0.1` with a per-process token.

## Data compatibility

- `assets/data/{tree.json,item_text_turkish.json,weapon_bases.json}` copied from the original
  repository (MIT).
- Persistent files keep original formats: `sessions.db`, `app_settings.json`,
  `trade_price_state.json`, `pob_builds/`, `overlay_prefs.json`, `overlay_settings.json`.
- Data directory resolution: `POA_DATA_DIR` if set; else the platform user data directory
  (`~/Library/Application Support/Path of Assistant` on macOS, `%APPDATA%\Path of Assistant` on
  Windows, `$XDG_DATA_HOME/path-of-assistant` on Linux). Users can copy an existing
  `backend/data` directory there to migrate.
- The local HTTP REST API is not required by the native UI. The app runs a loopback-only control
  server for tool callbacks (`poa-tool equip-compared`) and `/api/health`. The MCP server and CLI
  preserve their full original contracts.

## Threading and resources

- The Rune UI thread never performs blocking I/O, parsing of large files, or network calls.
- One bounded worker pool for `Latest` queries; one thread per chat turn; one client-log timer.
- Every request carries a generation counter so stale replies are dropped.
- All buffers, queues, histories, and caches have explicit bounds.
- No runtime starts when idle.

## Testing

- Port the Python test suite module by module with the same fixtures and edge cases.
- Use fake `Fetcher` and fake CLI scripts; no live network or real AI calls in tests.
- Headless Rune runtime tests for views, interactions, and accessibility.
- Add a differential fixture check against the Python implementation for deterministic engines.

## Risks

- Rune is pre-release; API changes require a pin bump and re-check.
- Windows PoB2 Lua bridge needs unsafe FFI isolated in one module and skipped on other platforms.
- OS hotkey, foreground detection, and clipboard gating need per-platform checks.
- Passive tree canvas performance needs a frame-budget check with the full 5,422-node tree.
- Turkish and other localized glyphs need the bundled fonts to cover latin-ext.
