#!/usr/bin/env bash
set -euo pipefail

PORT=8787
REBUILD=0
RESTART=0
NO_BROWSER=0

usage() {
  cat <<'EOF'
Usage: ./start_sociosim.sh [options]

Options:
  --port <PORT>   HTTP port for sim-web (default: 8787)
  --rebuild       Force rebuilding frontend/dist and sim-web
  --restart       Stop an existing workspace sim-web on the same port and restart
  --no-browser    Do not open the browser automatically
  -h, --help      Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --port)
      PORT="${2:?missing value for --port}"
      shift 2
      ;;
    --rebuild)
      REBUILD=1
      shift
      ;;
    --restart)
      RESTART=1
      shift
      ;;
    --no-browser)
      NO_BROWSER=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

export SOCIO_SIM_WEB_PORT="$PORT"
URL="http://127.0.0.1:${PORT}/"
PID_FILE="${SCRIPT_DIR}/target/sociosim-launch/${PORT}/sim-web.pid"
LOG_FILE="${SCRIPT_DIR}/target/sociosim-launch/${PORT}/sim-web.log"

open_browser() {
  if [[ "$NO_BROWSER" -eq 1 ]]; then
    return
  fi
  if command -v xdg-open >/dev/null 2>&1; then
    xdg-open "$URL" >/dev/null 2>&1 &
  elif command -v open >/dev/null 2>&1; then
    open "$URL" >/dev/null 2>&1 &
  fi
}

is_alive() {
  curl -fsS --max-time 2 "${URL}api/state" >/dev/null 2>&1
}

stop_existing() {
  if [[ -f "$PID_FILE" ]]; then
    local old_pid
    old_pid="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -n "$old_pid" ]] && kill -0 "$old_pid" 2>/dev/null; then
      echo "[SocioSim] 停止旧实例 (PID $old_pid)..."
      kill "$old_pid" 2>/dev/null || true
      for _ in $(seq 1 20); do
        if ! kill -0 "$old_pid" 2>/dev/null; then
          break
        fi
        sleep 0.2
      done
    fi
    rm -f "$PID_FILE"
  fi
}

if [[ "$RESTART" -eq 1 || "$REBUILD" -eq 1 ]]; then
  stop_existing
elif is_alive; then
  echo "[SocioSim] 检测到服务已在 ${URL} 运行，直接打开界面..."
  open_browser
  exit 0
fi

# 1) Build frontend if needed
DIST_INDEX="${SCRIPT_DIR}/frontend/dist/index.html"
NEED_FRONTEND=0
if [[ "$REBUILD" -eq 1 || ! -f "$DIST_INDEX" ]]; then
  NEED_FRONTEND=1
elif [[ -n "$(find "${SCRIPT_DIR}/frontend/src" -type f -newer "$DIST_INDEX" 2>/dev/null | head -n 1)" ]]; then
  NEED_FRONTEND=1
fi

if [[ "$NEED_FRONTEND" -eq 1 ]]; then
  echo "[SocioSim] 构建前端工作台 (frontend/dist)..."
  if [[ ! -d "${SCRIPT_DIR}/frontend/node_modules" ]]; then
    npm ci --prefix "${SCRIPT_DIR}/frontend"
  fi
  npm --prefix "${SCRIPT_DIR}/frontend" run build
fi

# 2) Build sim-web if needed
BIN_PATH="${SCRIPT_DIR}/target/debug/sim-web"
if [[ -f "${SCRIPT_DIR}/target/release/sim-web" && ! -f "$BIN_PATH" ]]; then
  BIN_PATH="${SCRIPT_DIR}/target/release/sim-web"
fi

NEED_RUST=0
if [[ "$REBUILD" -eq 1 || ! -x "$BIN_PATH" ]]; then
  NEED_RUST=1
elif [[ "${SCRIPT_DIR}/Cargo.toml" -nt "$BIN_PATH" || "${SCRIPT_DIR}/Cargo.lock" -nt "$BIN_PATH" ]]; then
  NEED_RUST=1
elif [[ -n "$(find "${SCRIPT_DIR}/crates" -path '*/src/*' -type f -newer "$BIN_PATH" 2>/dev/null | head -n 1)" ]]; then
  NEED_RUST=1
fi

if [[ "$NEED_RUST" -eq 1 ]]; then
  echo "[SocioSim] 编译 Rust 仿真与 Web 服务 (sim-web)..."
  cargo build --locked -p sim-web
  BIN_PATH="${SCRIPT_DIR}/target/debug/sim-web"
fi

# 3) Launch sim-web
mkdir -p "$(dirname "$PID_FILE")"
echo "[SocioSim] 启动引擎服务: ${BIN_PATH} -> ${URL}"
nohup "$BIN_PATH" >"$LOG_FILE" 2>&1 &
NEW_PID=$!
echo "$NEW_PID" >"$PID_FILE"

for _ in $(seq 1 30); do
  if ! kill -0 "$NEW_PID" 2>/dev/null; then
    echo "[SocioSim] sim-web 提前退出，日志如下：" >&2
    cat "$LOG_FILE" >&2 || true
    rm -f "$PID_FILE"
    exit 1
  fi
  if is_alive; then
    echo "[SocioSim] 服务已就绪: ${URL} (PID ${NEW_PID}, 日志: ${LOG_FILE})"
    open_browser
    exit 0
  fi
  sleep 0.5
done

echo "[SocioSim] 等待服务就绪超时，请检查日志: ${LOG_FILE}" >&2
exit 1
