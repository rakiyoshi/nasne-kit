FROM oven/bun:1.5.0 AS build
WORKDIR /app
COPY package.json bun.lock ./
COPY apps/web/package.json apps/web/package.json
COPY packages/api-client/package.json packages/api-client/package.json
RUN bun install --frozen-lockfile
COPY tsconfig.json ./
COPY apps/web/ apps/web/
COPY packages/api-client/ packages/api-client/
RUN bun run --no-env-file build

FROM oven/bun:1.5.0-slim
WORKDIR /app
COPY --from=build /app/apps/web/dist/ ./dist/
COPY apps/web/server.mjs apps/web/web-config.ts ./
USER bun
ENV NASNE_WEB_HOST=0.0.0.0
EXPOSE 5173
ENTRYPOINT ["bun", "run", "--no-env-file", "server.mjs"]
