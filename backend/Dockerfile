# Multi-stage build (SETUP-PREREQUISITES §3.4): compile on rust:slim, ship a
# slim runtime with curl so the compose healthcheck works.
FROM rust:slim AS builder
WORKDIR /build
# 1) Dependencies only, against a stub main: this layer is reused as long as
#    Cargo.toml/Cargo.lock/rust-toolchain.toml don't change.
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs \
    && cargo build --release \
    && rm -rf src target/release/footballleaguessite* target/release/deps/footballleaguessite-*
# 2) The real crate. touch: make sure cargo sees main.rs as newer than the stub.
COPY src ./src
COPY migrations ./migrations
RUN touch src/main.rs && cargo build --release

# NB: plain `debian:slim` is NOT a published tag (only versioned -slim tags
# exist); `trixie-slim` = current stable slim.
FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /build/target/release/footballleaguessite /usr/local/bin/footballleaguessite
ENTRYPOINT ["footballleaguessite"]
CMD ["serve"]