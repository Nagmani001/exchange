ARG RUST_VERSION=1

FROM rust:${RUST_VERSION}-slim-bookworm AS builder
WORKDIR /app
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked -p market-maker --bins \
 && mkdir -p /out \
 && for bin in market-maker; do cp "target/release/$bin" /out/; done

FROM gcr.io/distroless/cc-debian12:nonroot AS runner
WORKDIR /app
COPY --from=builder /out/ /app/
CMD ["/app/market-maker"]
