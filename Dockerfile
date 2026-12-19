FROM rust:1.85.1-slim-bookworm AS build
WORKDIR /build
RUN target="$(rustc -vV | sed -n 's/^host: \(.*\)-gnu$/\1-musl/p')" && rustup target add "$target"
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY schemas ./schemas
RUN --mount=type=cache,target=/usr/local/cargo/registry set -eu; \
    target="$(rustc -vV | sed -n 's/^host: \(.*\)-gnu$/\1-musl/p')"; \
    cargo test --locked; \
    cargo build --release --locked --target "$target"; \
    cp "target/$target/release/systemcare" /systemcare

FROM scratch AS binary
COPY --from=build /systemcare /systemcare

FROM rust:1.85.1-slim-bookworm AS wayland-build
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends libgtk-4-dev pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY schemas ./schemas
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=systemcare-wayland-target-${TARGETARCH},target=/build/target \
    cargo build --release --locked --features wayland && cp target/release/systemcare /systemcare

FROM scratch AS wayland-binary
COPY --from=wayland-build /systemcare /systemcare

FROM debian:bookworm-slim AS packages-build
RUN apt-get update && apt-get install -y --no-install-recommends desktop-file-utils libarchive-tools rpm zstd && rm -rf /var/lib/apt/lists/*
WORKDIR /packaging
COPY packaging/ ./
COPY LICENSE ./LICENSE
COPY Cargo.toml /Cargo.toml
COPY --from=wayland-binary /systemcare ./systemcare
RUN desktop-file-validate io.github.ar4y_dru.SystemCareAssistant.desktop &&     sh build-deb-rpm.sh &&     sh build-arch-package.sh

FROM scratch AS packages
COPY --from=packages-build /out/ /

FROM debian:bookworm-slim
COPY --from=binary /systemcare /usr/local/bin/systemcare
USER 65534:65534
ENTRYPOINT ["/usr/local/bin/systemcare"]
CMD ["check"]
