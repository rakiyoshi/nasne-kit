#!/bin/sh
set -eu

# The Windows Docker CLI needs explicit environment forwarding from WSL.
export WSLENV="${WSLENV:+$WSLENV:}NASNE_DEVICES:NASNE_DEVICE_ID:NASNE_ORIGIN:NASNE_MEDIA_ORIGIN:NASNE_SCHEDULE_ORIGIN:NASNE_API_TOKEN:NASNE_API_WRITE_TOKEN"
docker compose up --build -d nasne-api
exec bun run --no-env-file dev
