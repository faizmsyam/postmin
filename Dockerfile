# Satu image: build UI (node) -> build API+CLI (rust musl) -> runtime alpine.
#
# Runtime is alpine, not scratch: QuickJS is C code, and a static musl link fights the C
# runtime. Alpine brings the correct dynamic loader and ca-certificates for whatever
# architecture the build runs on (arm64 on Apple Silicon, amd64 on CI), which a hardcoded
# /lib/ld-musl-*.so.1 path cannot do. The image is ~30 MB instead of 5.8 MB.
FROM node:22-alpine AS web
WORKDIR /web
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1-alpine AS api
RUN apk add --no-cache ca-certificates musl-dev g++ make
ENV RUSTFLAGS="-C target-feature=-crt-static"
WORKDIR /src
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates ./crates
COPY backend/cli ./cli
RUN cargo build --release -p postmin-api -p postmin-cli && \
    cp target/release/postmin-api /src/postmin-api && \
    cp target/release/postmin /src/postmin

FROM alpine:3
# libgcc: dynamically linked Rust needs the unwinder; alpine's base image does not ship it.
# /data is created here because compose mounts a volume on it: a named volume inherits the
# image directory's ownership, and the container runs as uid 10001.
RUN apk add --no-cache ca-certificates libgcc && \
    adduser -D -u 10001 -H app && \
    mkdir -p /data && chown 10001:10001 /data
COPY --from=api /src/postmin-api /postmin-api
COPY --from=api /src/postmin /postmin
COPY --from=web /web/build /srv/web
ENV POSTMIN_ADDR=0.0.0.0:8080 RUST_LOG=info POSTMIN_STATIC_DIR=/srv/web \
    POSTMIN_DB=sqlite:///data/postmin.db
USER 10001:10001
EXPOSE 8080
ENTRYPOINT ["/postmin-api"]
