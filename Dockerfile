FROM rust:1.99-slim AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock ./

RUN mkdir src \
    && printf 'fn main() {}\n' > src/main.rs \
    && printf '\n' > src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

COPY src ./src
COPY assets ./assets

RUN touch src/main.rs src/lib.rs \
    && cargo build --release --locked

FROM debian:trixie-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/skinfony /usr/local/bin/skinfony

ENV SKINFONY_BIND=0.0.0.0:8080
ENV RUST_LOG=info

EXPOSE 8080

USER 65534:65534

ENTRYPOINT ["skinfony"]
