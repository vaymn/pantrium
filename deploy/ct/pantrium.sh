#!/usr/bin/env bash
# Creates a Pantrium LXC on a Proxmox VE host with the community-scripts wizard
# (https://github.com/community-scripts/ProxmoxVE), using this repository's scripts:
# the engine fetches install/pantrium-install.sh from COMMUNITY_SCRIPTS_URL (deploy/ here).
# Run as root on the Proxmox host:
#   bash -c "$(curl -fsSL https://raw.githubusercontent.com/vaymn/pantrium/main/deploy/ct/pantrium.sh)"
# Inside the container, `update` runs pantrium-update (written by the install script);
# update_script below covers running this script from inside the container.

export COMMUNITY_SCRIPTS_URL="${COMMUNITY_SCRIPTS_URL:-https://raw.githubusercontent.com/vaymn/pantrium/main/deploy}"
# shellcheck disable=SC1090
source <(curl -fsSL "${COMMUNITY_SCRIPTS_CORE_URL:-https://raw.githubusercontent.com/community-scripts/core/main}/core/build.func")
# Source: https://github.com/vaymn/pantrium

APP="Pantrium"
var_tags="${var_tags:-nutrition}"
var_cpu="${var_cpu:-1}"
var_ram="${var_ram:-512}"
var_disk="${var_disk:-4}"
var_os="${var_os:-debian}"
var_version="${var_version:-13}"
# Releases are built for amd64 only.
var_arm64="${var_arm64:-no}"
var_unprivileged="${var_unprivileged:-1}"

header_info "$APP"
variables
color
catch_errors

# Not a listed community script: no telemetry to their API. variables() sets DIAGNOSTICS=yes and
# start() asks (or reads the host's saved choice) through diagnostics_check: force "no" instead.
diagnostics_check() { DIAGNOSTICS="no"; export DIAGNOSTICS; }
DIAGNOSTICS="no"
export DIAGNOSTICS

function update_script() {
  header_info
  check_container_storage
  check_container_resources
  if ! command -v pantrium-update >/dev/null; then
    msg_error "No ${APP} Installation Found!"
    exit
  fi
  # pantrium-update dumps the database, installs the latest release, checks health and rolls
  # back on failure.
  pantrium-update
  exit
}

start
build_container
description

msg_ok "Completed successfully!\n"
echo -e "${CREATING}${GN}${APP} setup has been successfully initialized!${CL}"
echo -e "${INFO}${YW} Access it using the following URL:${CL}"
echo -e "${TAB}${GATEWAY}${BGN}http://${IP}${CL}"
echo -e "${INFO}${YW} MCP endpoint (API token: see docs/deploy.md):${CL}"
echo -e "${TAB}${GATEWAY}${BGN}http://${IP}/mcp${CL}"
