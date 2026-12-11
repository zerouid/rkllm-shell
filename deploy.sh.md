# deploy.sh - Systemd Service Deployment Guide

## Overview

`deploy.sh` builds `rkllm-shell` as a release binary and installs it as a
systemd service on Linux systems.

## Prerequisites

- Root (sudo) access
- Rust toolchain (`cargo`)
- Node.js and npm (for building the lab-bench-ui static SPA)
- systemd
- RK3588 NPU hardware with RKLLM runtime libraries

## Usage

```bash
# Basic deployment with defaults
sudo ./deploy.sh

# Custom model directory and port
sudo ./deploy.sh \
    --model-dir /mnt/data/rkllm-models \
    --port 8080 \
    --base-url http://0.0.0.0:8080

# Debug build (not recommended for production)
sudo ./deploy.sh --build-mode debug
```

## Options

| Option | Default | Description |
|--------|---------|-------------|
| `--model-dir` | `/var/lib/rkllm-shell/models` | Directory containing `.rkllm` model files |
| `--user` | `rkllm-shell` | System user to run the service |
| `--group` | `rkllm-shell` | System group for the service |
| `--port` | `3000` | HTTP port for the server |
| `--base-url` | `http://0.0.0.0:3000` | Base URL for the server |
| `--build-mode` | `release` | Cargo build profile (`release` or `debug`) |
| `--help` | - | Show usage |

## What Gets Installed

| Path | Description |
|------|-------------|
| `/usr/local/bin/rkllm-shell` | Compiled binary |
| `/etc/systemd/system/rkllm-shell.service` | systemd unit file |
| `/etc/rkllm-shell/config.toml` | Service configuration |
| `/var/lib/rkllm-shell/models/` | Model files directory |
| `/var/log/rkllm-shell/` | Log directory |

## Static Web UI

The static web UI is a Vite + React + TypeScript SPA located in
`lab-bench-ui/`. `deploy.sh` builds it automatically with `npm ci` and
`npm run build`, then installs the output from `lab-bench-ui/dist/` to
`STATIC_DIR` (default `/usr/share/rkllm-shell/hollama`).

To build it manually:

```bash
cd lab-bench-ui
npm ci
npm run build
```

The built SPA is served by the rkllm-shell HTTP server at the configured
port (default `3000`).

## Service Management

```bash
# Check status
systemctl status rkllm-shell

# View logs (follow)
journalctl -u rkllm-shell -f

# Stop/Start/Restart
systemctl stop rkllm-shell
systemctl start rkllm-shell
systemctl restart rkllm-shell

# Enable/disable auto-start on boot
systemctl disable rkllm-shell
systemctl enable rkllm-shell
```

## API Endpoints

After starting, test with:

```bash
# Health check
curl http://127.0.0.1:3000/healthz

# List models
curl http://127.0.0.1:3000/v1/models

# Chat completion (Ollama-compatible)
curl -X POST http://127.0.0.1:3000/api/chat \
  -H "Content-Type: application/json" \
  -d '{"model":"qwen3.5-9b.rkllm","messages":[{"role":"user","content":"Hello"}]}'

# Chat completion (OpenAI-compatible)
curl -X POST http://127.0.0.1:3000/v1/chat/completions \
  -H "Content-Type: application/json" \
  -d '{"model":"qwen3.5-9b.rkllm","messages":[{"role":"user","content":"Hello"}]}'
```

## Model Files

Copy `.rkllm` model files to the models directory:

```bash
sudo cp /path/to/model.rkllm /var/lib/rkllm-shell/models/
sudo chown rkllm-shell:rkllm-shell /var/lib/rkllm-shell/models/model.rkllm
```

Optional: Create a sidecar config file for tool calling support:

```json
// /var/lib/rkllm-shell/models/qwen3.5-9b.rkllm.json
{
  "model_family": "qwen3",
  "tool_calling_format": "qwen3_xml",
  "stop_sequences": ["lang", "User:", "assistant:"]
}
```

## Troubleshooting

**Service fails to start:**

```bash
journalctl -u rkllm-shell -n 50 --no-pager
```

**Permission denied on model files:**

```bash
sudo chown -R rkllm-shell:rkllm-shell /var/lib/rkllm-shell/models/
```

**Port already in use:**

```bash
sudo ss -tlnp | grep :3000
# Stop the conflicting service or change --port
```

## Uninstall

```bash
sudo systemctl stop rkllm-shell
sudo systemctl disable rkllm-shell
sudo rm /etc/systemd/system/rkllm-shell.service
sudo rm /usr/local/bin/rkllm-shell
sudo rm -rf /etc/rkllm-shell /var/lib/rkllm-shell /var/log/rkllm-shell
sudo systemctl daemon-reload
```
