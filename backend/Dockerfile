# Multi-stage build (SETUP-PREREQUISITES §3.4): compile on rust:slim, ship a
# slim runtime with curl so the compose healthcheck works.
FROM rust:slim AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release

# NB: plain `debian:slim` is NOT a published tag (only versioned -slim tags
# exist); `trixie-slim` = current stable slim.
FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /build/target/release/footballleaguessite /usr/local/bin/footballleaguessite
ENTRYPOINT ["footballleaguessite"]
CMD ["serve"]