# syntax=docker/dockerfile:1

FROM rust:1-alpine AS builder
ARG TARGETARCH
RUN apk add --no-cache musl-dev file
WORKDIR /src
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-C target-feature=+crt-static" \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-C target-feature=+crt-static"

# Derive the explicit musl target once so Cargo keeps host proc-macros dynamic.
RUN case "${TARGETARCH:-$(uname -m)}" in \
      amd64|x86_64) echo "x86_64-unknown-linux-musl" ;; \
      arm64|aarch64) echo "aarch64-unknown-linux-musl" ;; \
      *) echo "Unsupported architecture: ${TARGETARCH:-$(uname -m)}" >&2; exit 1 ;; \
    esac > /tmp/rust-target

# Pre-build dependencies in a cached layer before copying real sources.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && \
    printf 'pub fn _placeholder() {}\n' > src/lib.rs && \
    printf 'fn main() {}\n' > src/main.rs && \
    cargo build --release --locked --target "$(cat /tmp/rust-target)" --bin vvoxd && \
    rm -rf src

COPY src ./src
RUN RUST_TARGET="$(cat /tmp/rust-target)" && \
    touch src/lib.rs src/main.rs && \
    cargo build --release --locked --target "$RUST_TARGET" --bin vvoxd && \
    FILE_OUT="$(file "target/${RUST_TARGET}/release/vvoxd")" && \
    echo "$FILE_OUT" && \
    echo "$FILE_OUT" | grep -Eq "statically linked|static-pie linked" && \
    mkdir -p /out && \
    cp "target/${RUST_TARGET}/release/vvoxd" /out/vvoxd

FROM scratch
COPY --from=builder /out/vvoxd /vvoxd
USER 65532:65532
EXPOSE 8000
ENTRYPOINT ["/vvoxd"]
