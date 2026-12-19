FROM rust:1.100.1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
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
