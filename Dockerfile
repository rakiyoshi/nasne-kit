FROM rust:1.100.1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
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
