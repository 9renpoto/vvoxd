# syntax=docker/dockerfile:1

FROM rust:1-alpine AS builder
RUN apk add --no-cache musl-dev file
WORKDIR /src
ENV RUSTFLAGS="-C target-feature=+crt-static"

# Pre-build dependencies in a cached layer before copying real sources.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && \
    printf 'pub fn _placeholder() {}\n' > src/lib.rs && \
    printf 'fn main() {}\n' > src/main.rs && \
    cargo build --release --locked --bin vvoxd && \
    rm -rf src

COPY src ./src
RUN touch src/lib.rs src/main.rs && \
    cargo build --release --locked --bin vvoxd && \
    file target/release/vvoxd | grep -q "statically linked" && \
    mkdir -p /out && \
    cp target/release/vvoxd /out/vvoxd

FROM scratch
COPY --from=builder /out/vvoxd /vvoxd
USER 65532:65532
EXPOSE 8000
ENTRYPOINT ["/vvoxd"]
