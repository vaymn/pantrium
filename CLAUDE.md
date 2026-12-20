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
cargo run -p pantrium-server -- set-password <email>      # create a user / set its password (stdin)
cargo run -p pantrium-server -- set-email <old> <new>      # change a user's login address
cargo run -p pantrium-server -- set-admin <email>          # make an account an administrator (/admin)
cargo run -p pantrium-server -- create-token <email> <name> # API token for the remote MCP
./deploy/build-release.sh                 # release tarball (+ .sha256) for the LXC (see docs/deploy.md)
git tag vX.Y.Z && git push origin vX.Y.Z   # Release workflow: Debian 13 build, install test, GitHub Release
./e2e/run.sh                              # browser tests (Playwright in Docker) against a throwaway DB, server on :8090
./e2e/run.sh -g recipe --project desktop  # a single e2e test / project
cd frontend && npm install && npm run dev # Vite dev server, proxies /api to :8080
cd frontend && npm run build              # type-check + build to frontend/dist
cd frontend && npm test                   # unit tests (vitest, `*.test.ts` next to the code)
```

## Layout

- `crates/core`: domain types, business rules, and DB access. All logic lives here. One module per entity (`meals`, `activities`, `goals`, `dishes`, `own_foods`, `recipes`, `weights`, `measurements`, `auth`) plus `summary` (day view, ranges) and `profile` (onboarding questionnaire → proposed goals). Big ones are folders: `recipes/` (`model`, `lines`, `steps`, `copy`, `cook`), `profile/` (`estimate.rs`: the pure computation in named steps, tested on reference profiles; `mod.rs`: storage), `weights/` (`analysis.rs`: trend, slope and `observe`, the pure observed-expenditure rules with unit tests; `mod.rs`: storage and `expenditure()`, which loads the data then calls `observe`). Every function takes the acting `user_id`. Errors are `Error::{NotFound, Validation, Db}`. Updates are partial patches (`*Patch`, `deny_unknown_fields`): absent = unchanged; `null` is rejected (`model::present`) except on clearable fields where it clears (`model::nullable` + `Option<Option<T>>`). Doc comments on input fields become the MCP schema descriptions: always state the unit, an empty `note` clears it. "Today" comes from `clock::today(PANTRIUM_TZ)`, never the host zone. Input structs derive `JsonSchema` because the MCP tools reuse them as tool parameters. Multi-step writes run in one transaction: write helpers that must compose take `impl PgExecutor` (e.g. `meals::insert`), and every write touching `portions_left` (`dishes::eat`, `update`, `adjust_stock`) locks the dish row (`FOR UPDATE`) first; clients change the stock relatively (`adjust_stock`), never by sending back a value they read. Dish macros are stored per portion unrounded (rounding happens on display and in the logged meal); `meals::delete` gives a dish meal's portions back. Queries use runtime `sqlx::query_as` (no compile-time macros, so no DB is needed to build).
- `crates/server`: `lib.rs` holds the state, `ApiError` and `router()`, which merges one `routes/<entity>.rs` module per entity (`routes()` + its handlers); `app` = axum API under `/api`, remote MCP under `/mcp`, and the built SPA (`PANTRIUM_STATIC_DIR`) with an `index.html` fallback; testable without a socket (`tower::oneshot`). Every data handler takes an `AuthUser` extractor (`auth.rs`): session cookie (browser) or `Authorization: Bearer pnt_…` API token; `/mcp` accepts tokens only and passes `McpUser` to the tools through request extensions. Errors map to 401/404/422/500 with `{"error": ...}`.
- `crates/mcp`: MCP tools built on `rmcp` (official SDK): one `#[tool_router(router = …)]` block per domain in `tools/{journal,dishes,recipes,goals}.rs`, added up in `Pantrium::tool_router()` (the tool test checks the count); the agent instructions are `src/instructions.md`. Two transports: stdio binary (fixed `PANTRIUM_DEFAULT_USER`) and `http_service()` (stateless Streamable HTTP, mounted by the server). Each tool takes `ctx: RequestContext<RoleServer>` and resolves its user with `self.uid(&ctx)`, never a global. Domain errors become tool errors (`is_error`) so the agent can fix its call. Server `instructions` explain the estimation conventions to the agent. Must call into `pantrium-core`, never duplicate logic.
- `migrations/`: sqlx SQL migrations (`pantrium_core::MIGRATOR`). Macros are `DOUBLE PRECISION`; kcal rounded to the unit and grams to 0.1 on write. Add a new numbered migration for every schema change (`0002_auth.sql` onwards); never edit an applied one.
- `frontend/`: Vue 3 + Vite + TypeScript with **Nuxt UI v4** (Vue/Vite mode, no Nuxt, `router: true`) on Tailwind v4, theme = Nuxt UI's "Mint" preset (teal/olive, pill buttons and fields, Nunito, Iconoir icons; JS half in `vite.config.ts`, CSS half in `src/main.css`). Use Nuxt UI components (UButton, UCard, UFormField + UInput/USelect, UTabs, UTable…) rather than hand-made ones; forms open in `sheets/Sheet.vue` (a UModal; its `actions` slot passes `form`, a per-sheet id from `useId()`, for footer submit buttons: two sheets can be open at once). URLs (`src/router.ts`, vue-router history mode): `/jour[/date]`, `/calendrier[/YYYY-MM]`, `/historique?periode=30`, `/recettes`, `/recettes/<id>`, `/plats`, `/aliments` (my foods, from the ☰ menu), `/objectifs/questionnaire`, `/compte/profil`, `/compte/parametres`, `/admin` (admins only; opened from the ☰ menu, which keeps only these links, the theme, the version and logout), `/inscription` (logged out only); the URL is the state (views read `useRoute()`, no `<RouterView>`), invalid ones redirect to the parent view, editing sheets have no URL; the server serves `index.html` for any non-API path and a JSON 404 for unknown `/api` paths. Files: `views/` (one per tab + login + questionnaire), `sheets/`, `charts/`, `components/` (shared pieces), `composables/` (`load` (`useLatestLoad`: every view loads through it, latest response only, reloads on its sources and `revision`), shared state: `session`, `tabs` (view from the URL, each tab reopens where it was left), `today` (follows midnight), `revision` (bumped by `changed()` after any save or when the tab comes back; every view reloads on it), `sheets` (`useSheet`: back/forward closes open sheets)). `App.vue` is only the shell: tabs Jour / Calendrier / Historique / Recettes / Plats, account and goals sheets (History, Recipes, Calendar and the questionnaire are lazy-loaded; on phones inactive tabs show their icon only); each view loads its own data. Day view lists three dishes to eat from (stock read-only); stock is managed in the Plats tab (`DishList` with `manage`); Recettes lists the recipes (cards open the read-only recipe, which holds every action); the day view reloads on `watch([day, revision])`. UTabs hide their measured indicator: the active trigger carries the pill itself (`data-[state=active]:bg-primary`), so nothing depends on measuring labels. Colour mode is Nuxt UI's (`useColorMode` store: auto/light/dark). Charts stay hand-written SVG (`BarChart.vue`, `WeekChart.vue`) drawn at their real pixel width, coloured through the tokens in `main.css` (`--prot`/`--carb`/`--fat` validated per theme with the dataviz palette validator; re-validate if changed). Icons must exist in `@iconify-json/iconoir` (bundled offline). Node ≥ 22.12 is required. `src/api.ts` is the typed client (mirror any API change there).
- `deploy/`: release build and `install.sh` for the Debian 13 LXC (PostgreSQL, systemd, plain HTTP on port 80, nightly `pg_dump`); `ct/pantrium.sh` + `install/pantrium-install.sh` create the LXC from the Proxmox host with the community-scripts engine (`community-scripts/core` `build.func`, `COMMUNITY_SCRIPTS_URL` pointing at `deploy/`, telemetry off; not listed on their site), tested by `deploy/test/ct-install-test.sh`; the container's `update` runs `pantrium-update`; `update.sh` is installed as `pantrium-update` in the container (downloads a GitHub Release, `pg_dump` before, health check after, automatic rollback incl. the database). The version comes from `git describe` (`PANTRIUM_VERSION` at build, `pantrium_server::version()`, `/api/health`); the tag must match `Cargo.toml`. Docs in `docs/deploy.md`. Docker alternative: root `Dockerfile` (one image: server + MCP binaries + SPA), `deploy/docker/compose.yaml` (app + PostgreSQL 17, `.env` next to it), tested by `deploy/docker/test.sh` (`Docker` workflow on PRs); the `Release` workflow also pushes `ghcr.io/vaymn/pantrium:<version>` and `latest`. Docs in `docs/docker.md`.
- Signup (`/inscription`, `POST /api/auth/signup`): open unless `PANTRIUM_SIGNUP=false`, 5 attempts per IP and hour (`limit::SignupLimiter`), logs the new account in. Password rules in `auth::check_password` (10–128 characters, zxcvbn score ≥ 3 with the address as user input, not the address); its messages are French because they are shown as is. `Error::Conflict` → 409.
- Administration (#144, `core::admin`, `routes/admin.rs`, `/admin`): `users.role` (`user`|`admin`), `disabled_at`, `anonymized_at`, `last_login_at`, `must_change_password`. `AdminUser` = browser session of an admin only (API tokens never get admin rights); admins see only `admin::Account` fields, never user data. Actions (reset password → temporary one shown once + `must_change_password`, disable/enable, anonymize, delete with the address retyped) lock the admins then the target, refuse acting on oneself and leaving no active admin; logged by the server. Disabled accounts: login refused, sessions/tokens refused but kept. `must_change_password`: `AuthUser` answers 403 `{must_change_password: true}`; only `AnyUser` routes (`/auth/me`, `/auth/password`) let through; the SPA shows only the password form.
- Auth data: the login is `users.email`, a valid address stored normalised (trimmed, lowercase; `auth::normalize_email`, checked on create/change only, older values are kept); `users.password_hash` (argon2), `sessions` and `api_tokens` store only SHA-256 of the secrets.

The repo is on GitHub: `vaymn/pantrium`, public (history rewritten with the noreply email `32934932+vaymn@users.noreply.github.com`; commit with it).

## Goal

A calorie tracking app (intake + expenditure) with recipe and meal-prep management, replacing the single-page claude.ai artifact "Carnet de macros" (https://claude.ai/artifact/YN8xB7pfFDfMuSre3ZzrXM). The UI language is French; the user communicates in French.

Stack:
- **Backend**: Rust, exposing a simple HTTP API **and** an MCP server (so Claude can log meals/activities directly). Both should share the same domain/service layer rather than duplicating logic.
- **Frontend**: Vue.js, mobile-first (the original artifact is a single phone-width column).
- **Database**: PostgreSQL (the user explicitly does not want SQLite). Use `sqlx` with versioned migrations.

## Deployment

Target is an **LXC container on Proxmox** (Debian 13, not Docker): `pantrium-server` as a systemd service on `0.0.0.0:80` (`CAP_NET_BIND_SERVICE`) serving API + MCP + SPA in **plain HTTP** (LAN only, user's choice: no Caddy, no certificate; session cookie not `Secure`; login throttling uses the TCP peer address, `X-Forwarded-For` only with `PANTRIUM_TRUST_PROXY=true`), PostgreSQL in the same container, nightly `pg_dump`. Everything is scripted (`deploy/ct/pantrium.sh` on the host, `pantrium-update` for upgrades and rollbacks, `deploy/install.sh`, tested by `deploy/test/install-test.sh` in a systemd container and in CI) and documented in `docs/deploy.md`. Releases are GitHub Releases built by the `Release` workflow on a `v*` tag. The repo is public: downloads need no token.

**Status: ready but not yet deployed.** The first install in the real Proxmox LXC has never been run (Claude has no access; the user creates the container and either runs `docs/deploy.md` or gives SSH access). The production database will start empty.

## Product decisions

- **The MCP is the primary interface**: an agent logs entries and does the nutrition/activity estimation itself. The app never calls an LLM. The Vue frontend is mainly for viewing and correcting.
- Single user today, but **multi-user ready**: every row belongs to a `user_id`; all queries must filter on it.
- Entries carry a free-text `note` (the agent's estimation assumption) instead of the artifact's `source` badge.
- No data import from the artifact.
- The MCP endpoint is for the **local network only**: no OAuth / claude.ai connector. Bearer API tokens stay (they survive password changes, revoke them if leaked).
- UI: Nuxt UI component library with the Mint preset (user's choice, replacing an earlier hand-made look). Prefer library components over custom ones.

## Domain model (inherited from the artifact)

Behaviour to preserve when porting:

- **Meal** (`meals`): `day`, `slot` (`breakfast` | `lunch` | `snack` | `dinner`), `name`, `description`, `kcal`, `protein`/`carbs`/`fat` (g), `note`, optional `dish_id` + `portions` when logged from a dish (M2).
- **Dish** (`dishes`) — two kinds:
  - *batch* (meal prep, e.g. a big pot of soup): `portions` total and `portionsLeft` counter; macros stored **per portion** (user may enter totals for the whole dish, divided by portion count). Logging a meal from it decrements `portionsLeft` by the quantity (half-portion steps); deleting that meal restores portions (capped at `portions`).
  - *recurring*: no counter, always available, optional default `slot`.
  - Tracks `lastUsedAt`; dish suggestions sort by matching current slot, then recency.
- **Activity** (`activities`): `day`, `name`, `minutes`, `kcal` burned, `note`.
- **Goals**: daily `kcal`, `protein`, `carbs`, `fat` (defaults 2200 / 140 / 240 / 75), body `weight_kg` (used for activity estimates; follows the weigh-in trend) and `sport_in_goal` (set by the questionnaire; turns the activity bonus off).

Business rules:
- **Activity bonus**: 50 % of the day's burned kcal, capped at 400 kcal, added to the daily goal; split 80 % carbs (÷4) / 20 % fat (÷9). Protein goal unchanged.
- **Onboarding** (`core::profile`, #119, method in the issue): answers in `profiles.answers` (JSONB), proposal = Mifflin-St Jeor (mean with Cunningham when a body shape / body fat is given) × activity of work and daily life **without sport** × personal adjustment (−20…+20 %), then the aim (7 700 kcal/kg, deficit ≤ 25 %, ≤ 1 %/week, floor 1200 F / 1500 M); protein per kg of a reference weight (fat-free mass at 25 % M / 32 % F body fat), fat 30 %, carbs the rest. Sport stays out of the goal and comes from the bonus, unless the user does not log sessions: then `goals.sport_in_goal` and no bonus (`Goals::bonus`). Estimates never change goals; `profile::apply` saves answers + goals in one transaction; the MCP only proposes (`estimate_goals`).
- **Body measurements** (`core::measurements`, #186): one entry per day, circumferences in cm (10–300, 0.1) and body fat in % (3–70, #192), all optional but at least one (checked after the upsert in its transaction: a CHECK would also hit the upsert's INSERT half); logging the same day again completes the entry (absent = kept, `null` = cleared). Informative only (never written into `profiles.answers`: the Morphologie card offers the latest body fat, copied into its field on click only). History card (`components/MeasurementsCard.vue`, chart `charts/TrendChart.vue` shared with the weight); the profile's questionnaire card is "Morphologie" (`account/BodyCard.vue`), not measurements. "Taille" in the UI is always "Tour de taille" (`waist`), the body height being `height`.
- **Recomputed goals** (#193, `weights::analysis::goal_update`): `Expenditure.update` = the saved answers with the weight trend and the body fat trend (`measurements::body_fat_trend`: mean of ≥ 2 readings over 28 days), proposed when the kcal goal moves by ≥ 50 (`UPDATE_MIN_KCAL`), applied only through `profile::apply`; dropped when the adjustment `proposal` exists (it carries the same trends). Replaced the old "redo the questionnaire after 2 kg" hint.
- **Automatic adjustments** (#194, `core::adjust`): opt-in `goals.auto_adjust` (Morphologie card switch, `set_goals`); `adjust::run` applies the #193 update (never the adjustment proposal) at most once every 7 days counted from the last adjustment or its undoing, under the goals row lock (rechecked there). Run by `adjust::day` (GET `/days/{day}`, MCP `day_summary`) and after `weights::log` / a body fat reading (after the commit, best-effort: `adjust::after_write` logs a failure); no background task. Logged in `goal_adjustments` (goals and answers before), told in `DaySummary.goals_adjusted` until seen (OK) or undone; undo only the latest, only while the goals are still the ones it set (keeps the trend weight).
- **Weigh-ins** (`core::weights`, #124): one per day (upsert); trend = mean of the last 7 days; `goals.weight_kg` follows the latest trend. Observed expenditure over the last 28 days once the weigh-ins span ≥ 14 days (≥ 4 of them, meals on ≥ 70 % of the days) = average intake on logged days − least-squares slope × 7 700; compared with the questionnaire's maintenance + average bonus, it proposes one ±5 % step of the personal adjustment when the gap exceeds 100 kcal/day, applied only by the user (History card) or with their agreement (MCP `apply_goals`).
- Default slot by time of day: <10:30 breakfast, <15:00 lunch, <18:30 snack, else dinner.
- Macro split display uses 4/4/9 kcal per gram.
- Day view: kcal remaining/over, per-macro progress (over when >105 %), meals grouped by slot, 7-day bar chart with goal line and average of logged days.

Beyond the artifact: **recipes** (#183): lines that each hold their own copy of a food's values (a `unit`: `g` = per 100 g, or `piece` = per piece), copied from a reference food (Ciqual, `food_id` + `piece_grams`), from one of the user's **own foods** (`own_foods`, the foods Ciqual lacks, unique names per user, `/aliments`), or typed; the origin is informative only (`SET NULL`, never blocks), `edited` marks values changed by hand, "refresh" copies the origin again; a `quantity` in the line's unit, ordered steps optionally listing the lines they use (by line id, `item` position on input); totals computed on read, never stored. Changing or deleting a food never changes a recipe. `recipes::cook` turns a recipe (× scale) into a batch dish linked by `dishes.recipe_id`.

## Workflow with the user

- The user writes in French; answer in French. Commits, code and comments in English.
- **Tickets first**: for a new batch of work, write GitHub issues (in a milestone) with behaviour, data/API changes and acceptance criteria, let the user validate, then implement.
- **Branches**: `main` = released, `develop` = the user's local test branch. Each ticket gets a branch (`feat/<name>`, plain branches in the main checkout, no worktrees) and a PR **into `main`**, merged only on the user's go-ahead (issues then close automatically). Claude also merges each feature branch into `develop` (no PR) and redeploys the dev server so the user can test locally. With stacked PRs, never delete a base branch while PRs target it: GitHub closes them instead of retargeting.
- **Every PR gets a review by a subagent** (general-purpose agent reading the diff via explicit refs), then **fix everything it finds** (tests that could pass vacuously included) before reporting. Verify suggested fixes: one review proposed a migration fix that a test proved wrong.
- Before calling UI work done: run `./e2e/run.sh` and **look at the screenshots** the tests write to `e2e/results/` (desktop, mobile dark). Several real bugs were only visible there.
- CI (GitHub Actions): `CI` (fmt, clippy -D warnings, Rust tests on PostgreSQL, frontend build), `E2E` (Playwright on every PR), `Install test` (when `deploy/` or `migrations/` change). Wait for green before merging.
- Don't merge or deploy without the user's go-ahead.

## Dev machine notes

- Toolchains are user-local: Rust via rustup (`source ~/.cargo/env`), Node in `~/.local/node` (`export PATH="$HOME/.local/node/bin:$PATH"`, must be ≥ 22.12). No sudo.
- Dev PostgreSQL runs in Docker (`docker compose up -d`, container publishing :5432). The e2e runner finds it by that port.
- The dev server for the user runs on `0.0.0.0:8080` (reachable on the LAN at http://192.168.1.15:8080), started in the background with `.env` loaded; dev user `default@pantrium.local`. Restart it after backend or frontend changes: `pkill -x pantrium-server` (never `pkill -f`, it kills your own shell), rebuild, relaunch with `nohup`.
- Disk is tight (~9 GB free): the Playwright image (`mcr.microsoft.com/playwright:v1.49.1-noble`, ~2 GB) is pulled by `e2e/run.sh`; remove it when done. `target/` stays small thanks to the slim dev profile in `Cargo.toml`.
- The dev database contains test data (30 days of generated meals, sample dishes/recipes, a `seed` token).

## Current state and next steps

Done and released on `main`: M1–M8, #109 and #124, plus the install test and e2e suite:
- M1–M7: core/API/MCP, dishes, auth + remote MCP + deploy scripts + CI, forms + history, recipes, calendar view, prefilled "Manger"; ordered recipe steps with ingredients per step, read-only recipe card with adjustable portions, duplicate, full-screen cooking mode, MCP `import_recipe`; ingredients by weight or by piece (#109).
- M8 "Confort UX": French decimals, tab pills with icons (icons only on phones), toasts, dishes on the day view + Plats tab (#113), History with 4 tiles and one chart + metric picker on phones (#114, #115), Recipes sub-tabs and simple cards (#116), one URL per view with vue-router (#118), onboarding questionnaire proposing goals (#119; method and sources in the issue).
- #124: weigh-ins, 7-day trend, observed expenditure and a proposed adjustment (History card, MCP tools).

**Next:** no open ticket; ask the user. The first install in the real LXC is still to do (see Deployment).
Rejected for now: per-step durations, cooking history, tags/search, suggestions.
