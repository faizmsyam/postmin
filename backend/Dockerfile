# API-only image (no UI). Same runtime reasoning as ../Dockerfile: QuickJS is C code, so
# link against musl's dynamic loader instead of crt-static, and run on alpine.
FROM rust:1-alpine AS build
RUN apk add --no-cache ca-certificates musl-dev g++ make
ENV RUSTFLAGS="-C target-feature=-crt-static"
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY cli ./cli
RUN cargo build --release -p postmin-api -p postmin-cli && \
    cp target/release/postmin-api /src/postmin-api && \
    cp target/release/postmin /src/postmin

FROM alpine:3
# libgcc: dynamically linked Rust needs the unwinder; alpine's base image does not ship it.
RUN apk add --no-cache ca-certificates libgcc && \
    adduser -D -u 10001 -H app && \
    mkdir -p /data && chown 10001:10001 /data
COPY --from=build /src/postmin-api /postmin-api
COPY --from=build /src/postmin /postmin
ENV POSTMIN_ADDR=0.0.0.0:8080 RUST_LOG=info POSTMIN_DB=sqlite:///data/postmin.db
USER 10001:10001
EXPOSE 8080
ENTRYPOINT ["/postmin-api"]
