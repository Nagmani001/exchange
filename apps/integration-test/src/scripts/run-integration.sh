#!/usr/bin/env bash

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/../../../.." && pwd)"
COMPOSE_FILE="$PROJECT_ROOT/docker/compose-files/docker-compose-integration-test.yml"

set -a
source "$PROJECT_ROOT/apps/backend/.env"
set +a
PORT="${PORT:-3001}"

function stop_services() {
  echo "🔴 - Stopping backend..."
  kill $(lsof -t -i:$PORT) 2>/dev/null

  echo "🔴 - Taking down auxiliary services..."
  docker compose -f "$COMPOSE_FILE" down
}

trap stop_services EXIT INT TERM

echo "Starting auxilary services"
docker compose -f "$COMPOSE_FILE" up -d --wait

echo '🟡 - Waiting for database to be ready...'
"$SCRIPT_DIR/wait-for-it.sh" localhost:5432 -- echo "database has started"

echo "Applying migrations"
cd "$PROJECT_ROOT" && cargo run -q -p database --bin migrate || exit 1

echo '🟡 - Building and starting backend server...'
cd "$PROJECT_ROOT" && cargo build -q -p backend || exit 1
cd "$PROJECT_ROOT/apps/backend" && "$PROJECT_ROOT/target/debug/backend" &

echo '🟡 - Waiting for backend to be ready...'
"$SCRIPT_DIR/wait-for-it.sh" localhost:$PORT -t 60 -- echo "backend has started"

echo "Run integration test"
cd "$PROJECT_ROOT" && BACKEND_URL="http://localhost:$PORT" cargo test -p integration-test
