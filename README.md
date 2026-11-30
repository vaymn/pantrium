# Pantrium

Suivi des calories (apports et dépenses), recettes et plats préparés en portions.

- Backend Rust (`crates/`) : API HTTP (axum) + serveur MCP, couche métier commune (`pantrium-core`)
- Frontend Vue 3 + Vite (`frontend/`)
- PostgreSQL, migrations dans `migrations/`
- Déploiement : conteneur LXC Proxmox, service systemd (`deploy/`, [docs/deploy.md](docs/deploy.md)) ou Docker Compose ([docs/docker.md](docs/docker.md))
