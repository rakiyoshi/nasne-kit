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
    && cargo build --locked --release -p nasne-mcp --bin nasne-mcp \
    && cargo clean --locked --release -p nasne-mcp -p nasne-proto \
    && rm -r apps crates
# The API is a workspace member and a test-only dependency; it is not in the image.
COPY apps/api/ apps/api/
COPY apps/mcp/ apps/mcp/
COPY crates/ crates/
RUN cargo build --locked --release -p nasne-mcp --bin nasne-mcp

FROM debian:bookworm-slim
COPY --from=build /app/target/release/nasne-mcp /usr/local/bin/nasne-mcp
USER 65532:65532
# MCP clients start this image with stdin attached (docker run -i); it opens no ports.
STOPSIGNAL SIGINT
ENTRYPOINT ["nasne-mcp"]
