# Workflowice sync server. Images are pinned by exact digest so the build is reproducible.
# The build context is the repository root: docker build -f server/Dockerfile .
FROM docker.io/library/rust:1.99.0-slim-trixie@sha256:2752b332db73fdbb7dc576f06c82ed1f312005784ef913d7e04a28f5f55dc581 AS build
WORKDIR /src
COPY server/Cargo.toml server/Cargo.lock server/rust-toolchain.toml ./
COPY server/src ./src
COPY direct/Cargo.toml /direct/Cargo.toml
COPY direct/src /direct/src
RUN cargo build --release --locked && cp target/release/workflowice-sync /workflowice-sync

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:29ee70762214fe8190cea04ef1c0a84a8365879e047ce8f911ae5a5ab2355fa2
COPY LICENSE /usr/share/doc/workflowice-sync/LICENSE.txt
COPY THIRD-PARTY-NOTICES.txt /usr/share/doc/workflowice-sync/
COPY --from=build /workflowice-sync /usr/local/bin/workflowice-sync
ENV WFS_DATA=/data
USER nonroot
EXPOSE 8443
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/workflowice-sync", "health"]
ENTRYPOINT ["/usr/local/bin/workflowice-sync"]
CMD ["serve"]
