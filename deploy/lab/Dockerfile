FROM rust:1.97.1-bookworm@sha256:0e2bcaef56d041a486784e54104a81aebe0da44bd03019bd70bc0401e42e4a97 AS build
WORKDIR /src
ENV CARGO_BUILD_JOBS=2
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY algorithms/morning.edn ./algorithms/morning.edn
COPY vendor/n0-dns-resolver ./vendor/n0-dns-resolver
COPY apps/desktop/src-tauri ./apps/desktop/src-tauri
COPY tests/network ./tests/network
RUN --mount=type=cache,id=mdt-lab-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=mdt-lab-target,target=/src/target \
    cargo build --locked --profile lab -p mdt-lab --features netem && cp target/lab/mdt-lab /usr/local/bin/mdt-lab

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends iproute2 nftables iputils-ping procps time ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /usr/local/bin/mdt-lab /usr/local/bin/mdt-lab
COPY tests/network /scenarios
ENTRYPOINT ["/usr/local/bin/mdt-lab"]
