# Multi-stage headless DropDock CLI & Automation Server image
FROM rust:1.88-bookworm AS builder
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY src-tauri/Cargo.toml ./src-tauri/Cargo.toml
RUN mkdir -p src-tauri/src && echo "fn main() {}" > src-tauri/src/main.rs && echo "" > src-tauri/src/lib.rs
RUN cargo build --release -p dropdock-cli

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/dropdock-cli /usr/local/bin/dropdock-cli
ENV XDG_DATA_HOME=/data
ENV XDG_DOWNLOAD_DIR=/downloads
VOLUME ["/data", "/downloads"]
EXPOSE 6800 6801
ENTRYPOINT ["dropdock-cli"]
CMD ["serve", "--bind", "0.0.0.0", "--port", "6800", "--ws-port", "6801", "--name", "DropDock-Docker"]
