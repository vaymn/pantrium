# Pantrium

Self-hosted calorie tracking (intake **and** expenditure) with recipes and meal prep, built to be
driven by an AI agent over [MCP](https://modelcontextprotocol.io).

You tell your agent what you ate or did ("a bowl of the lentil soup", "45 min of cycling"); it
estimates the numbers, notes its assumption, and logs them through Pantrium's MCP server. The web
app is there to look at your days, history and recipes, and to correct anything. Pantrium itself
never calls an LLM.

> The interface is in French. Pantrium is a personal project, meant for a home network (plain
> HTTP, no OAuth).

## Features

- **Daily log**: meals by slot (breakfast, lunch, snack, dinner) and activities, with kcal and
  protein / carbs / fat, each carrying the agent's estimation note.
- **Goals**: daily kcal and macros, plus an activity bonus (half of the kcal burned, capped at
  400). An onboarding questionnaire proposes goals (Mifflin-St Jeor / Cunningham, activity level,
  aim).
- **Weigh-ins**: 7-day trend, and an observed expenditure estimate from intake and weight change
  that proposes adjusting the goals.
- **Body measurements**: waist, hips, arms… in cm, one entry per day, and how each one changed.
- **Recipes**: lines copied from reference foods (Ciqual) or the user's own foods, per 100 g or per piece, ordered steps, totals computed
  on the fly, adjustable portions, a full-screen cooking mode.
- **Dishes**: cook a recipe into a batch with a portion counter (eating from it decrements the
  stock, deleting the meal gives it back), or keep recurring dishes always at hand.
- **Views**: day, calendar, history with charts, light and dark themes, mobile first.
- **MCP tools** for everything above: logging meals, activities and weigh-ins, dishes and stock,
  recipes (including importing one from text), goals and estimates.
- **Multi-user ready**: password login for the web app, API tokens for agents.

## Stack

| Part | Tech |
| --- | --- |
| Domain logic and database access | Rust, `crates/core` (sqlx, PostgreSQL 17, migrations in `migrations/`) |
| HTTP API, remote MCP, static files | Rust, `crates/server` (axum) |
| MCP tools (stdio and Streamable HTTP) | Rust, `crates/mcp` (rmcp) |
| Web app | Vue 3, Vite, TypeScript, Nuxt UI, `frontend/` |
| Tests | Rust unit and DB tests, Playwright end-to-end (`e2e/`), install tests in CI |

The API and the MCP server share the same domain layer: no business rule is written twice.

## Install

Three ways, all serving the app and the MCP endpoint in plain HTTP on your LAN:

- **Proxmox LXC** (recommended): one command on the Proxmox host, using the
  [community-scripts](https://community-scripts.org) wizard. It creates a Debian 13 container with
  PostgreSQL, a systemd service, nightly backups and `update` (backup, upgrade, health check,
  automatic rollback).
  ```sh
  bash -c "$(curl -fsSL https://raw.githubusercontent.com/vaymn/pantrium/main/deploy/ct/pantrium.sh)"
  ```
  See [docs/deploy.md](docs/deploy.md) (also covers a manual install in any Debian 13 machine).
- **Docker Compose**: the published image `ghcr.io/vaymn/pantrium` plus PostgreSQL, or an image
  built on the machine. See [docs/docker.md](docs/docker.md).

Then connect your agent: [docs/mcp.md](docs/mcp.md). For Claude Code:

```sh
claude mcp add --transport http pantrium http://<host>/mcp --header "Authorization: Bearer pnt_…"
```

The docs are in French.

## Development

Requirements: Rust (stable), Node ≥ 22.12, Docker (for PostgreSQL and the e2e tests).

```sh
docker compose up -d                      # PostgreSQL 17 on :5432
cp .env.example .env && set -a && . ./.env && set +a
cargo run -p pantrium-server              # API on :8080, runs the migrations
cargo run -p pantrium-server -- set-password <user>
cd frontend && npm install && npm run dev # Vite dev server, proxies /api to :8080
```

Checks (all run in CI):

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test                                # DB tests need DATABASE_URL
cd frontend && npm run build              # type-check and build
./e2e/run.sh                              # Playwright in Docker against a throwaway database
```

Releases: bump the version in `Cargo.toml`, merge, then push a `vX.Y.Z` tag. The `Release`
workflow builds the archive on Debian 13, runs the install test, publishes the GitHub Release and
pushes the Docker image.

## License

[MIT](LICENSE)
