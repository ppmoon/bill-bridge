# syntax=docker/dockerfile:1

FROM node:22-bookworm-slim AS frontend
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1-bookworm AS backend
WORKDIR /src
COPY backend/ ./backend/
COPY --from=frontend /src/frontend/dist ./frontend/dist
WORKDIR /src/backend
RUN cargo build --release -p bill-cli --locked

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --user-group --no-create-home --shell /usr/sbin/nologin billbridge
COPY --from=backend /src/backend/target/release/bill-cli /usr/local/bin/bill-cli
USER billbridge
EXPOSE 8765
ENTRYPOINT ["/usr/local/bin/bill-cli"]
CMD ["--bind", "0.0.0.0", "--port", "8765", "--no-open", "--allow-any-loopback-port"]
