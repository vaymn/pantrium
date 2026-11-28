# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```sh
docker compose up -d                      # dev PostgreSQL 17 on :5432 (compose.yaml)
cp .env.example .env                      # then `set -a; . ./.env; set +a` before cargo run
cargo run -p pantrium-server              # API on :8080, runs migrations at startup
cargo test                                # all crates
cargo test -p pantrium-core bonus         # single test by name filter
cargo clippy --all-targets
cd frontend && npm install && npm run dev # Vite dev server, proxies /api to :8080
cd frontend && npm run build              # type-check + build to frontend/dist
```

## Layout

- `crates/core`: domain types, business rules, and DB access (`connect()` also runs `sqlx::migrate!`). All logic lives here.
- `crates/server`: axum HTTP API under `/api`, plus serves the built SPA (`PANTRIUM_STATIC_DIR`) with an `index.html` fallback.
- `crates/mcp`: MCP server (stub, SDK not chosen yet). Must call into `pantrium-core`, never duplicate logic.
- `migrations/`: sqlx SQL migrations (PostgreSQL enums for slot/source/dish kind).
- `frontend/`: Vue 3 + Vite + TypeScript.
- `deploy/`: systemd unit for the LXC container.

The repo is on GitHub: `vaymn/pantrium`, private.

## Goal

A calorie tracking app (intake + expenditure) with recipe and meal-prep management, replacing the single-page claude.ai artifact "Carnet de macros" (https://claude.ai/artifact/YN8xB7pfFDfMuSre3ZzrXM). The UI language is French; the user communicates in French.

Planned stack:
- **Backend**: Rust, exposing a simple HTTP API **and** an MCP server (so Claude can log meals/activities directly). Both should share the same domain/service layer rather than duplicating logic.
- **Frontend**: Vue.js, mobile-first (the original artifact is a single phone-width column).
- **Database**: PostgreSQL (the user explicitly does not want SQLite). Use `sqlx` with versioned migrations.

## Deployment

Target is an **LXC container on Proxmox** (not Docker). Plan for: a single statically-linkable Rust binary run as a systemd service, the Vue build served as static files (by the Rust server or a reverse proxy), PostgreSQL installed in the same container or a sibling one, configuration via environment variables (e.g. `DATABASE_URL`).

## Product decisions

- **The MCP is the primary interface**: an agent logs entries and does the nutrition/activity estimation itself. The app never calls an LLM. The Vue frontend is mainly for viewing and correcting.
- Single user today, but **multi-user ready**: every row belongs to a `user_id`; all queries must filter on it.
- Entries carry a free-text `note` (the agent's estimation assumption) instead of the artifact's `source` badge.
- No data import from the artifact.
- Roadmap = GitHub milestones M1 to M5 on `vaymn/pantrium`, with features as issues and tasks as sub-issues.

## Domain model (inherited from the artifact)

Behaviour to preserve when porting:

- **Meal** (`meals`): `date` (YYYY-MM-DD, local), `slot` (`breakfast` | `lunch` | `snack` | `dinner`), `name`, `description`, `kcal` (int), `protein`/`carbs`/`fat` (g, 1 decimal), `createdAt`, `source` (`app` | `claude`), optional `dishId` + `portions` when logged from a dish.
- **Dish** (`dishes`) — two kinds:
  - *batch* (meal prep, e.g. a big pot of soup): `portions` total and `portionsLeft` counter; macros stored **per portion** (user may enter totals for the whole dish, divided by portion count). Logging a meal from it decrements `portionsLeft` by the quantity (half-portion steps); deleting that meal restores portions (capped at `portions`).
  - *recurring*: no counter, always available, optional default `slot`.
  - Tracks `lastUsedAt`; dish suggestions sort by matching current slot, then recency.
- **Activity** (`activities`): `date`, `name`, `minutes`, `kcal` burned, `source`.
- **Goals**: daily `kcal`, `protein`, `carbs`, `fat` (defaults 2200 / 140 / 240 / 75) and body `weightKg` (used for activity estimates).

Business rules:
- **Activity bonus**: 50 % of the day's burned kcal, capped at 400 kcal, added to the daily goal; split 80 % carbs (÷4) / 20 % fat (÷9). Protein goal unchanged.
- Default slot by time of day: <10:30 breakfast, <15:00 lunch, <18:30 snack, else dinner.
- Macro split display uses 4/4/9 kcal per gram.
- Day view: kcal remaining/over, per-macro progress (over when >105 %), meals grouped by slot, 7-day bar chart with goal line and average of logged days.
- The artifact used Claude to estimate macros from a text description or photo (returns JSON `{name, kcal, protein, carbs, fat, note}`) and activity burn ("lower end of the range"). In the new app this role is expected to move to the MCP side.

New scope beyond the artifact: proper **recipes** (ingredients → computed macros) feeding into batch dishes.
