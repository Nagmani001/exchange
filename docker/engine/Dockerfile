ARG RUST_VERSION=1

FROM rust:${RUST_VERSION}-slim-bookworm AS builder
WORKDIR /app
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked -p engine --bins \
 && mkdir -p /out /out/data \
 && for bin in engine; do cp "target/release/$bin" /out/; done

FROM gcr.io/distroless/cc-debian12 AS runner
WORKDIR /app
COPY --from=builder /out/ /app/
ENV SNAPSHOT_DIR=/app/data
CMD ["/app/engine"]
