FROM rust:1.100.1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY apps/api/Cargo.toml apps/api/
COPY apps/mcp/Cargo.toml apps/mcp/
COPY crates/nasne-proto/Cargo.toml crates/nasne-proto/
COPY crates/nasne-sdk/Cargo.toml crates/nasne-sdk/
# Compile dependencies against empty sources, so source changes reuse this layer.
# Cleaning the workspace crates keeps the placeholders out of the final binary.
RUN mkdir apps/api/src apps/mcp/src crates/nasne-proto/src crates/nasne-sdk/src \
    && touch apps/api/src/lib.rs apps/mcp/src/lib.rs crates/nasne-proto/src/lib.rs crates/nasne-sdk/src/lib.rs \
    && echo 'fn main() {}' | tee apps/api/src/main.rs > apps/mcp/src/main.rs \
    && cargo build --locked --release -p nasne-api --bin nasne-api \
    && cargo clean --locked --release -p nasne-api -p nasne-proto -p nasne-sdk \
    && rm -r apps crates
COPY apps/api/ apps/api/
COPY apps/mcp/ apps/mcp/
COPY crates/ crates/
RUN cargo build --locked --release -p nasne-api --bin nasne-api

FROM debian:bookworm-slim
COPY --from=build /app/target/release/nasne-api /usr/local/bin/nasne-api
USER 65532:65532
ENV NASNE_API_BIND=0.0.0.0:8080
EXPOSE 8080
STOPSIGNAL SIGINT
ENTRYPOINT ["nasne-api"]
