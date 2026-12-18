# TableMan in one container: the web app is built first and embedded in the Rust program.
# Every step is marked with /tableman paths or TABLEMAN_BUILD so docs/scripts/docker-clean.sh
# can remove TableMan's build cache without touching other projects.

FROM node:22-alpine AS web
WORKDIR /tableman/web
COPY web/package.json web/package-lock.json /tableman/web/
RUN TABLEMAN_BUILD=web npm ci --no-audit --no-fund --fetch-retries=5 --fetch-retry-mintimeout=20000
COPY web/index.html web/vite.config.js /tableman/web/
COPY web/public /tableman/web/public
COPY web/src /tableman/web/src
RUN TABLEMAN_BUILD=web npm run build

FROM rust:1-slim AS server
WORKDIR /tableman/server
COPY server /tableman/server
COPY --from=web /tableman/web/dist /tableman/web/dist
RUN TABLEMAN_BUILD=server cargo build --release

FROM debian:bookworm-slim
RUN TABLEMAN_BUILD=runtime apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=server /tableman/server/target/release/tableman /usr/local/bin/tableman
ENV DATA_DIR=/data HOST=0.0.0.0 PORT=8080
EXPOSE 8080
USER 1000:1000
CMD ["tableman"]
