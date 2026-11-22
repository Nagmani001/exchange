#!/usr/bin/env bash

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/../../../.." && pwd)"
COMPOSE_FILE="$PROJECT_ROOT/docker/compose-files/docker-compose-integration-test.yml"

export PORT=3001
export DATABASE_URL="postgresql://postgres:nagmani@localhost:5432/postgres"
export REDIS_URL="redis://localhost:6379"
export TIMESCALE_USER=exchange
export TIMESCALE_HOST=localhost
export TIMESCALE_DATABASE=exchange
export TIMESCALE_PASSWORD=nagmani
export TIMESCALE_PORT=5433
export BETTER_AUTH_SECRET=integration-test-secret
export BETTER_AUTH_URL="http://localhost:$PORT"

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
"$PROJECT_ROOT/target/debug/backend" &

echo '🟡 - Waiting for backend to be ready...'
"$SCRIPT_DIR/wait-for-it.sh" localhost:$PORT -t 60 -- echo "backend has started"

echo "Run integration test"
cd "$PROJECT_ROOT" && BACKEND_URL="http://localhost:$PORT" cargo test -p integration-test
