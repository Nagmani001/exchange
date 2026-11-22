# Exchange

A full-stack crypto exchange built from scratch, with a matching engine, real-time order book, and a trading interface modeled after professional exchanges.

![Trading UI](https://www.notion.so/image/https%3A%2F%2Fprod-files-secure.s3.us-west-2.amazonaws.com%2F085e8ad8-528e-47d7-8922-a23dc4016453%2Fe5525a0b-c22d-4577-9e29-e9eebb96bb6f%2FScreenshot_2024-06-22_at_9.37.01_AM.png?table=block&id=d7962dfb-d6fd-429b-ba9f-7b2f68fc6f4c&cache=v2)

The frontend supports limit and market orders, live depth view, candlestick charts via TradingView, and real-time trade feeds over WebSocket.

## Architecture

Orders flow from the browser through an API server into a Redis queue, where the matching engine picks them up, processes fills, and publishes results back over Redis pubsub. A database processor consumes trade events and writes them to a time series DB. WebSocket servers relay real-time updates back to connected clients.

![System Architecture](https://www.notion.so/image/https%3A%2F%2Fprod-files-secure.s3.us-west-2.amazonaws.com%2F085e8ad8-528e-47d7-8922-a23dc4016453%2F9b4882ed-a882-4622-af17-737844b46632%2FScreenshot_2024-06-29_at_3.52.33_PM.png?table=block&id=1e051a7a-bdf4-42ab-a75e-169498633a4a&cache=v2)

Each market runs its own orderbook in the engine. When an order is placed, it gets routed to the correct orderbook, matched if possible, and the resulting `ORDER_FILLED` and `BOOK_UPDATED` events are pushed onto a queue for downstream consumers.

![Order Flow](https://www.notion.so/image/https%3A%2F%2Fprod-files-secure.s3.us-west-2.amazonaws.com%2F085e8ad8-528e-47d7-8922-a23dc4016453%2F4ea83063-e847-4989-8a85-8d3f04658023%2FScreenshot_2024-06-22_at_9.49.01_AM.png?table=block&id=7933da7d-aebe-4e96-8fc6-6563854514e5&cache=v2)

## Tech stack

The frontend (`apps/web`) is Next.js. Every backend service is Rust, organised as a Cargo workspace inside the Turborepo; each Rust package has a thin `package.json` so `turbo` / `pnpm` drive it like any other workspace package.

| Path                    | Kind                  | What it does                                                                                                                                                            |
| ----------------------- | --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `apps/backend`          | Rust bin (Actix Web)  | Public HTTP API: orders, balances, depth, klines, Backpack proxies, and `/api/auth/*` (better-auth compatible auth: email + password, email OTP, GitHub / Google OAuth) |
| `apps/engine`           | Rust bin              | In-memory matching engine; consumes the `messages` Redis list, snapshots state to `snapshot.json`                                                                       |
| `apps/db-processor`     | Rust bins             | `db-processor` persists trades to TimescaleDB; `seed-timescale` creates the schema; `cron` refreshes kline views                                                        |
| `apps/websocket`        | Rust bin              | Relays Redis pub/sub market data (`depth@…`, `trade@…`) to websocket clients on port 3002                                                                               |
| `apps/market-maker`     | Rust bin              | Liquidity bot that follows real Backpack prices through the public API                                                                                                  |
| `apps/integration-test` | Rust tests            | End-to-end tests against a running backend                                                                                                                              |
| `packages/common-rs`    | Rust crate `common`   | Shared wire types (engine / db / ws messages), constants, JS-compatible number formatting                                                                               |
| `packages/queue`        | Rust crate `queue`    | Redis helpers: queues (LPUSH/BRPOP), pub/sub, fire-and-forget outbox, engine request/response client                                                                    |
| `packages/database`     | Rust crate `database` | sqlx access to Postgres + TimescaleDB, SQL migrations (`migrate` bin) and market seed (`seed` bin)                                                                      |
| `packages/email`        | Rust crate `email`    | SMTP (lettre) / Resend mailer and the OTP email template                                                                                                                |
| `packages/common`       | TypeScript            | Constants, asset metadata and zod schemas used by the frontend                                                                                                          |

## Running locally

Prerequisites: Node 18+, pnpm 9, a Rust toolchain (`rustup`), Docker.

```bash
pnpm install
docker compose -f docker/compose-files/docker-compose-auxilary-services.yml up -d   # postgres, redis, timescale, mailhog

# copy every .env.example to .env (apps/* and packages/database) and fill in secrets, then:
pnpm db:migrate          # apply packages/database/migrations
pnpm db:seed             # seed markets + create the TimescaleDB schema

pnpm dev                 # web + all Rust services (cargo run under turbo)
pnpm dev:backend         # only the Rust services
```

Other commands:

```bash
pnpm build               # next build + cargo build --release for every service
pnpm test                # Rust unit tests
pnpm --filter integration-test test   # spin up services and run the end-to-end tests
cargo clippy --workspace --all-targets -- -D warnings
```

Release binaries land in `target/release/`. Docker images are built from the repo root, e.g. `docker build -f docker/backend/Dockerfile .`; the backend image also contains the `migrate` and `seed` binaries, and the db-processor image contains `seed-timescale`.
