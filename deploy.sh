#!/usr/bin/env bash
#
# deploy.sh - Build and install rkllm-shell as a systemd service
#
# Usage:
#   sudo ./deploy.sh [--model-dir /path/to/models] [--user rkllm] [--port 3000]
#
# This script:
#   1. Builds the release binary as the non-root user (who owns cargo)
#   2. Creates a system user for running the service
#   3. Sets up model directory and config
#   4. Installs a systemd service unit
#   5. Enables and starts the service
#
set -euo pipefail

# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="${SCRIPT_DIR}"
CARGO_BUILD_MODE="${CARGO_BUILD_MODE:-release}"
SERVICE_NAME="rkllm-shell"
SERVICE_USER="rkllm-shell"
SERVICE_GROUP="rkllm-shell"
MODEL_DIR="/var/lib/rkllm-shell/models"
CONFIG_DIR="/etc/rkllm-shell"
LOG_DIR="/var/log/rkllm-shell"
STATIC_DIR="/usr/share/rkllm-shell/hollama"
SERVICE_PORT="3000"

# Parse arguments
while [[ $# -gt 0 ]]; do
    case "$1" in
        --model-dir)
            MODEL_DIR="$2"; shift 2 ;;
        --user)
            SERVICE_USER="$2"; shift 2 ;;
        --group)
            SERVICE_GROUP="$2"; shift 2 ;;
        --port)
            SERVICE_PORT="$2"; shift 2 ;;
        --build-mode)
            CARGO_BUILD_MODE="$2"; shift 2 ;;
        --static-dir)
            STATIC_DIR="$2"; shift 2 ;;
        --help)
            echo "Usage: $0 [--model-dir PATH] [--user USER] [--group GROUP] [--port PORT] [--build-mode MODE] [--help]"
            exit 0 ;;
        *)
            echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

echo "============================================================"
echo "rkllm-shell Deployment Script"
echo "============================================================"
echo "Project dir:       ${PROJECT_DIR}"
echo "Build mode:        ${CARGO_BUILD_MODE}"
echo "Service user:      ${SERVICE_USER}"
echo "Model dir:         ${MODEL_DIR}"
echo "Config dir:        ${CONFIG_DIR}"
echo "Static dir:        ${STATIC_DIR}"
echo "Log dir:           ${LOG_DIR}"
echo "Port:              ${SERVICE_PORT}"
echo "============================================================"
echo ""

# ---------------------------------------------------------------------------
# Prerequisites
# ---------------------------------------------------------------------------
echo "[1/7] Checking prerequisites..."

# Determine the build user (the user who invoked sudo, or current user)
BUILD_USER="${SUDO_USER:-${USER}}"
if [[ -z "${BUILD_USER}" ]]; then
    echo "ERROR: Could not determine build user."
    exit 1
fi

# Find cargo for the build user (not root's PATH)
CARGO_BIN="/home/${BUILD_USER}/.cargo/bin/cargo"
if [[ ! -x "${CARGO_BIN}" ]]; then
    CARGO_BIN=$(find /home -name "cargo" -type f -executable 2>/dev/null | head -1)
fi
if [[ -z "${CARGO_BIN}" || ! -x "${CARGO_BIN}" ]]; then
    echo "ERROR: cargo not found for user ${BUILD_USER}. Please install Rust first."
    exit 1
fi

if ! command -v systemctl >/dev/null 2>&1; then
    echo "ERROR: systemctl not found. This script requires systemd."
    exit 1
fi

if [[ "$EUID" -ne 0 ]]; then
    echo "ERROR: This script must be run as root (use sudo)."
    exit 1
fi

echo "Prerequisites OK (cargo: ${CARGO_BIN})."
echo ""

# ---------------------------------------------------------------------------
# Build release binary as the non-root user who owns cargo
# ---------------------------------------------------------------------------
echo "[2/7] Building rkllm-shell as user '${BUILD_USER}' (${CARGO_BUILD_MODE})..."

cd "${PROJECT_DIR}"

if [[ "${CARGO_BUILD_MODE}" == "release" ]]; then
    sudo -u "${BUILD_USER}" "${CARGO_BIN}" build --release
    BINARY_PATH="${PROJECT_DIR}/target/release/rkllm-shell"
else
    sudo -u "${BUILD_USER}" "${CARGO_BIN}" build
    BINARY_PATH="${PROJECT_DIR}/target/debug/rkllm-shell"
fi

if [[ ! -x "${BINARY_PATH}" ]]; then
    echo "ERROR: Binary not found at ${BINARY_PATH}"
    exit 1
fi

echo "Binary: ${BINARY_PATH}"
echo ""

# ---------------------------------------------------------------------------
# Create system user and groups
# ---------------------------------------------------------------------------
echo "[3/7] Creating system user and group..."

if ! getent group "${SERVICE_GROUP}" >/dev/null 2>&1; then
    groupadd --system "${SERVICE_GROUP}"
    echo "Created group: ${SERVICE_GROUP}"
else
    echo "Group already exists: ${SERVICE_GROUP}"
fi

if ! getent passwd "${SERVICE_USER}" >/dev/null 2>&1; then
    useradd --system \
        --gid "${SERVICE_GROUP}" \
        --home-dir "${MODEL_DIR}" \
        --shell /usr/sbin/nologin \
        --comment "rkllm-shell service account" \
        "${SERVICE_USER}"
    echo "Created user: ${SERVICE_USER}"
else
    echo "User already exists: ${SERVICE_USER}"
fi

echo ""

# ---------------------------------------------------------------------------
# Set up directories
# ---------------------------------------------------------------------------
echo "[4/7] Setting up directories..."

mkdir -p "${MODEL_DIR}"
mkdir -p "${CONFIG_DIR}"
mkdir -p "${LOG_DIR}"

chown -R "${SERVICE_USER}:${SERVICE_GROUP}" "${MODEL_DIR}"
chown -R "${SERVICE_USER}:${SERVICE_GROUP}" "${LOG_DIR}"
chmod 755 "${MODEL_DIR}"
chmod 755 "${CONFIG_DIR}"
chmod 755 "${LOG_DIR}"

echo "Created directories:"
echo "  ${MODEL_DIR}"
echo "  ${CONFIG_DIR}"
echo "  ${LOG_DIR}"
echo ""

# ---------------------------------------------------------------------------
# Ensure model directory is accessible by the service user
# ---------------------------------------------------------------------------
echo "[4b/7] Setting model directory permissions..."

# Make model directory traversable and readable by the service user
chmod o+rx "$(dirname "${MODEL_DIR}")" 2>/dev/null || true
chmod o+rx "${MODEL_DIR}" 2>/dev/null || true

# Make model files readable by the service user
find "${MODEL_DIR}" -name "*.rkllm" -exec chmod o+r {} \; 2>/dev/null || true

# If model directory is under a user's home, make parent dirs traversable
PARENT_DIR="$(dirname "${MODEL_DIR}")"
while [[ "${PARENT_DIR}" != "/" && "${PARENT_DIR}" != "/home" ]]; do
    chmod o+x "${PARENT_DIR}" 2>/dev/null || true
    PARENT_DIR="$(dirname "${PARENT_DIR}")"
done

echo "Model directory permissions set."
echo ""

# ---------------------------------------------------------------------------
# Stop service if running before updating the executable
# ---------------------------------------------------------------------------
echo "[4c/7] Stopping service if running..."

if systemctl is-active --quiet "${SERVICE_NAME}" 2>/dev/null; then
    systemctl stop "${SERVICE_NAME}"
    echo "Service '${SERVICE_NAME}' stopped."
else
    echo "Service '${SERVICE_NAME}' is not running."
fi
echo ""

# ---------------------------------------------------------------------------
# Install binary
# ---------------------------------------------------------------------------
echo "[5/7] Installing binary..."

INSTALL_DIR="/usr/local/bin"
BINARY_DEST="${INSTALL_DIR}/${SERVICE_NAME}"

cp "${BINARY_PATH}" "${BINARY_DEST}"
chown root:root "${BINARY_DEST}"
chmod 755 "${BINARY_DEST}"

echo "Installed binary to: ${BINARY_DEST}"
echo ""

# ---------------------------------------------------------------------------
# Build static web UI (lab-bench-ui SPA)
# ---------------------------------------------------------------------------
echo "[5b/7] Building static web UI (lab-bench-ui)..."

STATIC_UI_DIR="${PROJECT_DIR}/lab-bench-ui"
STATIC_SRC="${STATIC_UI_DIR}/dist"

if [ -d "${STATIC_UI_DIR}" ]; then
    if command -v npm >/dev/null 2>&1; then
        (cd "${STATIC_UI_DIR}" && npm ci --silent && npm run build)
        echo "Built lab-bench-ui SPA."
    else
        echo "WARNING: npm not found. Skipping SPA build; ensure ${STATIC_SRC} exists."
    fi
else
    echo "WARNING: lab-bench-ui directory not found at ${STATIC_UI_DIR}"
fi

# ---------------------------------------------------------------------------
# Install static web UI files next to the binary
# ---------------------------------------------------------------------------
echo "[6/7] Installing static web UI files..."

STATIC_DEST="${STATIC_DIR}"

if [ -d "${STATIC_SRC}" ]; then
    rm -rf "${STATIC_DEST}" 2>/dev/null || true
    mkdir -p "$(dirname "${STATIC_DEST}")"
    cp -r "${STATIC_SRC}/." "${STATIC_DEST}/"
    chown -R root:root "${STATIC_DEST}"
    chmod -R 755 "${STATIC_DEST}"
    echo "Installed static files to: ${STATIC_DEST}"
else
    echo "WARNING: Static directory not found at ${STATIC_SRC}"
fi
echo ""

# ---------------------------------------------------------------------------
# Create config file
# ---------------------------------------------------------------------------
echo "[7/7] Creating configuration file..."

CONFIG_FILE="${CONFIG_DIR}/config.yaml"

cat > "${CONFIG_FILE}" <<EOF
# rkllm-shell configuration
# Generated by deploy.sh on $(date)

models_path: "${MODEL_DIR}"
base_url: "0.0.0.0:${SERVICE_PORT}"
static_dir: "${STATIC_DIR}"
EOF

chown "${SERVICE_USER}:${SERVICE_GROUP}" "${CONFIG_FILE}"
chmod 640 "${CONFIG_FILE}"

echo "Created config: ${CONFIG_FILE}"
cat "${CONFIG_FILE}"
echo ""

# ---------------------------------------------------------------------------
# Install systemd service
# ---------------------------------------------------------------------------
echo "[7/7] Installing systemd service..."

SERVICE_FILE="/etc/systemd/system/${SERVICE_NAME}.service"

cat > "${SERVICE_FILE}" <<EOF
[Unit]
Description=rkllm-shell - RKLLM NPU inference server
Documentation=https://github.com/zerouid/rkllm-shell
After=network.target
Wants=network.target

[Service]
Type=simple
User=${SERVICE_USER}
Group=${SERVICE_GROUP}
SupplementaryGroups=render
WorkingDirectory=${CONFIG_DIR}
ExecStart=${BINARY_DEST} --config-dir ${CONFIG_DIR} serve --static-dir ${STATIC_DIR}
Restart=on-failure
RestartSec=5
StartLimitInterval=60
StartLimitBurst=3

# Resource limits
LimitNOFILE=65536
LimitNPROC=4096

# Security hardening
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=full
ReadWritePaths=${MODEL_DIR} ${LOG_DIR} ${CONFIG_DIR}
PrivateDevices=false
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictNamespaces=true
RestrictRealtime=true

# Environment
Environment="RKLLM_LOG_LEVEL=info"

[Install]
WantedBy=multi-user.target
EOF

# Reload systemd, enable and start service
systemctl daemon-reload
systemctl enable "${SERVICE_NAME}"
systemctl start "${SERVICE_NAME}"

echo ""
echo "============================================================"
echo "Deployment complete!"
echo "============================================================"
echo ""
echo "Service:   ${SERVICE_NAME}"
echo "Binary:    ${BINARY_DEST}"
echo "Config:    ${CONFIG_FILE}"
echo "Models:    ${MODEL_DIR}"
echo "Logs:      ${LOG_DIR}"
echo "STATIC_DIR:     ${STATIC_DIR}"
echo "Server:         ${SERVICE_NAME}"
echo "Binary:         ${BINARY_DEST}"
echo "Config:         ${CONFIG_FILE}"
echo "Models:         ${MODEL_DIR}"
echo "Logs:           ${LOG_DIR}"
echo "URL:            http://0.0.0.0:${SERVICE_PORT}"
echo ""
echo "Check status:   systemctl status ${SERVICE_NAME}"
echo "View logs:      journalctl -u ${SERVICE_NAME} -f"
echo "Stop service:   systemctl stop ${SERVICE_NAME}"
echo "Start service:  systemctl start ${SERVICE_NAME}"
echo "Restart service: systemctl restart ${SERVICE_NAME}"
echo ""
echo "Health check:   curl http://127.0.0.1:${SERVICE_PORT}/healthz"
echo "List models:    curl http://127.0.0.1:${SERVICE_PORT}/v1/models"
echo ""
echo "NOTE: Copy your .rkllm model files to ${MODEL_DIR} before using."
echo "============================================================"