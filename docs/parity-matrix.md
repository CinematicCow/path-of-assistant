# Parity matrix

Reference: the Python/Next.js app in this repository (v1.5.1).
Target: `crates/poa-core`, `crates/poa-agent`, `crates/poa-tools`, `crates/poa-app`.

## Domain and storage

| Feature | Original | Rust target | Task |
|---|---|---|---|
| Settings, env and `.env` precedence | `backend/app/config.py` | `poa-core::settings` | T-001 |
| Data directory and data files | `backend/app/sessions.py:10`, `pob_parser.py` paths | `poa-core::paths` | T-001 |
| Bounded HTTP fetch | `httpx` call sites | `poa-core::net` | T-001 |
| TTL cache (memory; Redis optional) | `backend/app/cache.py` | `poa-core::cache` | T-001, later Redis |
| Passive tree queries and layout | `backend/app/passive_tree.py`, `main.py:233-286` | `poa-core::passive_tree` | T-002 |
| Item text parsing | `backend/app/item_parser.py` | `poa-core::item_parser` | T-003 |
| Typed-text splitting | `backend/app/item_parser.py:437` | `poa-core::item_parser` | T-003 |
| Weapon DPS math | `backend/app/weapon_dps.py` | `poa-core::weapon_dps` | T-003 |
| Sessions and messages (SQLite) | `backend/app/sessions.py` | `poa-core::sessions` | T-004 |
| Message comparisons storage | `backend/app/sessions.py:104-338` | `poa-core::sessions` | T-004 |
| Game text table | `backend/app/item_text_table.py`, `data/item_text_turkish.json` | `poa-core::item_text_table` | next wave |
| Item translation + AI fallback | `backend/app/item_translate.py` | `poa-core::item_translate` | next wave |
| Item compare, verdicts, reasons | `backend/app/item_compare.py` | `poa-core::item_compare` | next wave |
| PoB2 share-code/XML parse | `backend/app/pob_parser.py` | `poa-core::pob_parser` | next wave |
| PoB2 local discovery and sync | `backend/app/pob_parser.py:835-1067` | `poa-core::pob_sync` | next wave |
| PoB2 Lua character engine | `backend/app/pob_engine/` | `poa-core::pob_engine` | next wave |
| Mobalytics fetch and parse | `backend/app/mobalytics_parser.py` | `poa-core::mobalytics_parser` | next wave |
| Trade search links | `backend/app/tools/trade.py` | `poa-core::trade` | next wave |
| Opt-in live price check | `backend/app/tools/trade_price.py` | `poa-core::trade_price` | next wave |
| Opt-in settings file | `backend/app/app_settings.py` | `poa-core::app_settings` | next wave |
| Client.txt log parsing | `backend/app/client_log.py` | `poa-core::client_log` | T-012 |

## Agent and tools

| Feature | Original | Rust target | Task |
|---|---|---|---|
| 10 CLI provider adapters, quota, fallback | `backend/app/agent.py` | `poa-agent::providers` | T-011 |
| Prompt build, budgets, precompute, Turkish | `backend/app/agent.py:397-1233,224-387` | `poa-agent::prompts` | T-013 |
| Chat turn stream, images, persistence | `backend/app/agent.py:2645-3200`, `main.py:510-568` | `poa-agent::chat` | T-014 |
| Overlay state hub, comparisons, prefs | `backend/app/overlay_state.py`, `main.py:570-875` | `poa-agent::hub` | T-015 |
| Equip/undo/local changes flow | `main.py:888-1300` | `poa-agent::equip` | T-016 |
| Loopback control API | `main.py` overlay callback endpoints | `poa-app::local_api` | T-017 |
| CLI tool (`poe2_tool.py`) | `backend/scripts/poe2_tool.py` | `poa-tools::cli`, bin `poa-tool` | T-018 |
| MCP server (14 tools, stdio) | `backend/mcp_server.py` | `poa-tools::mcp`, bin `poa-mcp` | T-018 |

## Native UI (Rune)

| Feature | Original | Rust target | Task |
|---|---|---|---|
| Theme, fonts, icons, shared styles | `frontend/src/app/layout.tsx`, `globals.css`, `tailwind.config.ts` | `poa-app::theme`, `icons`, `assets/fonts`, `assets/icons` | T-020 |
| App state, worker bridge, event polling | React state + `lib/api.ts` | `poa-app::state`, `bridge` | T-020 |
| Main layout, sidebar, env groups, sessions | `ChatInterface.tsx:102-350,1129-1250` | `views::sidebar` | T-021 |
| Import, build stage, tabs, stats strip | `ChatInterface.tsx:505-601,1261-1766` | `views::build_stage` | T-021 |
| Chat composer, attachments, streaming, markdown | `ChatInterface.tsx:275-491,733-1096,1780-2300` | `views::chat` | T-022 |
| Chat toolbar | `ChatToolbar.tsx` | `views::chat` | T-022 |
| Chat item comparison cards | `ChatItemComparison.tsx`, `ChatInterface.tsx:2004` | `views::chat`, `views::comparison` | T-022/T-024 |
| Passive tree canvas | `PassiveTreeCanvas.tsx` | `views::tree` (ZoomPan + canvas) | T-023 |
| Equipment paperdoll | `EquipmentPaperdoll.tsx` | `views::paperdoll` | T-023 |
| Skills grid | `SkillsGrid.tsx` | `views::skills` | T-023 |
| Comparison card and equip panel | `ComparisonCard.tsx`, `ItemEquipPanel.tsx` | `views::comparison` | T-024 |
| Build memory modal | `BuildMemoryModal.tsx` | `views::build_memory` | T-024 |
| Item paste modal | `ItemPasteModal.tsx` | `views::item_paste` | T-024 |
| Settings modal | `SettingsModal.tsx` | `views::settings` | T-024 |
| Overlay HUD (mini/compare/drawer) | `OverlayHUD.tsx` | `views::overlay` | T-025 |
| Overlay settings panel | `OverlaySettingsPanel.tsx` | `views::overlay_settings` | T-025 |
| Overlay window, hotkey, clipboard, foreground | `backend/overlay_app.py` | `poa-app::overlay_window`, `platform` | T-026 |
| Desktop launch, single instance, close behaviour | `launch_app.ps1`, `launch_overlay.ps1` | `poa-app::main` | T-020/T-026 |

## Verification and delivery

| Feature | Original | Rust target | Task |
|---|---|---|---|
| Ported unit/engine tests | `backend/tests/*.py` | crate tests with same fixtures | each task |
| Differential golden fixtures | Python reference | `tests/golden` + comparison script | T-030 |
| Headless Rune UI tests and snapshots | none | `crates/poa-app/tests` | T-020..T-026 |
| Manual and README | `README.md`, `SETUP.md`, `mcp-setup.md` | `docs/manual`, `README.md` | T-031 |
| Packaging | Docker/VBS/PS1 launch | Rune bundle config | T-032 |
