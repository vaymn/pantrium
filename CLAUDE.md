# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```sh
docker compose up -d                      # dev PostgreSQL 17 on :5432 (compose.yaml)
cp .env.example .env                      # then `set -a; . ./.env; set +a` before cargo run
cargo run -p pantrium-server              # API on :8080, runs migrations at startup
cargo test                                # all crates; DB tests need DATABASE_URL (each #[sqlx::test] gets a fresh DB)
cargo test -p pantrium-core bonus         # single test by name filter
cargo clippy --all-targets -- -D warnings # CI fails on any warning; CI also runs `cargo fmt --all --check`
cargo run -p pantrium-mcp                 # MCP over stdio (see docs/mcp.md for client config)
cargo run -p pantrium-server -- set-password <user>       # create a user / set its password (stdin)
cargo run -p pantrium-server -- create-token <user> <name> # API token for the remote MCP
./deploy/build-release.sh                 # release tarball for the LXC (see docs/deploy.md)
./e2e/run.sh                              # browser tests (Playwright in Docker) against a throwaway DB, server on :8090
./e2e/run.sh -g recipe --project desktop  # a single e2e test / project
cd frontend && npm install && npm run dev # Vite dev server, proxies /api to :8080
cd frontend && npm run build              # type-check + build to frontend/dist
```

## Layout

- `crates/core`: domain types, business rules, and DB access. All logic lives here. One module per entity (`meals`, `activities`, `goals`, `dishes`, `ingredients`, `recipes`, `auth`) plus `summary` (day view, ranges). Every function takes the acting `user_id`. Errors are `Error::{NotFound, Validation, Db}`. Updates are partial patches (`*Patch`, `deny_unknown_fields`): absent = unchanged; `null` is rejected (`model::present`) except on clearable fields where it clears (`model::nullable` + `Option<Option<T>>`). Doc comments on input fields become the MCP schema descriptions: always state the unit, an empty `note` clears it. "Today" comes from `clock::today(PANTRIUM_TZ)`, never the host zone. Input structs derive `JsonSchema` because the MCP tools reuse them as tool parameters. Multi-step writes run in one transaction: write helpers that must compose take `impl PgExecutor` (e.g. `meals::insert`), and every write touching `portions_left` (`dishes::eat`, `update`, `adjust_stock`) locks the dish row (`FOR UPDATE`) first; clients change the stock relatively (`adjust_stock`), never by sending back a value they read. Dish macros are stored per portion unrounded (rounding happens on display and in the logged meal); `meals::delete` gives a dish meal's portions back. Queries use runtime `sqlx::query_as` (no compile-time macros, so no DB is needed to build).
- `crates/server`: `lib.rs::app` = axum API under `/api`, remote MCP under `/mcp`, and the built SPA (`PANTRIUM_STATIC_DIR`) with an `index.html` fallback; testable without a socket (`tower::oneshot`). Every data handler takes an `AuthUser` extractor (`auth.rs`): session cookie (browser) or `Authorization: Bearer pnt_…` API token; `/mcp` accepts tokens only and passes `McpUser` to the tools through request extensions. Errors map to 401/404/422/500 with `{"error": ...}`.
- `crates/mcp`: MCP tools built on `rmcp` (official SDK): `#[tool_router]` methods on `Pantrium`. Two transports: stdio binary (fixed `PANTRIUM_DEFAULT_USER`) and `http_service()` (stateless Streamable HTTP, mounted by the server). Each tool takes `ctx: RequestContext<RoleServer>` and resolves its user with `self.uid(&ctx)`, never a global. Domain errors become tool errors (`is_error`) so the agent can fix its call. Server `instructions` explain the estimation conventions to the agent. Must call into `pantrium-core`, never duplicate logic.
- `migrations/`: sqlx SQL migrations (`pantrium_core::MIGRATOR`). Macros are `DOUBLE PRECISION`; kcal rounded to the unit and grams to 0.1 on write. Add a new numbered migration for every schema change (`0002_auth.sql` onwards); never edit an applied one.
- `frontend/`: Vue 3 + Vite + TypeScript with **Nuxt UI v4** (Vue/Vite mode, no Nuxt, `router: false`) on Tailwind v4, theme = Nuxt UI's "Mint" preset (teal/olive, pill buttons and fields, Nunito, Iconoir icons; JS half in `vite.config.ts`, CSS half in `src/main.css`). Use Nuxt UI components (UButton, UCard, UFormField + UInput/USelect, UTabs, UTable…) rather than hand-made ones; forms open in `components/Sheet.vue` (a UModal, footer buttons submit `#sheet-form`). Colour mode is Nuxt UI's (`useColorMode` store: auto/light/dark). Charts stay hand-written SVG (`BarChart.vue`, `WeekChart.vue`) drawn at their real pixel width, coloured through the tokens in `main.css` (`--prot`/`--carb`/`--fat` validated per theme with the dataviz palette validator; re-validate if changed). Icons must exist in `@iconify-json/iconoir` (bundled offline). Node ≥ 22.12 is required. `src/api.ts` is the typed client (mirror any API change there).
- `deploy/`: release build and `install.sh` for the Debian 13 LXC (PostgreSQL, systemd, Caddy HTTPS, nightly `pg_dump`); docs in `docs/deploy.md`.
- Auth data: `users.password_hash` (argon2), `sessions` and `api_tokens` store only SHA-256 of the secrets.

The repo is on GitHub: `vaymn/pantrium`, private.

## Goal

A calorie tracking app (intake + expenditure) with recipe and meal-prep management, replacing the single-page claude.ai artifact "Carnet de macros" (https://claude.ai/artifact/YN8xB7pfFDfMuSre3ZzrXM). The UI language is French; the user communicates in French.

Stack:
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

- **Meal** (`meals`): `day`, `slot` (`breakfast` | `lunch` | `snack` | `dinner`), `name`, `description`, `kcal`, `protein`/`carbs`/`fat` (g), `note`, optional `dish_id` + `portions` when logged from a dish (M2).
- **Dish** (`dishes`) — two kinds:
  - *batch* (meal prep, e.g. a big pot of soup): `portions` total and `portionsLeft` counter; macros stored **per portion** (user may enter totals for the whole dish, divided by portion count). Logging a meal from it decrements `portionsLeft` by the quantity (half-portion steps); deleting that meal restores portions (capped at `portions`).
  - *recurring*: no counter, always available, optional default `slot`.
  - Tracks `lastUsedAt`; dish suggestions sort by matching current slot, then recency.
- **Activity** (`activities`): `day`, `name`, `minutes`, `kcal` burned, `note`.
- **Goals**: daily `kcal`, `protein`, `carbs`, `fat` (defaults 2200 / 140 / 240 / 75) and body `weightKg` (used for activity estimates).

Business rules:
- **Activity bonus**: 50 % of the day's burned kcal, capped at 400 kcal, added to the daily goal; split 80 % carbs (÷4) / 20 % fat (÷9). Protein goal unchanged.
- Default slot by time of day: <10:30 breakfast, <15:00 lunch, <18:30 snack, else dinner.
- Macro split display uses 4/4/9 kcal per gram.
- Day view: kcal remaining/over, per-macro progress (over when >105 %), meals grouped by slot, 7-day bar chart with goal line and average of logged days.

Beyond the artifact: **ingredients** (macros per 100 g, optional piece weight, unique names per user) and **recipes** (ingredients in grams; totals computed on read, never stored). `recipes::cook` turns a recipe (× scale) into a batch dish linked by `dishes.recipe_id`.
